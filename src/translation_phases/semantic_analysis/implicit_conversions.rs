//! Clang's warnings about implicit conversions that may change a value, the
//! `-Wconversion` family: as Clang finishes each full expression
//! (`Sema::CheckCompletedExpr`) it walks the expression's implicit
//! conversions (`AnalyzeImplicitConversions` in `SemaChecking.cpp`) and
//! checks each (`Sema::CheckImplicitConversion`) against what it can prove
//! about the value (`TryGetExprRange`, [`Analyzer::clang_range`]).
//!
//! Read [`Analyzer::check_implicit_conversions`] first: the full
//! expressions of a function wait for its end, when every conversion
//! analysis gave their operands is known (`resolved`'s `converted_type`,
//! Clang's `ImplicitCastExpr`s), and are walked then, before the function's
//! warnings about what runs are reported. [`Analyzer::check_conversion`] is
//! the check of one conversion; `float_text.rs` reads a floating constant
//! as Clang prints and converts it.
//!
//! Only the groups and the contexts this walk owns are reported here:
//! a constant converted as if by assignment is reported where the
//! assignment is checked (`value_warnings.rs`), as the constant, literal
//! and integer-constant-to-floating conversions have been.
//!
//! C99: §6.3.1.3, p. 43; PDF p. 55 (integer to integer); §6.3.1.4, p. 43;
//! PDF p. 55 (floating to integer and back); §6.3.1.5, p. 44; PDF p. 56
//! (floating to floating); §6.3.1.8, pp. 44-45; PDF pp. 56-57 (the usual
//! arithmetic conversions); §6.5.16.1p2, p. 92; PDF p. 104 (assignment);
//! §6.8 paragraph 4, p. 131; PDF p. 143 (full expressions).

mod float_text;

use rustc_hash::FxBuildHasher;

use super::{
    Analyzer,
    BindingKind,
    SemanticErrorKind,
    TagKind,
    emission::Value,
    errors::ReportOrder,
    types::{
        Scalar,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::{
        DiagnosticGroup as G,
        RuleSet,
    },
    diagnostics::format_in,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            SyntaxOperand,
            syntax::{
                BinaryOperator as B,
                Constant,
                Expression,
                ExpressionType as E,
                UnaryOperator as U,
            },
        },
    },
    util::bump::{
        ArenaMap,
        ArenaString,
        ArenaVec,
    },
};

/// Appends the floating `value` as Clang prints a constant of a type with
/// `precision` decimal digits (`APFloat::toString`).
pub(super) fn append_float_text(
    out: &mut ArenaString<'_>,
    value: crate::float_parsing::LongDouble,
    precision: u32,
    scratch: &crate::util::bump::Bump,
) {
    float_text::append_text(
        out,
        float_text::FloatConstant::Standard(value),
        precision,
        scratch,
    );
}

/// Appends the binary128 value with bits `bits` as Clang prints a constant
/// with `precision` decimal digits.
pub(super) fn append_binary128_text(
    out: &mut ArenaString<'_>,
    bits: u128,
    precision: u32,
    scratch: &crate::util::bump::Bump,
) {
    float_text::append_text(
        out,
        float_text::FloatConstant::Binary128(bits),
        precision,
        scratch,
    );
}

/// The value toward zero of the floating `value` converted to an integer
/// type of `bits` bits and `signed`, when it fits an `i128` and the type.
pub(super) fn floating_to_integer(
    value: crate::float_parsing::LongDouble,
    bits: u32,
    signed: bool,
) -> Option<i128> {
    match float_text::to_integer(float_text::FloatConstant::Standard(value), bits, signed) {
        | (float_text::Converted::Invalid, _) => None,
        | (_, value) => value,
    }
}

impl Analyzer<'_, '_, '_> {
    /// The decimal digits Clang prints a constant of the floating type `ty`
    /// with: its significand bits × 59 / 196, rounded up.
    pub(super) fn clang_float_digits(&self, ty: TypeId) -> u32 {
        let bits = self.float_semantics(ty).map_or(64, |(bits, _)| bits);
        (bits * 59).div_ceil(196)
    }
}

/// The walked groups Clang leaves off by default; with all of them off
/// the walk takes its fast path ([`ConversionState::defaults_only`]).
pub(super) const NOT_DEFAULT: &[G] = &[
    G::Conversion,
    G::SignConversion,
    G::Shorten64To32,
    G::ImplicitIntConversion,
    G::ImplicitIntConversionOnNegation,
    G::ImplicitFloatConversion,
    G::ImplicitIntFloatConversion,
    G::FloatConversion,
    G::FloatOverflowConversion,
    G::FloatZeroConversion,
    G::StringConversion,
    G::EnumEnumConversion,
    G::EnumFloatConversion,
    G::EnumCompareConditional,
    G::AnonEnumEnumConversion,
    G::SignCompare,
];

/// What the walk keeps between the full expressions it checks.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent state of the one walk in progress"
)]
pub(super) struct ConversionState<'tu, 's> {
    /// A group this walk reports may be on, under Clang's rules.
    pub(super) on:       bool,
    /// The finished full expressions not walked yet, with the function
    /// they belong to, if any, and how they are finished.
    roots:               ArenaVec<'s, (Option<usize>, &'tu Expression<'tu>, Finished)>,
    /// The same for file-scope full expressions, walked when the
    /// translation unit ends: kept apart so that each function's end looks
    /// through its own roots only.
    file_roots:          ArenaVec<'s, (Option<usize>, &'tu Expression<'tu>, Finished)>,
    /// The value of the `return` statement being analyzed, by address, and
    /// the statement's place: Clang's context location for it.
    pub(super) returned: Option<(usize, SourceVectors)>,
    /// The walk's work list, kept for the next full expression: the
    /// scratch arena keeps every block it hands out until the analysis
    /// ends.
    work:                ArenaVec<'s, Item<'tu>>,
    /// The roots of the function being walked, kept likewise.
    walked:              ArenaVec<'s, (&'tu Expression<'tu>, Finished)>,
    /// The root being walked, for the reachability of a report outside any
    /// function.
    pub(super) root:     Option<&'tu Expression<'tu>>,
    /// Whether the walk is in a `case` value, which Clang's control-flow
    /// graph holds in no block it reaches: its runtime-behavior reports
    /// (constant conversions) never appear.
    in_case:             bool,
    /// Whether the step being walked is in an operand that never runs
    /// ([`Item::dead`]).
    dead:                bool,
    /// The `case` values, by address: Clang walks each once, as a case
    /// value, not also as a plain full expression.
    case_values:         ArenaMap<'s, usize, ()>,
    /// The values of brace-enclosed initializer elements, by address: Clang
    /// takes the list's `{` as their context.
    braced:              ArenaMap<'s, usize, ()>,
    /// Whether the root being walked is such an element.
    in_braces:           bool,
    /// Whether only groups Clang turns on by default may warn: every check
    /// left then needs a constant operand or two enumerations, so no range
    /// is computed for any other.
    defaults_only:       bool,
    /// Whether a walk is in progress, which keeps each range it computes.
    pub(super) walking:  bool,
    /// The ranges ([`Analyzer::clang_range`]) of the root being walked, by
    /// expression address, width limit and exactness.
    pub(super) ranges:   ArenaMap<'s, (usize, u32, bool), (super::sign_compare::IntRange, bool)>,
    /// Whether ranges are computed without Clang's approximation of sums
    /// and products (`TryGetExprRange`'s `Approximate` false), as its
    /// tautological comparison check asks.
    pub(super) exact:    bool,
    /// Whether a range or value computed since the flag was cleared rests on
    /// a value bcc could not establish ([`Analyzer::value_unknown`]).
    pub(super) unknown:  bool,
    /// Whether an expression may be a constant to Clang's evaluator, by
    /// address, within the root being walked.
    foldable:            ArenaMap<'s, usize, bool>,
    /// [`Analyzer::value_unknown`]'s answers by expression address, kept
    /// as long as [`Self::foldable`]'s.
    unknown_values:      ArenaMap<'s, usize, bool>,
    /// Whether the assignment being analyzed stores a constant a bit-field
    /// changes, whose conversion Clang then does not check
    /// ([`Analyzer::bit_field_truncation`]).
    pub(super) narrowed: bool,
    /// Whether a group only `-Wconversion` and its kin turn on may warn (or
    /// a `#pragma` may turn one on): the whole walk runs. Otherwise only a
    /// full expression with a candidate conversion is walked
    /// ([`Analyzer::candidate_conversion`]).
    pub(super) full:     bool,
    /// The first conversion semantic analysis recorded in the full
    /// expression being analyzed, and whether it stores in a bit-field.
    pub(super) start:    (usize, bool),
    /// The same for the full expressions that hold nested ones.
    pub(super) nested:   ArenaVec<'s, (usize, bool)>,
    /// Whether Clang's rules apply, kept to spare asking the configuration
    /// at every conversion.
    pub(super) clang:    bool,
    /// Whether, under Clang's rules, a group of the constant checks made as
    /// an expression is analyzed may warn ([`CONSTANT_GROUPS`]): with none,
    /// as under `-w`, their gates are not asked.
    pub(super) constant: bool,
    /// The expressions recorded last, by address, with their places in the
    /// analyzer's records: the candidate scan under the default groups
    /// finds most converted operands here and spares the lookup by address
    /// ([`Analyzer::recent_expression_info`]).
    recent:              [(usize, usize); RECENT],
}

/// The slots of [`ConversionState::recent`].
const RECENT: usize = 128;

/// The groups of the constant conversion checks made as an expression is
/// analyzed (`value_warnings.rs`, `expressions/pointers.rs`).
pub(super) const CONSTANT_GROUPS: &[G] = &[
    G::ConstantConversion,
    G::ImplicitConstIntFloatConversion,
    G::LiteralConversion,
    G::BitFieldConstantConversion,
    G::SingleBitBitFieldConstantConversion,
];

/// A constant a bit-field store changes ([`Analyzer::bit_field_truncation`]).
pub(super) struct BitFieldTruncation {
    original_value: i128,
    kept:           i128,
    one_bit:        bool,
}

/// How a full expression the walk checks is finished.
#[derive(Clone, Copy)]
enum Finished {
    /// As it is, in the type its own conversions leave it, in the context
    /// that starts at the place given (`ActOnFinishFullExpr`'s `CC`).
    Plain(SourceVectors),
    /// The initializer of an atomic object, converted to its atomic type,
    /// which no check of the family takes (a conditional's arms included).
    Atomic(SourceVectors, TypeId),
    /// As a statement's condition, also taken as a truth value at the
    /// statement's keyword (`Sema::CheckBooleanCondition`).
    Condition(SourceVectors),
    /// As a `case` value converted to the switch's promoted type
    /// (`Sema::ActOnCaseExpr`).
    Case(TypeId),
}

impl<'tu, 's> ConversionState<'tu, 's> {
    /// The state for a translation unit compiled with `configuration`,
    /// where `pragmas` says whether a `#pragma` may change a group's
    /// severity: which of the walk and the constant checks may report.
    pub(super) fn new(
        scratch: &'s crate::util::bump::Bump,
        configuration: &crate::configuration::CompilerConfiguration,
        pragmas: bool,
    ) -> Self {
        let clang = configuration.compiler_identity().rules() == RuleSet::Clang;
        let may_warn = |groups: &[G]| {
            pragmas
                || groups
                    .iter()
                    .any(|&group| configuration.diagnostic_severity(group).is_some())
        };
        let on = clang && may_warn(WALKED_GROUPS);
        let full = may_warn(NOT_DEFAULT);
        let constants = may_warn(CONSTANT_GROUPS);
        Self {
            clang,
            constant: clang && constants,
            on,
            full: on && full,
            start: (0, false),
            nested: ArenaVec::new_in(scratch),
            roots: ArenaVec::new_in(scratch),
            file_roots: ArenaVec::new_in(scratch),
            returned: None,
            work: ArenaVec::new_in(scratch),
            walked: ArenaVec::new_in(scratch),
            root: None,
            in_case: false,
            dead: false,
            case_values: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            braced: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            in_braces: false,
            defaults_only: false,
            walking: false,
            ranges: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            unknown: false,
            exact: false,
            foldable: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            unknown_values: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            narrowed: false,
            recent: [(0, 0); RECENT],
        }
    }

    /// Queues the full expression `e` of `function` (none at file scope)
    /// for the walk at that function's end.
    fn queue(&mut self, function: Option<usize>, e: &'tu Expression<'tu>, finished: Finished) {
        self.queued_mut(function).push((function, e, finished));
    }

    /// The full expressions queued with those of `function`.
    fn queued(
        &self,
        function: Option<usize>,
    ) -> &[(Option<usize>, &'tu Expression<'tu>, Finished)] {
        if function.is_some() {
            &self.roots
        } else {
            &self.file_roots
        }
    }

    fn queued_mut(
        &mut self,
        function: Option<usize>,
    ) -> &mut ArenaVec<'s, (Option<usize>, &'tu Expression<'tu>, Finished)> {
        if function.is_some() {
            &mut self.roots
        } else {
            &mut self.file_roots
        }
    }

    /// Notes that the expression at `address` has its facts at `index` of
    /// the analyzer's records, when the candidate scan may ask.
    pub(super) fn remember(&mut self, address: usize, index: usize) {
        if self.on && !self.full {
            self.recent[(address >> 4) % RECENT] = (address, index);
        }
    }
}

/// The groups the walk reports, which keep it off when none may be on.
pub(super) const WALKED_GROUPS: &[G] = &[
    G::SignConversion,
    G::Shorten64To32,
    G::ImplicitIntConversion,
    G::ImplicitIntConversionOnNegation,
    G::ImplicitFloatConversion,
    G::ImplicitIntFloatConversion,
    G::FloatConversion,
    G::FloatOverflowConversion,
    G::FloatZeroConversion,
    G::StringConversion,
    G::ImplicitEnumEnumCast,
    G::BitFieldConstantConversion,
    G::SingleBitBitFieldConstantConversion,
    G::Conversion,
    G::ConstantConversion,
    G::EnumFloatConversion,
    G::EnumEnumConversion,
    G::AnonEnumEnumConversion,
    G::EnumCompareConditional,
    G::EnumCompare,
];

/// One step of Clang's walk: an expression, the type its implicit
/// conversions leave it (Clang's `OrigE->getType()`), and the place the
/// conversion's context starts (`CC`), whose origin in a system macro
/// silences most of the warnings.
#[derive(Clone, Copy)]
struct Item<'tu> {
    e:      &'tu Expression<'tu>,
    target: TypeId,
    cc:     SourceVectors,
    /// Whether the expression sits in an operand a folded condition never
    /// evaluates (a `?:` arm, the right of `&&` or `||`).
    dead:   bool,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Keeps the full expression `e`, just finished, for the walk: one
    /// evaluated, outside a constant expression, under Clang's rules.
    pub(super) fn note_finished_full_expression(&mut self, e: &'tu Expression<'tu>) {
        if self.implicit_conversions.on
            && (self.implicit_conversions.full || self.has_candidate_conversion())
            && self.constant_contexts == 0
            && !self.in_unevaluated_operand()
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            let address = std::ptr::from_ref(e).addr();
            let function = self.functions.current.map(|function| function.id);
            // Clang's context is a returned value's `return`, an
            // initializer's declarator name, or else the expression's own
            // place.
            let mut atomic = None;
            let cc = match self.implicit_conversions.returned {
                | Some((value, keyword)) if value == address => keyword,
                | _ => match self.functions.initializer {
                    | Some(binding) => {
                        let ty = self.bindings[binding].ty;
                        atomic = self.is_atomic(ty).then_some(ty);
                        self.bindings[binding].name.source_vectors
                    },
                    | None => Self::clang_location(e),
                },
            };
            let finished = match atomic {
                | Some(ty) => Finished::Atomic(cc, ty),
                | None => Finished::Plain(cc),
            };
            self.implicit_conversions.queue(function, e, finished);
        }
    }

    /// Keeps the condition `e` of the statement at `keyword` for the walk,
    /// which takes it as a truth value too.
    /// C99: §6.8.4.1p2, p. 133; PDF p. 145; §6.8.5p4, p. 135; PDF p. 147.
    pub(super) fn note_statement_condition(
        &mut self,
        e: &'tu Expression<'tu>,
        keyword: SourceVectors,
    ) {
        // A condition's own checks (a truth value) are none of the groups on
        // by default.
        if self.implicit_conversions.full
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            let function = self.functions.current.map(|function| function.id);
            self.implicit_conversions
                .queue(function, e, Finished::Condition(keyword));
        }
    }

    /// Keeps the `case` value `e` for the walk, converted to `ty`, the
    /// switch's promoted type.
    /// C99: §6.8.4.2p5, p. 134; PDF p. 146.
    pub(super) fn note_case_value(&mut self, e: &'tu Expression<'tu>, ty: TypeId) {
        if self.implicit_conversions.on
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            let function = self.functions.current.map(|function| function.id);
            // The value finishes as a full expression too: Clang walks it
            // once, as a case value.
            _ = self
                .implicit_conversions
                .case_values
                .insert(std::ptr::from_ref(e).addr(), ());
            // Nor are a `case` value's, which report no constant conversion.
            if self.implicit_conversions.full {
                self.implicit_conversions
                    .queue(function, e, Finished::Case(ty));
            }
        }
    }

    /// Whether the full expression just finished holds a conversion that a
    /// group on by default may report: one involving an enumeration, a
    /// constant that may change value, or a store in a bit-field. With only
    /// those groups on, no other full expression is walked, and the
    /// conversions semantic analysis recorded are read instead
    /// ([`Self::convert`]).
    fn has_candidate_conversion(&mut self) -> bool {
        let (start, bit_field) = self.implicit_conversions.start;
        let end = self.conversions.len();
        self.implicit_conversions.start = (end, false);
        if bit_field {
            return true;
        }
        let mut index = start;
        while index < end {
            let conversion = self.conversions[index];
            index += 1;
            // A load or decay changes no value.
            if matches!(
                conversion.kind,
                super::ConversionKind::Lvalue
                    | super::ConversionKind::ArrayDecay
                    | super::ConversionKind::FunctionDecay
            ) {
                continue;
            }
            if self.candidate_conversion(conversion.expression, conversion.ty) {
                return true;
            }
        }
        false
    }

    /// Whether converting `e` to `target` may draw a warning of a group on
    /// by default (`-Wconstant-conversion`, `-Wimplicit-enum-enum-cast`,
    /// `-Wenum-compare`): either type is an enumeration, or a constant
    /// operand, or a conditional arm or comma operand, does not fit an
    /// integer target. It allocates nothing: it runs for every conversion
    /// of every full expression under the default groups.
    fn candidate_conversion(&self, e: &'tu Expression<'tu>, target: TypeId) -> bool {
        let info = self.recent_expression_info(e);
        if Self::same_type(info.ty, target) {
            return false;
        }
        if self.enum_tag(info.ty).is_some() || self.enum_tag(target).is_some() {
            return true;
        }
        self.constant_may_change(e, info, target)
    }

    /// [`Self::expression_info`], first from the expressions recorded last.
    fn recent_expression_info(&self, e: &'tu Expression<'tu>) -> super::ExpressionInfo<'tu> {
        let address = std::ptr::from_ref(e).addr();
        match self.implicit_conversions.recent[(address >> 4) % RECENT] {
            | (recorded, index) if recorded == address => self.expressions[index],
            | _ => self.expression_info(e),
        }
    }

    /// Whether the constant `e` (with `info`), or a conditional arm or comma
    /// operand of it, does not fit the integer type `target`.
    fn constant_may_change(
        &self,
        mut e: &'tu Expression<'tu>,
        mut info: super::ExpressionInfo<'tu>,
        target: TypeId,
    ) -> bool {
        loop {
            match e.kind {
                | E::Parenthesized { expression }
                | E::Binary {
                    operator: B::Comma,
                    right_expression: expression,
                    ..
                } => {
                    e = expression;
                    info = self.recent_expression_info(e);
                },
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    let then = c.then_expression;
                    if self.constant_may_change(then, self.recent_expression_info(then), target) {
                        return true;
                    }
                    e = c.else_expression;
                    info = self.recent_expression_info(e);
                },
                | _ => break,
            }
        }
        let Some(value) = info.integer else {
            return false;
        };
        let Some((bits, signed)) = self.integer_type(target) else {
            return false;
        };
        value.to_i128().is_none_or(|value| {
            let fits = if signed {
                sign_extended(value, bits) == value
            } else {
                low_bits(value, bits) == value
            };
            !fits
        })
    }

    /// Notes that `e` is the value of an element of a brace-enclosed
    /// initializer list.
    /// C99: §6.7.8p17, p. 126; PDF p. 138.
    pub(super) fn note_braced_element(&mut self, e: &'tu Expression<'tu>, target: TypeId) {
        if self.implicit_conversions.on {
            _ = self
                .implicit_conversions
                .braced
                .insert(std::ptr::from_ref(e).addr(), ());
            // Its conversion to the element's type is known only now, after
            // the element finished as a full expression: under the default
            // groups alone it is walked when that conversion is a candidate.
            let function = self.functions.current.map(|function| function.id);
            if !self.implicit_conversions.full
                && self.candidate_conversion(e, target)
                && self.constant_contexts == 0
                && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
                && !self
                    .implicit_conversions
                    .queued(function)
                    .last()
                    .is_some_and(|&(_, root, _)| std::ptr::eq(root, e))
            {
                self.implicit_conversions.queue(
                    function,
                    e,
                    Finished::Plain(Self::clang_location(e)),
                );
            }
        }
    }

    /// Clang's `CheckBitFieldInitialization`: the value `e` an initializer
    /// stores in a bit-field of `width` bits and type `ty`.
    /// C99: §6.7.2.1p9, p. 102; PDF p. 114.
    pub(super) fn check_bit_field_initializer(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        width: u32,
    ) {
        if self.implicit_conversions.on
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            let site = Context::first_token_vector(self.stripped(e).source_vectors);
            _ = self.check_bit_field_store(ty, width, e, site);
        }
    }

    /// Walks the full expressions waiting in the current function, or
    /// outside one at the end of the unit (`function` `None`).
    pub(super) fn check_implicit_conversions(&mut self, function: Option<usize>) {
        if self.implicit_conversions.queued(function).is_empty() {
            return;
        }
        let mut mine = std::mem::replace(
            &mut self.implicit_conversions.walked,
            ArenaVec::new_in(self.scratch),
        );
        mine.clear();
        self.implicit_conversions
            .queued_mut(function)
            .retain(|&(owner, e, finished)| {
                if owner == function {
                    mine.push((e, finished));
                    false
                } else {
                    true
                }
            });
        let bool_type = self.types.scalar(Scalar::Bool);
        self.implicit_conversions.defaults_only =
            !NOT_DEFAULT.iter().any(|&group| self.group_may_warn(group));
        for &(e, finished) in &mine {
            #[cfg(test)]
            self.review_step(5);
            // Clang checks a full expression once it has read it, in the
            // order of its walk, not of the places it names; the walk here
            // runs when the function ends, so each report has that point of
            // its own rather than following what analysis queued since
            // (`docs/design/diagnostic-order.md`).
            let order = if e.source_vectors.length() == 0 {
                ReportOrder::AtOwnPlace
            } else {
                ReportOrder::ReadAt(Context::last_source_vector(e.source_vectors))
            };
            self.with_report_order(order, |analyzer| {
                analyzer.implicit_conversions.root = Some(e);
                analyzer.implicit_conversions.in_braces = analyzer
                    .implicit_conversions
                    .braced
                    .contains_key(&std::ptr::from_ref(e).addr());
                analyzer.implicit_conversions.walking = true;
                analyzer.implicit_conversions.ranges.clear();
                analyzer.implicit_conversions.foldable.clear();
                analyzer.implicit_conversions.unknown_values.clear();
                analyzer.remember_ignoring_side_effects();
                match finished {
                    | Finished::Plain(_)
                        if analyzer
                            .implicit_conversions
                            .case_values
                            .contains_key(&std::ptr::from_ref(e).addr()) => {},
                    | Finished::Plain(cc) => {
                        let target = analyzer.converted_or_own(e);
                        analyzer.analyze_conversions(e, target, cc);
                    },
                    | Finished::Atomic(cc, ty) => {
                        analyzer.analyze_conversions(e, ty, cc);
                    },
                    | Finished::Condition(keyword) => {
                        let operand = analyzer.stripped(e);
                        analyzer.check_bool_like(operand, bool_type, keyword);
                    },
                    | Finished::Case(ty) => {
                        let value = analyzer.stripped(e);
                        // `ActOnCaseExpr` finishes the value converted to
                        // the switch's type, whose place is where the
                        // written value begins, parentheses included.
                        let cc = Context::first_token_vector(e.source_vectors);
                        // Converted to the switch's type as an assignment
                        // would, a conditional arm by arm.
                        analyzer.implicit_conversions.in_case = true;
                        analyzer.analyze_conversions(value, ty, cc);
                        analyzer.implicit_conversions.in_case = false;
                    },
                }
            });
        }
        self.implicit_conversions.walked = mine;
        self.implicit_conversions.root = None;
        self.implicit_conversions.walking = false;
        self.implicit_conversions.ranges.clear();
        self.forget_ignoring_side_effects();
    }

    /// The type `e`'s implicit conversions leave it, or its own.
    pub(super) fn converted_or_own(&self, e: &'tu Expression<'tu>) -> TypeId {
        self.resolved
            .converted_type(e)
            .unwrap_or_else(|| self.expression_info(e).ty)
    }

    /// Clang's `AnalyzeImplicitConversions` from `e`, whose implicit
    /// conversions leave it in `target`.
    fn analyze_conversions(&mut self, e: &'tu Expression<'tu>, target: TypeId, cc: SourceVectors) {
        // A walk inside a walk (a conditional's condition) takes a list
        // of its own.
        let mut work = std::mem::replace(
            &mut self.implicit_conversions.work,
            ArenaVec::new_in(self.scratch),
        );
        work.clear();
        work.push(Item {
            e,
            target,
            cc,
            dead: self.implicit_conversions.dead,
        });
        let dead = self.implicit_conversions.dead;
        while let Some(item) = work.pop() {
            self.analyze_conversion_step(item, &mut work);
        }
        self.implicit_conversions.dead = dead;
        self.implicit_conversions.work = work;
    }

    /// One step of the walk: checks the conversion of `item`'s expression
    /// to its type, and pushes what to check inside it.
    fn analyze_conversion_step(
        &mut self,
        Item {
            e: original,
            target,
            cc,
            dead,
        }: Item<'tu>,
        work: &mut ArenaVec<'_, Item<'tu>>,
    ) {
        self.implicit_conversions.dead = dead;
        let e = self.stripped(original);
        // A comma: its left operand as itself, its right one as the
        // comma's value (`CheckCommaOperand`).
        if let E::Binary {
            operator: B::Comma,
            left_expression,
            right_expression,
        } = e.kind
        {
            let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
            let left = self.stripped(left_expression);
            work.push(Item {
                e:      left,
                target: self.expression_info(left).ty,
                cc:     operator,
                dead:   self.implicit_conversions.dead,
            });
            let right = self.stripped(right_expression);
            let right_type = self.expression_info(right).ty;
            work.push(Item {
                e:      right,
                target: right_type,
                cc:     operator,
                dead:   self.implicit_conversions.dead,
            });
            if !Self::same_type(right_type, target) {
                self.check_conversion(right, target, operator, None, false);
            }
            return;
        }
        if let E::Conditional(c) | E::OmittedConditional(c) = e.kind {
            self.check_conditional_conversions(e, c, cc, target);
            return;
        }
        let own = self.expression_info(e).ty;
        if !Self::same_type(own, target) {
            self.check_conversion(e, target, cc, None, false);
        }
        if let E::Binary {
            operator,
            left_expression,
            right_expression,
        } = e.kind
            && let Some(kind) = arithmetic_conversion_kind(operator)
        {
            let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
            self.check_enum_arithmetic(left_expression, right_expression, kind, site);
        }
        match e.kind {
            | E::Cast {
                operand_expression, ..
            } => {
                let operand = self.stripped(operand_expression);
                work.push(Item {
                    e: operand,
                    target: self.expression_info(operand).ty,
                    cc,
                    dead: self.implicit_conversions.dead,
                });
                return;
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } if is_comparison(operator) => {
                self.analyze_comparison(e, left_expression, right_expression, work);
                return;
            },
            | E::Binary {
                operator: B::Assignment,
                left_expression,
                right_expression,
            } => {
                self.analyze_assignment(e, left_expression, right_expression, work);
                return;
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } if is_compound_assignment(operator) => {
                self.analyze_compound_assignment(e, left_expression, right_expression, work);
                return;
            },
            // Clang analyzed a statement expression's statements as it built
            // them, and does not walk an unevaluated operand.
            | E::StatementExpression(_)
            | E::SizeofExpr(_)
            | E::SizeofType(_)
            | E::AlignofExpr(_)
            | E::AlignofType(_)
            | E::Countof(_) => return,
            | _ => {},
        }
        let cc = Self::clang_location(e);
        let logical_and = matches!(
            e.kind,
            E::Binary {
                operator: B::LogicalAnd,
                ..
            }
        );
        let mut push = |analyzer: &mut Self,
                        child: &'tu Expression<'tu>,
                        skipped: bool,
                        converted: Option<TypeId>| {
            // `assert(0 && "message")` leaves its string alone.
            if logical_and && matches!(analyzer.stripped(child).kind, E::StringLiteral(_)) {
                return;
            }
            work.push(Item {
                e: child,
                target: converted.unwrap_or_else(|| analyzer.converted_or_own(child)),
                cc,
                dead: analyzer.implicit_conversions.dead || skipped,
            });
        };
        match e.kind {
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => {
                push(self, left_expression, false, None);
                // A folded left operand of `&&` or `||` that decides the
                // result leaves the right one unevaluated.
                let skipped = match operator {
                    | B::LogicalAnd => self.cfg_condition_truth(left_expression) == Some(false),
                    | B::LogicalOr => self.cfg_condition_truth(left_expression) == Some(true),
                    | _ => false,
                };
                push(self, right_expression, skipped, None);
            },
            | E::Unary {
                operand_expression, ..
            } => push(self, operand_expression, false, None),
            | E::DirectMember {
                base_expression, ..
            }
            | E::IndirectMember {
                base_expression, ..
            } => push(self, base_expression, false, None),
            | E::Call {
                function_expression,
                arguments,
            } => {
                push(self, function_expression, false, None);
                let parameters = self.old_style_parameters(function_expression);
                for (index, &argument) in arguments.iter().enumerate() {
                    // Clang converts an argument of a call to a function an
                    // old-style definition declares to the promoted type of
                    // its parameter.
                    if let Some(&parameter) = parameters.and_then(|list| list.get(index)) {
                        let parameter = if matches!(
                            self.types.nodes[parameter.unqualified().index],
                            TypeKind::Scalar(Scalar::Float)
                        ) {
                            self.types.scalar(Scalar::Double)
                        } else {
                            self.promote_width(None, parameter.unqualified())
                        };
                        push(self, argument, false, Some(parameter));
                    } else {
                        push(self, argument, false, None);
                    }
                }
            },
            | E::Builtin(builtin) =>
                for operand in builtin.operands {
                    if let SyntaxOperand::Expression(operand) = *operand {
                        push(self, operand, false, None);
                    }
                },
            // A compound literal's elements finish as full expressions of
            // their own, walked apart.
            | _ => {},
        }
        // The operands of `&&`, `||` and `!` convert to a truth value
        // (`CheckBoolLikeConversion`).
        match e.kind {
            | E::Binary {
                operator: operator @ (B::LogicalAnd | B::LogicalOr),
                left_expression,
                right_expression,
            } => {
                let bool_type = self.types.scalar(Scalar::Bool);
                let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
                for operand in [left_expression, right_expression] {
                    let operand = self.stripped(operand);
                    if operator == B::LogicalAnd && matches!(operand.kind, E::StringLiteral(_)) {
                        continue;
                    }
                    self.check_bool_like(operand, bool_type, site);
                }
            },
            | E::Unary {
                operator: U::LogicalNot,
                operand_expression,
            } => {
                let operand = self.stripped(operand_expression);
                let bool_type = self.types.scalar(Scalar::Bool);
                self.check_bool_like(operand, bool_type, cc);
            },
            | _ => {},
        }
    }

    /// `CheckBoolLikeConversion`: `e` taken as a truth value.
    fn check_bool_like(&mut self, e: &'tu Expression<'tu>, bool_type: TypeId, cc: SourceVectors) {
        if matches!(
            self.types.nodes[self.expression_info(e).ty.index],
            TypeKind::Atomic(_)
        ) {
            return;
        }
        self.check_conversion(e, bool_type, cc, None, false);
    }

    /// `CheckConditionalOperator`: the conditional `e` whose value converts
    /// to `target`; its operands are checked against `target` as if each
    /// converted to it directly.
    fn check_conditional_conversions(
        &mut self,
        e: &'tu Expression<'tu>,
        c: &'tu crate::translation_phases::parsing::syntax::ConditionalExpression<'tu>,
        cc: SourceVectors,
        target: TypeId,
    ) {
        let question = e.operator_source_vectors.unwrap_or(e.source_vectors);
        let omitted = matches!(e.kind, E::OmittedConditional(_));
        // Without a middle operand the condition is also the first arm,
        // walked once below.
        if !omitted {
            self.analyze_conversions(
                c.condition_expression,
                self.converted_or_own(c.condition_expression),
                question,
            );
        }
        // Clang takes the condition as a truth value as it builds the
        // conditional (`ActOnConditionalOp`).
        let bool_type = self.types.scalar(Scalar::Bool);
        let condition = self.stripped(c.condition_expression);
        self.check_bool_like(condition, bool_type, question);
        let then = if omitted {
            c.condition_expression
        } else {
            c.then_expression
        };
        if let E::Conditional(_) = e.kind {
            self.check_enum_arithmetic(
                c.then_expression,
                c.else_expression,
                ArithmeticKind::Conditional,
                question,
            );
        }
        let mut suspicious = false;
        let taken = self.cfg_condition_truth(c.condition_expression);
        // A condition Clang may fold and bcc does not may leave either arm
        // unreachable: both are taken for possibly dead, which keeps the
        // reports that need a reachable arm silent.
        let unknown = taken.is_none() && self.value_unknown(c.condition_expression);
        let dead = self.implicit_conversions.dead;
        for (operand, skipped) in [
            (then, unknown || taken == Some(false)),
            (c.else_expression, unknown || taken == Some(true)),
        ] {
            self.implicit_conversions.dead = dead || skipped;
            let operand = self.stripped(operand);
            if let E::Conditional(inner) | E::OmittedConditional(inner) = operand.kind {
                self.check_conditional_conversions(operand, inner, cc, target);
                continue;
            }
            self.analyze_conversions(operand, self.expression_info(operand).ty, cc);
            if !Self::same_type(self.expression_info(operand).ty, target) {
                self.check_conversion(operand, target, cc, Some(&mut suspicious), false);
            }
        }
        self.implicit_conversions.dead = dead;
        // Were either operand's sign conversion to `target` suspicious with
        // `-Wsign-conversion` off, Clang checks their conversions to the
        // conditional's own type.
        let own = self.expression_info(e).ty;
        if suspicious && !self.group_may_warn(G::SignConversion) && !Self::same_type(own, target) {
            let mut again = false;
            self.check_conversion(self.stripped(then), own, cc, Some(&mut again), false);
            if !again {
                self.check_conversion(
                    self.stripped(c.else_expression),
                    own,
                    cc,
                    Some(&mut again),
                    false,
                );
            }
        }
    }

    /// `AnalyzeComparison`'s walk of the operands: their own conversions to
    /// the comparison's type, except the signed operand of an unsigned
    /// comparison that `-Wsign-compare` is about, whose conversion it
    /// skips.
    fn analyze_comparison(
        &mut self,
        e: &'tu Expression<'tu>,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        work: &mut ArenaVec<'_, Item<'tu>>,
    ) {
        let operator_site = e.operator_source_vectors.unwrap_or(e.source_vectors);
        let left_type = self.converted_or_own(left);
        let right_type = self.converted_or_own(right);
        let both = |analyzer: &mut Self, work: &mut ArenaVec<'_, Item<'tu>>| {
            for (operand, ty) in [(left, left_type), (right, right_type)] {
                work.push(Item {
                    e:      operand,
                    target: ty,
                    cc:     operator_site,
                    dead:   analyzer.implicit_conversions.dead,
                });
            }
            let _ = analyzer;
        };
        if !Self::same_type(left_type, right_type) {
            both(self, work);
            return;
        }
        let Some((bits, signed)) = self.integer_type(left_type) else {
            both(self, work);
            return;
        };
        let left_info = self.expression_info(left);
        let right_info = self.expression_info(right);
        let (left_ice, right_ice) = (self.clang_ice(left_info), self.clang_ice(right_info));
        if left_ice && right_ice {
            both(self, work);
            return;
        }
        if left_ice != right_ice {
            let E::Binary { operator, .. } = e.kind else {
                return;
            };
            let (constant, other) = if left_ice {
                (left_info, right_info)
            } else {
                (right_info, left_info)
            };
            if self.clang_tautology(operator, constant, left_ice, other, bits) {
                both(self, work);
                return;
            }
        }
        if signed {
            both(self, work);
            return;
        }
        let left = self.stripped(left);
        let right = self.stripped(right);
        let signed_operand = |analyzer: &Self, operand: &'tu Expression<'tu>| {
            analyzer
                .integer_type(analyzer.expression_info(operand).ty)
                .is_some_and(|(_, signed)| signed)
        };
        if !signed_operand(self, left) && !signed_operand(self, right) {
            both(self, work);
            return;
        }
        for operand in [left, right] {
            work.push(Item {
                e:      operand,
                target: self.expression_info(operand).ty,
                cc:     operator_site,
                dead:   self.implicit_conversions.dead,
            });
        }
    }

    /// `AnalyzeAssignment`: the left operand, then the right one, whose
    /// conversion is skipped when a bit-field store of it was reported.
    fn analyze_assignment(
        &mut self,
        e: &'tu Expression<'tu>,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        work: &mut ArenaVec<'_, Item<'tu>>,
    ) {
        let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
        work.push(Item {
            e:      left,
            target: self.expression_info(left).ty,
            cc:     operator,
            dead:   self.implicit_conversions.dead,
        });
        if let Some(width) = self.expression_info(left).bit_field
            && self.check_bit_field_store(self.expression_info(left).ty, width, right, operator)
        {
            let right = self.stripped(right);
            work.push(Item {
                e:      right,
                target: self.expression_info(right).ty,
                cc:     operator,
                dead:   self.implicit_conversions.dead,
            });
            return;
        }
        // Clang converts a value stored in an atomic object to the atomic
        // type, which no check of the family takes, nor of a conditional's
        // arms.
        let stored = if self.is_atomic(self.expression_info(left).ty) {
            self.expression_info(left).ty
        } else {
            self.converted_or_own(right)
        };
        work.push(Item {
            e:      right,
            target: stored,
            cc:     operator,
            dead:   self.implicit_conversions.dead,
        });
    }

    /// The value of the floating constant `e`, as the evaluator folds it,
    /// or as semantic analysis folded a binary128 one, which the evaluator
    /// does not.
    fn float_constant(&mut self, e: &'tu Expression<'tu>) -> Option<float_text::FloatConstant> {
        if let Some(Value::Floating(value)) = self.evaluate_ignoring_side_effects(e) {
            return Some(float_text::FloatConstant::Standard(value.real));
        }
        let value = self.expression_info(self.stripped(e)).binary128()?;
        value
            .imag
            .is_zero()
            .then(|| float_text::FloatConstant::Binary128(value.real.to_bits()))
    }

    /// Whether `e` is a floating constant that rounding to the floating
    /// type `ty` keeps (`IsSameFloatAfterCast`), its value folded as bcc's
    /// `long double` or as a binary128 one.
    fn constant_fits(&mut self, e: &'tu Expression<'tu>, ty: TypeId) -> bool {
        if let Some(Value::Floating(value)) = self.evaluate_ignoring_side_effects(e) {
            return self.same_after_round(value.real, ty);
        }
        if let Some(value) = self.expression_info(self.stripped(e)).binary128() {
            return value.imag.is_zero()
                && self.binary128_same_after_round(value.real.to_bits(), ty);
        }
        false
    }

    /// [`Self::same_after_round`] of the binary128 value with bits `bits`.
    fn binary128_same_after_round(&self, bits: u128, ty: TypeId) -> bool {
        let Some((precision, _)) = self.float_semantics(ty) else {
            return false;
        };
        let biased = ((bits >> 112) & 0x7FFF) as u32;
        let fraction = bits & ((1_u128 << 112) - 1);
        if biased == 0x7FFF || biased == 0 && fraction == 0 {
            return true;
        }
        if biased == 0 {
            // A binary128 denormal is below every narrower type's range.
            return precision >= 113;
        }
        let significand = (1_u128 << 112) | fraction;
        let exponent = biased.cast_signed() - 16383;
        let Some((maximum, minimum)) = exponent_range(precision) else {
            return true;
        };
        if exponent > maximum {
            return false;
        }
        let kept = if exponent < minimum {
            precision.saturating_sub((minimum - exponent).unsigned_abs())
        } else {
            precision
        };
        kept != 0 && significand.trailing_zeros() >= 113 - kept
    }

    /// Whether the assignment's own check (`check_constant_conversion`)
    /// sees `e`'s value: it folds the operand, or a comma's right operand,
    /// as an integer constant. A value only Clang's evaluator finds (an
    /// operator over a comma, `__builtin_expect`) is the walk's to report.
    fn assignment_check_folds(&self, e: &'tu Expression<'tu>) -> bool {
        let mut e = self.selected_operand(e);
        if let E::Binary {
            operator: B::Comma,
            right_expression,
            ..
        } = e.kind
        {
            e = self.selected_operand(right_expression);
        }
        self.expression_info(e)
            .integer
            .is_some_and(|value| value.wide.is_none())
    }

    /// The truth value of a condition as Clang's control-flow graph folds
    /// it (`tryEvaluateBool`): an integer constant, or any other value the
    /// evaluator finds, as `nullptr == nullptr`.
    fn cfg_condition_truth(&mut self, condition: &'tu Expression<'tu>) -> Option<bool> {
        // Two null pointer constants compare equal (C23 `nullptr == nullptr`).
        // C99: §6.5.9p6, p. 87; PDF p. 99.
        if let E::Binary {
            operator: operator @ (B::Equal | B::NotEqual),
            left_expression,
            right_expression,
        } = self.stripped(condition).kind
            && self.null_pointer_constant(self.expression_info(left_expression))
            && self.null_pointer_constant(self.expression_info(right_expression))
        {
            return Some(operator == B::Equal);
        }
        self.folded_condition(condition)
            .or_else(|| self.evaluate_value(condition, 0).and_then(Value::truth))
            .or_else(|| self.binary128_truth(condition))
    }

    /// The truth of `e` as Clang's evaluator finds it ignoring side
    /// effects: bcc's evaluation, or the binary128 value semantic analysis
    /// folded, which the evaluator does not.
    pub(super) fn walk_condition_truth(&mut self, e: &'tu Expression<'tu>) -> Option<bool> {
        self.evaluate_ignoring_side_effects(e)
            .and_then(Value::truth)
            .or_else(|| self.binary128_truth(e))
    }

    /// Whether the binary128 constant `e` is not zero, a NaN included.
    /// C99: §6.8.4.1 paragraph 2, p. 133; PDF p. 145.
    fn binary128_truth(&mut self, e: &'tu Expression<'tu>) -> Option<bool> {
        match self.float_constant(e)? {
            | float_text::FloatConstant::Binary128(bits) => Some(bits << 1 != 0),
            | float_text::FloatConstant::Standard(_) => None,
        }
    }

    /// The value bcc has established for the integer operand `info`, as
    /// Clang's evaluator finds it ignoring side effects: the second of the
    /// two questions a check asks of a value. A check that needs a value to
    /// warn asks [`Self::value_unknown`] and stays silent where Clang may
    /// know more than bcc; a check that needs a value to stay quiet asks
    /// this, and only a value bcc established proves anything, so an
    /// operand it cannot evaluate (an undefined operation, as
    /// `__builtin_abs(INT_MIN)`) leaves the warning to the ranges, as a
    /// failed evaluation leaves it to Clang's. A `__builtin_constant_p`
    /// answer bcc folds is no value to Clang's evaluator here.
    pub(super) fn known_value(&mut self, info: super::ExpressionInfo<'tu>) -> Option<i128> {
        let query = self.unfolded_query(info.expression);
        match info
            .integer
            .filter(|_| !info.runtime_query && !info.late_query && !query)
        {
            | Some(value) => value.to_i128(),
            | None if self.may_fold(info.expression) =>
                match self.evaluate_ignoring_side_effects(info.expression) {
                    | Some(Value::Integer(value)) => value.to_i128(),
                    | _ => None,
                },
            | None => None,
        }
    }

    /// Whether `e` may have a value Clang's evaluator (`EvaluateAsRValue`)
    /// finds that bcc's does not: it may be a constant, and neither bcc's
    /// integer nor its floating evaluation gives one. Every check of the
    /// walk treats such an operand as unknown and stays silent.
    pub(super) fn value_unknown(&mut self, e: &'tu Expression<'tu>) -> bool {
        let key = std::ptr::from_ref(e).addr();
        if let Some(&answer) = self.implicit_conversions.unknown_values.get(&key) {
            return answer;
        }
        let answer = self.may_fold(e)
            && self.evaluate_ignoring_side_effects(e).is_none()
            && self.float_constant(e).is_none();
        _ = self.implicit_conversions.unknown_values.insert(key, answer);
        answer
    }

    /// Whether `info` is an integer constant expression to Clang
    /// (`CheckICE`): bcc's, except that Clang also asks it of the arm of a
    /// `?:` a constant condition does not take, and refuses what
    /// [`Self::refused_constant`] names. Clang's check is structural, so
    /// arithmetic that overflows or shifts by an oversized count stays an
    /// integer constant expression with the value its evaluator folds,
    /// where bcc keeps the value but not the mark; a division by zero or
    /// of the minimum by -1 is none to either.
    /// C99: §6.6 paragraphs 4 and 6, p. 95; PDF p. 107.
    pub(super) fn clang_ice(&mut self, info: super::ExpressionInfo<'tu>) -> bool {
        if !(Self::marked_clang_ice(info)
            || self.builtin_ice(info.expression) && self.folded_integer(info.expression).is_some())
            || self.refused_constant(info.expression)
        {
            return false;
        }
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(info.expression);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                // `CheckICE` asks of the operand a generic selection or
                // `__builtin_choose_expr` selects.
                | E::Generic(_) | E::Builtin(_) => {
                    if let Some(selected) = self.expression_info(e).selected_expression
                        && !std::ptr::eq(selected, e)
                    {
                        if !Self::marked_clang_ice(self.expression_info(selected)) {
                            return false;
                        }
                        work.push(selected);
                    }
                },
                | E::Conditional(c) => {
                    if !Self::marked_clang_ice(self.expression_info(c.then_expression))
                        || !Self::marked_clang_ice(self.expression_info(c.else_expression))
                    {
                        return false;
                    }
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | _ => {},
            }
        }
        true
    }

    /// Whether `e` is an integer constant expression to Clang through
    /// calls of builtins bcc folds, which `CheckICE` takes when they
    /// evaluate to an integer without an undefined operation
    /// (`CheckEvalInICE`): every leaf is marked one, or such a call whose
    /// arguments are.
    /// C99: §6.6 paragraph 6, p. 95; PDF p. 107.
    fn builtin_ice(&self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        let mut call = false;
        while let Some(e) = work.pop() {
            let info = self.expression_info(e);
            if Self::marked_clang_ice(info) {
                continue;
            }
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Unary {
                    operator: U::Plus | U::Minus | U::BitwiseNot | U::LogicalNot,
                    operand_expression,
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } if !is_assignment_operator(operator) && operator != B::Comma => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Call {
                    function_expression,
                    arguments,
                } if matches!(self.stripped(function_expression).kind, E::Identifier(name)
                        if self.context.string_cache.at(name.name).starts_with("__builtin")) =>
                {
                    for &argument in arguments.iter() {
                        if self.expression_info(argument).folding.exceptional() {
                            return false;
                        }
                        work.push(argument);
                    }
                    call = true;
                },
                | _ => return false,
            }
        }
        call
    }

    /// The mark [`Self::clang_ice`] starts from: bcc's, or an exceptional
    /// fold that kept a value.
    fn marked_clang_ice(info: super::ExpressionInfo<'tu>) -> bool {
        use super::expressions::ConstantFolding as F;
        info.ice || (info.integer.is_some() && matches!(info.folding, F::Wrapped | F::Undefined))
    }

    /// Whether `e`'s value rests on a `__builtin_constant_p` of an operand
    /// that does not fold, which Clang's evaluator answers only in a
    /// constant context: outside one (`TryGetExprRange`) the value is not
    /// folded, though bcc's semantic value is the constant context's zero.
    /// GNU extension: GCC manual, "Other Builtins".
    pub(super) fn unfolded_query(&mut self, e: &'tu Expression<'tu>) -> bool {
        if self.may_fold(e) {
            return false;
        }
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            if self.constant_query_call(e) {
                return true;
            }
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Unary {
                    operand_expression, ..
                }
                | E::Cast {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | _ => {},
            }
        }
        false
    }

    /// Whether Clang's integer constant expression (`CheckICE`, through
    /// `getIntegerConstantExpr`) refuses `e`, which bcc may fold all the
    /// same: a comma, `nullptr`, a floating operand that is no floating
    /// constant cast to an integer type, or such a cast of a value out of
    /// the integer's range, which is undefined. An oversized shift or a
    /// signed overflow Clang folds with a note, and keeps.
    /// C99: §6.6 paragraphs 3 and 6, p. 95; PDF p. 107; §6.3.1.4
    /// paragraph 1, p. 43; PDF p. 55.
    pub(super) fn refused_constant(&mut self, e: &'tu Expression<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression } => work.push(expression),
                | E::Cast {
                    operand_expression, ..
                } => {
                    let target = self.expression_info(e).ty;
                    let operand = self.stripped(operand_expression);
                    if self.integer_type(target).is_some()
                        && self
                            .float_semantics(self.expression_info(operand).ty)
                            .is_some()
                    {
                        if !matches!(operand.kind, E::Constant(_)) {
                            return true;
                        }
                        if let Some((bits, signed)) = self.integer_type(target)
                            && let Some(Value::Floating(value)) =
                                self.evaluate_ignoring_side_effects(operand)
                            && floating_to_integer(value.real, bits, signed).is_none()
                        {
                            return true;
                        }
                        continue;
                    }
                    work.push(operand_expression);
                },
                | E::Nullptr
                | E::Binary {
                    operator: B::Comma, ..
                } => return true,
                | E::Constant(_) if self.float_semantics(self.expression_info(e).ty).is_some() =>
                    return true,
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | E::Unary {
                    operand_expression, ..
                } => work.push(operand_expression),
                | E::Conditional(c) | E::OmittedConditional(c) => {
                    work.push(c.condition_expression);
                    work.push(c.then_expression);
                    work.push(c.else_expression);
                },
                | E::Call { arguments, .. } => work.extend(arguments.iter().copied()),
                | _ => {},
            }
        }
        false
    }

    /// Whether Clang's evaluator may fold `e` to a constant: no object is
    /// read nor any function called on the way to its value, except within
    /// what the evaluator ignores (a comma's left operand) or skips (an
    /// operand a constant condition does not take). Unsure answers are yes,
    /// so the walk errs toward silence. Kept per root walked.
    pub(super) fn may_fold(&mut self, e: &'tu Expression<'tu>) -> bool {
        let e = self.stripped(e);
        let key = std::ptr::from_ref(e).addr();
        if let Some(&answer) = self.implicit_conversions.foldable.get(&key) {
            return answer;
        }
        // A `const` object whose initializer reads it folds to nothing.
        _ = self.implicit_conversions.foldable.insert(key, false);
        let answer = match e.kind {
            | E::Constant(_)
            | E::SizeofExpr(_)
            | E::SizeofType(_)
            | E::AlignofExpr(_)
            | E::AlignofType(_)
            | E::Countof(_)
            | E::Boolean(_)
            | E::Nullptr
            // A string a builtin reads, as `__builtin_nan("")`'s.
            | E::StringLiteral(_)
            | E::Generic(_) => true,
            | E::StatementExpression(block) => self.statement_expression_may_fold(block),
            // An enumeration constant, or a `const` object (not `volatile`,
            // not a parameter) whose initializer folds: what Clang's
            // evaluator reads in C (`VarDecl::evaluateValue`), at file
            // scope, `static` or local alike.
            // C99: §6.7.3 paragraph 3, p. 108; PDF p. 120.
            | E::Identifier(_) => match self.expression_info(e).binding {
                | None => true,
                | Some(binding) => {
                    let data = self.bindings[binding];
                    match data.kind {
                        | BindingKind::Enumerator => true,
                        | BindingKind::Object
                            if data.ty.qualifiers.contains(super::TypeQualifiers::CONST)
                                && !data
                                    .ty
                                    .qualifiers
                                    .contains(super::TypeQualifiers::VOLATILE) =>
                            self.constant_scalar(binding)
                                .is_some_and(|initializer| self.may_fold(initializer)),
                        | _ => false,
                    }
                },
            },
            // A member or an element of a `const` object (not `volatile`,
            // not a parameter), which Clang's evaluator reads from the
            // object's initializer as it reads a scalar's.
            // C99: §6.7.3 paragraph 3, p. 108; PDF p. 120.
            | E::DirectMember {
                base_expression, ..
            } => self.const_object_part(base_expression),
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                right_expression,
            } =>
                self.array_operand(left_expression)
                    && self.const_object_part(left_expression)
                    && self.may_fold(right_expression),
            | E::Binary {
                operator: B::Comma,
                right_expression,
                ..
            } => self.may_fold(right_expression),
            | E::Binary {
                operator: B::LogicalAnd | B::LogicalOr,
                left_expression,
                ..
            } => self.may_fold(left_expression),
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } =>
                !is_assignment_operator(operator)
                    && self.may_fold(left_expression)
                    && self.may_fold(right_expression),
            | E::Unary {
                operator,
                operand_expression,
            } =>
                !matches!(
                    operator,
                    U::PreIncrement | U::PreDecrement | U::PostIncrement | U::PostDecrement
                ) && self.may_fold(operand_expression),
            | E::Cast {
                operand_expression, ..
            } => self.may_fold(operand_expression),
            // A condition the evaluator folds decides which arm it reads.
            | E::Conditional(c) | E::OmittedConditional(c) =>
                match self.walk_condition_truth(c.condition_expression) {
                    | Some(true) => self.may_fold(c.then_expression),
                    | Some(false) => self.may_fold(c.else_expression),
                    | None =>
                        self.may_fold(c.condition_expression)
                            && (self.may_fold(c.then_expression)
                                || self.may_fold(c.else_expression)),
                },
            | E::Builtin(builtin) => builtin.operands.iter().all(|operand| match *operand {
                | SyntaxOperand::Expression(operand) => self.may_fold(operand),
                | _ => true,
            }),
            | E::Call {
                function_expression,
                arguments,
            } => {
                // A builtin Clang folds, as `__builtin_expect` or
                // `__builtin_ffs`, named as a function.
                matches!(self.stripped(function_expression).kind, E::Identifier(name)
                    if self.context.string_cache.at(name.name).starts_with("__builtin"))
                    && arguments.iter().all(|&argument| self.may_fold(argument))
            },
            | _ => false,
        };
        _ = self.implicit_conversions.foldable.insert(key, answer);
        answer
    }

    /// Whether `e` designates a `const` object or a part of one, not
    /// `volatile` and not a parameter, through members and elements: what
    /// [`Self::may_fold`] reads a member or an element of.
    fn const_object_part(&mut self, e: &'tu Expression<'tu>) -> bool {
        let e = self.stripped(e);
        match e.kind {
            | E::DirectMember {
                base_expression, ..
            } => self.const_object_part(base_expression),
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                right_expression,
            } =>
                self.array_operand(left_expression)
                    && self.const_object_part(left_expression)
                    && self.may_fold(right_expression),
            | E::Identifier(_) => {
                let Some(binding) = self.expression_info(e).binding else {
                    return false;
                };
                let data = self.bindings[binding];
                if !matches!(data.kind, BindingKind::Object) {
                    return false;
                }
                // The object itself holds the part: an array or a
                // structure, not a pointer, whose element is another
                // object's.
                if matches!(self.types.nodes[data.ty.index], TypeKind::Pointer(_)) {
                    return false;
                }
                let mut ty = data.ty;
                loop {
                    if ty.qualifiers.contains(super::TypeQualifiers::VOLATILE) {
                        return false;
                    }
                    if ty.qualifiers.contains(super::TypeQualifiers::CONST) {
                        return true;
                    }
                    match self.types.nodes[ty.index] {
                        | TypeKind::Array(element, _) => ty = element,
                        | _ => return false,
                    }
                }
            },
            | _ => false,
        }
    }

    /// Whether the subscripted operand `e` is an array, whose elements are
    /// the object's own, rather than a pointer to another object's.
    fn array_operand(&self, e: &'tu Expression<'tu>) -> bool {
        let ty = self.expression_info(self.stripped(e)).ty;
        matches!(self.types.nodes[ty.index], TypeKind::Array(..))
    }

    /// [`Self::may_fold`] of a statement expression, which Clang's
    /// evaluator runs item by item: each declaration's initializer and the
    /// value must fold, and in C it reads no variable that is not `const`,
    /// the block's own included; another statement is an unsure yes. GNU
    /// extension: GCC manual, "Statements and Declarations in Expressions".
    fn statement_expression_may_fold(
        &mut self,
        block: &'tu crate::translation_phases::parsing::syntax::Statement<'tu>,
    ) -> bool {
        use crate::translation_phases::parsing::{
            declaration_syntax::InitializerType,
            syntax::{
                BlockItem,
                StatementType,
            },
        };
        let StatementType::Compound { items } = block.kind else {
            return true;
        };
        let Some((_, value)) = self.statement_expression_tail(block) else {
            return false;
        };
        for item in items {
            match *item {
                | BlockItem::Declaration(declaration) =>
                    for init in declaration.init_declarators {
                        if let Some(initializer) = init.initializer
                            && let InitializerType::AssignmentExpression(e) = initializer.kind
                            && !self.may_fold(e)
                        {
                            return false;
                        }
                    },
                | BlockItem::Statement(_) | BlockItem::FunctionDefinition(_) => {},
            }
        }
        self.may_fold(value)
    }

    /// The parameter types of the function `callee` names when its type
    /// has no prototype but an old-style definition gave it parameters.
    /// C99: §6.5.2.2p6, p. 72; PDF p. 84.
    fn old_style_parameters(&self, callee: &'tu Expression<'tu>) -> Option<&'tu [TypeId]> {
        let mut ty = self.expression_info(callee).ty.unqualified();
        if let TypeKind::Pointer(target) = self.types.nodes[ty.index] {
            ty = target.unqualified();
        }
        match self.types.nodes[ty.index] {
            | TypeKind::Function {
                parameters,
                prototype: false,
                ..
            } if !parameters.is_empty() => Some(parameters),
            | _ => None,
        }
    }

    pub(super) fn is_atomic(&self, ty: TypeId) -> bool {
        matches!(self.types.nodes[ty.index], TypeKind::Atomic(_))
    }

    /// `AnalyzeCompoundAssignment`: both operands, then the floating result
    /// stored in the left one.
    fn analyze_compound_assignment(
        &mut self,
        e: &'tu Expression<'tu>,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        work: &mut ArenaVec<'_, Item<'tu>>,
    ) {
        let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
        // Clang's left operand keeps its type; its computation type is no
        // conversion of its own.
        let left_type = self.expression_info(left).ty;
        work.push(Item {
            e:      left,
            target: left_type,
            cc:     operator,
            dead:   self.implicit_conversions.dead,
        });
        work.push(Item {
            e:      right,
            target: self.converted_or_own(right),
            cc:     operator,
            dead:   self.implicit_conversions.dead,
        });
        // The computation's type: the right operand's after its conversion,
        // or the left one's where that is floating.
        let computation = {
            let converted = self.converted_or_own(right);
            if self.float_semantics(converted).is_none()
                && self.float_semantics(left_type).is_some()
            {
                left_type
            } else {
                converted
            }
        };
        let Some(computed) = self.float_semantics(computation) else {
            return;
        };
        if self.builtin_integer(left_type) {
            let site = Self::clang_location(e);
            let source = self.converted_or_own(right);
            self.conversion_warning(
                G::FloatConversion,
                site,
                source,
                left_type,
                "implicit conversion turns floating-point number into integer",
            );
            return;
        }
        let Some(stored) = self.float_semantics(left_type) else {
            return;
        };
        if self.floating_rank(left_type) < self.floating_rank(computation)
            && stored.0 != computed.0
            && !self.in_system_macro_context(operator)
        {
            let source = self.converted_or_own(right);
            // `DiagnoseImpCast` of the operand as written: a parenthesized
            // one at its `(`.
            let site = Self::clang_location(right);
            self.conversion_warning(
                G::ImplicitFloatConversion,
                site,
                source,
                left_type,
                "implicit conversion when assigning computation result loses floating-point \
                 precision",
            );
        }
    }

    /// Clang's `checkEnumArithmeticConversions`: the usual arithmetic
    /// conversions of an enumeration and a floating operand, or of two
    /// enumeration types, reported at the operator `site`.
    /// C99: §6.3.1.8p1, pp. 44-45; PDF pp. 56-57.
    fn check_enum_arithmetic(
        &mut self,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        kind: ArithmeticKind,
        site: SourceVectors,
    ) {
        let left = self.stripped(left);
        let right = self.stripped(right);
        let left_type = self.expression_info(left).ty;
        let right_type = self.expression_info(right).ty;
        // Both operands must be arithmetic for the conversions to apply.
        let arithmetic = |analyzer: &Self, ty: TypeId| {
            analyzer.integer_type(ty).is_some() || analyzer.float_semantics(ty).is_some()
        };
        if !arithmetic(self, left_type) || !arithmetic(self, right_type) {
            return;
        }
        let left_enum = self
            .enum_constant_tag(left)
            .or_else(|| self.enum_tag(left_type));
        let right_enum = self
            .enum_constant_tag(right)
            .or_else(|| self.enum_tag(right_type));
        let left_float = self.float_semantics(left_type).is_some();
        let right_float = self.float_semantics(right_type).is_some();
        let compound = kind == ArithmeticKind::CompoundAssignment;
        let spelled = |analyzer: &mut Self, tag: Option<usize>, ty: TypeId| match tag {
            | Some(tag) => {
                let ty = analyzer.types.intern(TypeKind::Tag(tag));
                analyzer.type_spelling(ty.unqualified(), false)
            },
            | None => analyzer.type_spelling(ty.unqualified(), false),
        };
        let (Some(left_name), Some(right_name)) = (
            spelled(self, left_enum, left_type),
            spelled(self, right_enum, right_type),
        ) else {
            return;
        };
        if (!compound && left_enum.is_some() && right_float) || (right_enum.is_some() && left_float)
        {
            let (first, second) = if left_enum.is_some() && !left_float {
                ("enumeration", "floating-point")
            } else {
                ("floating-point", "enumeration")
            };
            let text = format_in!(
                self.scratch,
                "{} {first} type '{left_name}' {} {second} type '{right_name}'",
                kind.words(),
                kind.joiner()
            );
            self.report_conversion(G::EnumFloatConversion, site, text);
        } else if !compound
            && let (Some(left_tag), Some(right_tag)) = (left_enum, right_enum)
            && left_tag != right_tag
        {
            let named = self.types.tags[left_tag].name.is_some()
                && self.types.tags[right_tag].name.is_some();
            let group = if named {
                match kind {
                    | ArithmeticKind::Conditional => G::EnumCompareConditional,
                    | ArithmeticKind::Comparison => G::EnumCompare,
                    | _ => G::EnumEnumConversion,
                }
            } else {
                G::AnonEnumEnumConversion
            };
            let text = format_in!(
                self.scratch,
                "{} different enumeration types ('{left_name}' and '{right_name}')",
                kind.words()
            );
            self.report_conversion(group, site, text);
        }
    }

    /// `e` without the forms Clang's `IgnoreParenImpCasts` passes:
    /// parentheses, `__extension__` and the operand a selection makes.
    fn stripped(&self, e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
        self.selected_operand(e)
    }

    fn same_type(a: TypeId, b: TypeId) -> bool {
        a.unqualified() == b.unqualified()
    }

    /// Whether `group` may report: it is on somewhere in the unit.
    fn group_may_warn(&self, group: G) -> bool {
        self.context
            .configuration
            .diagnostic_severity(group)
            .is_some()
    }

    /// Reports `words`, a conversion of a `from` value to `to`, at `site`,
    /// as Clang words them: `words: 'from' to 'to'`.
    fn conversion_warning(
        &mut self,
        group: G,
        site: SourceVectors,
        from: TypeId,
        to: TypeId,
        words: &str,
    ) {
        let (Some(from), Some(to)) = (
            self.type_spelling(from.unqualified(), false),
            self.type_spelling(to.unqualified(), false),
        ) else {
            return;
        };
        let text = format_in!(self.scratch, "{words}: '{from}' to '{to}'");
        self.report_conversion(group, site, text);
    }

    fn report_conversion(&mut self, group: G, site: SourceVectors, text: &str) {
        let name = self.context.string_cache.intern(text);
        self.spelled_group_diagnostic(
            group,
            SemanticErrorKind::ValueWarning(group),
            site,
            Some(name),
            site,
        );
    }

    /// The same, reported only where the code runs (Clang's
    /// `DiagRuntimeBehavior`).
    fn report_conversion_if_reachable(
        &mut self,
        group: G,
        e: &'tu Expression<'tu>,
        site: SourceVectors,
        text: &str,
    ) {
        // Inside a function the reachability analysis drops a report in
        // code that never runs; outside one Clang builds the
        // initializer's graph for the same question.
        if self.implicit_conversions.in_case
            || self.functions.current.is_none() && self.implicit_conversions.dead
        {
            return;
        }
        let name = self.context.string_cache.intern(text);
        self.warn_if_reachable(
            e,
            group,
            SemanticErrorKind::ValueWarning(group),
            site,
            Some(name),
        );
    }

    /// Clang's `CheckImplicitConversion` of `e`, with its implicit
    /// conversions, to `target`, in the context that starts at `cc`.
    /// `conditional` is set when the operand of a conditional changes sign
    /// (Clang's `ICContext`).
    fn check_conversion(
        &mut self,
        e: &'tu Expression<'tu>,
        target: TypeId,
        cc: SourceVectors,
        conditional: Option<&mut bool>,
        owned_constants: bool,
    ) {
        #[cfg(test)]
        self.review_step(6);
        // No assignment check sees a case value's conversion.
        let owned_constants = owned_constants || self.implicit_conversions.in_case;
        let source = self.expression_info(e).ty;
        if Self::same_type(source, target)
            || matches!(self.types.nodes[source.index], TypeKind::Atomic(_))
            || matches!(self.types.nodes[target.index], TypeKind::Atomic(_))
        {
            return;
        }
        let site = Self::clang_location(e);
        let target_bool = self.is_bool_type(target);
        if target_bool && matches!(e.kind, E::StringLiteral(_)) {
            self.conversion_warning(
                G::StringConversion,
                site,
                source,
                target,
                "implicit conversion turns string literal into bool",
            );
            return;
        }
        // With only the default groups on, what is left to report needs a
        // constant integer operand or an enumeration made another; an
        // operand that cannot be a constant to Clang is not evaluated.
        if self.implicit_conversions.defaults_only
            && !(self.enum_tag(source).is_some() && self.enum_tag(target).is_some())
            && !(self.may_fold(e)
                && matches!(
                    self.evaluate_ignoring_side_effects(e),
                    Some(Value::Integer(_))
                ))
        {
            return;
        }
        // A warning is given only where bcc has established what Clang
        // establishes: an operand whose value Clang's evaluator may find and
        // bcc's does not is judged by none of the checks below, which may
        // miss a warning but never adds one. Each range below is checked the
        // same way ([`ConversionState::unknown`]).
        if self.value_unknown(e) {
            return;
        }
        self.implicit_conversions.unknown = false;
        // Complex values: a complex value made a real one loses its
        // imaginary part; otherwise the parts' types are checked.
        let (source_part, target_part) =
            match (self.complex_part(source), self.complex_part(target)) {
                | (Some(from), Some(to)) => (from, to),
                | (Some(_), None) => {
                    if !self.in_system_macro_context(cc) && !target_bool {
                        self.conversion_warning(
                            G::Conversion,
                            site,
                            source,
                            target,
                            "implicit conversion discards imaginary component",
                        );
                    }
                    return;
                },
                | _ => (source, target),
            };
        if let Some((source_precision, source_rank)) = self.float_semantics(source_part) {
            if let Some((target_precision, target_rank)) = self.float_semantics(target_part) {
                if source_rank > target_rank && source_precision != target_precision {
                    // A constant the narrower type holds exactly is no
                    // loss.
                    if self.constant_fits(e, target_part) {
                        return;
                    }
                    if !self.in_system_macro_context(cc) {
                        self.conversion_warning(
                            G::ImplicitFloatConversion,
                            site,
                            source,
                            target,
                            "implicit conversion loses floating-point precision",
                        );
                    }
                }
                return;
            }
            if self.builtin_integer(target_part) && !self.in_system_macro_context(cc) {
                self.check_floating_to_integer(e, source, target, site);
            }
            return;
        }
        // An integer made a floating value with fewer significand bits.
        if let Some(precision) = self
            .float_semantics(target_part)
            .map(|(precision, _)| precision)
            && self.integer_type(source_part).is_some()
        {
            if self.builtin_integer(source_part) {
                let width = self.integer_type(source_part).map_or(0, |(bits, _)| bits);
                let range = self.clang_range(e, width);
                if self.implicit_conversions.unknown {
                    return;
                }
                // A constant is checked as a constant
                // (`-Wimplicit-const-int-float-conversion`), an overflowing
                // one too: Clang's `getIntegerConstantExpr` takes it. An
                // operand that may be one to Clang (a builtin's call, a
                // comparison of null pointers) is left alone.
                if range.width > precision
                    && self.expression_info(e).constant != super::ConstantClass::Arithmetic
                    && !self.may_fold(e)
                    && let (Some(from), Some(to)) = (
                        self.type_spelling(source.unqualified(), false),
                        self.type_spelling(target.unqualified(), false),
                    )
                {
                    let text = format_in!(
                        self.scratch,
                        "implicit conversion from '{from}' to '{to}' may lose precision"
                    );
                    self.report_conversion(G::ImplicitIntFloatConversion, site, text);
                }
            }
            return;
        }
        let (Some((source_bits, source_signed)), Some((target_bits, target_signed))) =
            (self.integer_type(source), self.integer_type(target))
        else {
            return;
        };
        if target_bool {
            return;
        }
        let range = self.clang_range(e, source_bits);
        if self.implicit_conversions.unknown {
            return;
        }
        let target_range_signed = target_signed;
        if range.width > target_bits {
            // A constant is reported as a constant conversion, where the
            // code runs; an assignment's own check reports one to a type it
            // models ([`Self::owns_constant`]).
            if let Some(Value::Integer(value)) = self.evaluate_ignoring_side_effects(e) {
                if (owned_constants
                    || self.owns_constant(target)
                    || !self.assignment_check_folds(e))
                    && !self.in_system_macro_context(cc)
                    && let Some(text) = self.constant_change_text(source, target, value)
                {
                    self.report_conversion_if_reachable(G::ConstantConversion, e, site, text);
                }
                return;
            }
            if self.in_system_macro_context(cc) {
                return;
            }
            if matches!(
                e.kind,
                E::Unary {
                    operator: U::Minus,
                    ..
                }
            ) {
                let (Some(from), Some(to)) = (
                    self.type_spelling(source.unqualified(), false),
                    self.type_spelling(target.unqualified(), false),
                ) else {
                    return;
                };
                let text = format_in!(
                    self.scratch,
                    "implicit conversion loses integer precision: '{from}' to '{to}' on negation"
                );
                self.report_conversion(G::ImplicitIntConversionOnNegation, site, text);
                return;
            }
            if target_bits == 32 && source_bits == 64 {
                let (Some(from), Some(to)) = (
                    self.type_spelling(source.unqualified(), false),
                    self.type_spelling(target.unqualified(), false),
                ) else {
                    return;
                };
                let text = format_in!(
                    self.scratch,
                    "implicit conversion loses integer precision: '{from}' to '{to}'"
                );
                self.report_conversion_if_reachable(G::Shorten64To32, e, site, text);
                return;
            }
            self.conversion_warning(
                G::ImplicitIntConversion,
                site,
                source,
                target,
                "implicit conversion loses integer precision",
            );
            return;
        }
        if target_bits > source_bits
            && matches!(
                e.kind,
                E::Unary {
                    operator: U::Minus,
                    ..
                }
            )
            && !source_signed
        {
            if target_signed {
                self.report_conversion(
                    G::SignConversion,
                    site,
                    "the resulting value is always non-negative after implicit conversion",
                );
            } else {
                self.report_conversion(
                    G::ImplicitIntConversion,
                    site,
                    "higher order bits are zeroes after implicit conversion",
                );
            }
            return;
        }
        // A positive constant exactly as wide as a signed target becomes
        // negative there: a constant conversion, reported by the
        // assignment's check.
        if target_bits == range.width
            && target_range_signed
            && range.non_negative
            && source_signed
            && let Some(Value::Integer(value)) = self.evaluate_ignoring_side_effects(e)
            && !self.in_system_macro_context(cc)
            && self.same_width_constant(e, target, cc)
        {
            if (owned_constants || self.owns_constant(target) || !self.assignment_check_folds(e))
                && let Some(text) = self.constant_change_text(source, target, value)
            {
                self.report_conversion(G::ConstantConversion, site, text);
            }
            return;
        }
        let source_enum = self.enum_tag(source);
        let target_enum = self.enum_tag(target);
        if !(source_enum.is_some() && target_enum.is_some())
            && ((!target_signed && !range.non_negative)
                || (target_signed && range.non_negative && range.width == target_bits))
        {
            if self.in_system_macro_context(cc) {
                return;
            }
            let builtin = |analyzer: &Self, ty: TypeId| {
                matches!(
                    analyzer.types.nodes[ty.unqualified().index],
                    TypeKind::Scalar(_)
                )
            };
            if builtin(self, source) && builtin(self, target) && source_signed == target_signed {
                return;
            }
            let words = if let Some(flag) = conditional {
                *flag = true;
                "operand of ? changes signedness"
            } else {
                "implicit conversion changes signedness"
            };
            self.conversion_warning(G::SignConversion, site, source, target, words);
        }
        // An enumeration's value, or an enumeration constant, made a value
        // of another enumeration type.
        let source_enum = self.enum_constant_tag(e).or(source_enum);
        if let (Some(from), Some(to)) = (source_enum, target_enum)
            && from != to
            && self.types.tags[from].name.is_some()
            && self.types.tags[to].name.is_some()
            && !self.in_system_macro_context(cc)
        {
            let from_type = self.types.intern(TypeKind::Tag(from));
            let (Some(from_name), Some(to_name)) = (
                self.type_spelling(from_type.unqualified(), false),
                self.type_spelling(target.unqualified(), false),
            ) else {
                return;
            };
            let text = format_in!(
                self.scratch,
                "implicit conversion from enumeration type '{from_name}' to different enumeration \
                 type '{to_name}'"
            );
            self.report_conversion(G::ImplicitEnumEnumCast, site, text);
        }
        let _ = source_bits;
    }

    /// Whether this walk reports a constant's conversion to `target`: the
    /// assignment's own check (`value_warnings.rs`) reports one to a
    /// standard integer type narrower than 128 bits, other than `_Bool`.
    fn owns_constant(&self, target: TypeId) -> bool {
        let modeled = matches!(
            self.types.nodes[self.types.non_atomic(target).unqualified().index],
            TypeKind::Scalar(scalar) if scalar != Scalar::Bool
        ) && self
            .integer_type(target)
            .is_some_and(|(bits, _)| bits < 128);
        !modeled
    }

    /// Clang's `warn_impcast_integer_precision_constant`: the constant
    /// `value` of type `source` changes value in `target`.
    fn constant_change_text(
        &mut self,
        source: TypeId,
        target: TypeId,
        value: super::Integer,
    ) -> Option<&'tu str> {
        let (bits, signed) = self.integer_type(target)?;
        let from = self.type_spelling(source.unqualified(), false)?;
        let to = self.type_spelling(target.unqualified(), false)?;
        let original = value.to_i128()?;
        // `PrettyPrintInRange`: the value's low bits in the target's range.
        let kept = if bits == 0 {
            0
        } else if signed {
            sign_extended(original, bits)
        } else {
            low_bits(original, bits)
        };
        let text = format_in!(
            self.scratch,
            "implicit conversion from '{from}' to '{to}' changes value from {value} to {kept}"
        );
        Some(self.types.tu.alloc_str(text))
    }

    /// `isSameWidthConstantConversion`: the constant is not an integer
    /// literal spelled from `0` (a bit pattern), and the conversion's
    /// context is no `{` of a character's initializer list.
    /// C99: §6.4.4.1p1-4, pp. 54-55; PDF pp. 66-67.
    fn same_width_constant(
        &self,
        e: &'tu Expression<'tu>,
        target: TypeId,
        cc: SourceVectors,
    ) -> bool {
        let inner = self.stripped(e);
        if matches!(inner.kind, E::Constant(Constant::Integer(_)))
            && self
                .context
                .source_spelling(Context::first_token_vector(inner.source_vectors))
                .is_some_and(|text| text.starts_with('0'))
        {
            return false;
        }
        // `isCharType`: plain `char` alone.
        let character = matches!(
            self.types.nodes[target.unqualified().index],
            TypeKind::Scalar(Scalar::Char)
        );
        !(character
            && (self.implicit_conversions.in_braces
                || self
                    .context
                    .source_spelling(Context::first_token_vector(cc))
                    .is_some_and(|text| text.starts_with('{'))))
    }

    /// Whether `ty` is one of the standard integer types or `_Bool` (a
    /// Clang `BuiltinType`), not an enumeration or a bit-precise type.
    pub(super) fn builtin_integer(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[ty.unqualified().index],
            TypeKind::Scalar(_)
        ) && self.integer_type(ty).is_some()
    }

    /// `DiagnoseFloatingImpCast`: the floating value `e` made a value of the
    /// integer type `target`.
    fn check_floating_to_integer(
        &mut self,
        e: &'tu Expression<'tu>,
        source: TypeId,
        target: TypeId,
        site: SourceVectors,
    ) {
        let is_bool = self.is_bool_type(target);
        let mut inner = self.stripped(e);
        if let E::Unary {
            operator: U::Minus | U::Plus,
            operand_expression,
        } = inner.kind
        {
            inner = self.stripped(operand_expression);
        }
        let literal = matches!(e.kind, E::Constant(Constant::Float(_)))
            || matches!(inner.kind, E::Constant(Constant::Float(_)));
        let float_integer = "implicit conversion turns floating-point number into integer";
        // A literal is reported where an assignment converts it
        // (`-Wliteral-conversion`).
        if literal {
            return;
        }
        let Some(value) = self.float_constant(e) else {
            self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
            return;
        };
        let Some((bits, signed)) = self.integer_type(target) else {
            return;
        };
        let (outcome, integer) = float_text::to_integer(value, bits, signed);
        if outcome == float_text::Converted::Exact {
            self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
            return;
        }
        let (Some(from), Some(to)) = (
            self.type_spelling(source.unqualified(), false),
            self.type_spelling(target.unqualified(), false),
        ) else {
            return;
        };
        if !is_bool && outcome == float_text::Converted::Invalid {
            let text = format_in!(
                self.scratch,
                "implicit conversion of out of range value from '{from}' to '{to}' is undefined"
            );
            self.report_conversion(G::FloatOverflowConversion, site, text);
            return;
        }
        let digits = self.clang_float_digits(source);
        let mut written = ArenaString::new_in(self.scratch);
        float_text::append_text(&mut written, value, digits, self.scratch);
        let (group, words) = if integer == Some(0) {
            if value.is_zero() {
                self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
                return;
            }
            (G::FloatZeroConversion, "changes non-zero value from")
        } else {
            // The type's largest or smallest value, which only a type of
            // at most 128 bits gives as an `i128`.
            let extreme = integer.is_some_and(|integer| {
                if signed {
                    let bound = 1_i128.checked_shl(bits.saturating_sub(1).min(127));
                    bits <= 128
                        && bound.is_some_and(|bound| {
                            integer == bound.wrapping_sub(1) || integer == bound.wrapping_neg()
                        })
                } else {
                    integer >= 0
                        && 1_u128
                            .checked_shl(bits)
                            .is_some_and(|bound| integer.cast_unsigned() == bound - 1)
                }
            });
            if !extreme {
                self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
                return;
            }
            (G::FloatOverflowConversion, "changes value from")
        };
        let kept = if is_bool {
            if value.is_zero() { "false" } else { "true" }
        } else {
            let Some(integer) = integer else {
                return;
            };
            &*format_in!(self.scratch, "{integer}")
        };
        let text = format_in!(
            self.scratch,
            "implicit conversion from '{from}' to '{to}' {words} {written} to {kept}"
        );
        self.report_conversion(group, site, text);
    }

    /// `AnalyzeBitFieldAssignment`: a constant stored in a bit-field of
    /// `width` bits and type `ty` that does not hold it. Returns whether it
    /// reported one.
    fn check_bit_field_store(
        &mut self,
        ty: TypeId,
        width: u32,
        value: &'tu Expression<'tu>,
        site: SourceVectors,
    ) -> bool {
        let Some(BitFieldTruncation {
            original_value,
            kept,
            one_bit,
        }) = self.bit_field_truncation(ty, width, value)
        else {
            return false;
        };
        let original = self.stripped(value);
        let Some(from) = self.type_spelling(self.expression_info(original).ty.unqualified(), false)
        else {
            return false;
        };
        let text = if one_bit {
            format_in!(
                self.scratch,
                "implicit truncation from '{from}' to a one-bit wide bit-field changes value from \
                 {original_value} to {kept}"
            )
        } else {
            format_in!(
                self.scratch,
                "implicit truncation from '{from}' to bit-field changes value from \
                 {original_value} to {kept}"
            )
        };
        let group = if one_bit {
            G::SingleBitBitFieldConstantConversion
        } else {
            G::BitFieldConstantConversion
        };
        self.report_conversion(group, site, text);
        true
    }

    /// The change `AnalyzeBitFieldAssignment` finds in the constant `value`
    /// stored in a bit-field of `width` bits and type `ty`, if it finds one;
    /// Clang then checks no conversion of the stored value.
    pub(super) fn bit_field_truncation(
        &mut self,
        ty: TypeId,
        width: u32,
        value: &'tu Expression<'tu>,
    ) -> Option<BitFieldTruncation> {
        if self.is_bool_type(ty) {
            return None;
        }
        let original = self.stripped(value);
        let Some(Value::Integer(constant)) = self.evaluate_ignoring_side_effects(original) else {
            return None;
        };
        let number = constant.to_i128()?;
        // `true` from a system header stored in a one-bit field means the
        // field is a truth value.
        if width == 1
            && number == 1
            && self.in_system_macro_context(original.source_vectors)
            && self.context.outermost_macro_name(original.source_vectors) == Some("true")
        {
            return None;
        }
        let negative = constant.signed && number < 0;
        let mut original_width = constant.bits;
        // A negation or complement is measured by its significant bits,
        // its bit pattern read as signed (`APInt::getSignificantBits`), so
        // `-1u` and `~0u` take one bit.
        if (!constant.signed || negative)
            && matches!(
                original.kind,
                E::Unary {
                    operator: U::Minus | U::BitwiseNot,
                    ..
                }
            )
        {
            let pattern = sign_extended(number, constant.bits);
            original_width = if pattern < 0 {
                129 - pattern.leading_ones()
            } else {
                129 - pattern.leading_zeros()
            };
        }
        if original_width <= width {
            return None;
        }
        let signed_field = self.integer_type(ty).is_some_and(|(_, signed)| signed);
        // The value the bit-field keeps, read as the field's sign.
        let kept = if signed_field {
            sign_extended(number, width)
        } else {
            low_bits(number, width)
        };
        // `APSInt::isSameValue` compares the two values themselves.
        let original_value = if constant.signed {
            number
        } else {
            low_bits(number, constant.bits)
        };
        (original_value != kept).then_some(BitFieldTruncation {
            original_value,
            kept,
            one_bit: width == 1 && number == 1,
        })
    }

    fn is_bool_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[ty.unqualified().index],
            TypeKind::Scalar(Scalar::Bool)
        )
    }

    /// The part type of a complex floating or integer type.
    /// C99: §6.2.5 paragraph 11, p. 34; PDF p. 46.
    fn complex_part(&mut self, ty: TypeId) -> Option<TypeId> {
        let TypeKind::Scalar(scalar) = self.types.nodes[ty.unqualified().index] else {
            return None;
        };
        let part = scalar.real_type();
        (part != scalar).then(|| self.types.scalar(part))
    }

    /// A real floating type's significand bits and its rank among the
    /// floating types (`getFloatingTypeSemanticOrder`).
    fn float_semantics(&self, ty: TypeId) -> Option<(u32, u32)> {
        let TypeKind::Scalar(scalar) = self.types.nodes[ty.unqualified().index] else {
            return None;
        };
        // `_Float32` and the like have a standard type's format.
        match TypeKind::Scalar(scalar.representation()) {
            | TypeKind::Scalar(Scalar::BFloat16) => Some((8, 0)),
            | TypeKind::Scalar(Scalar::Float16 | Scalar::Fp16) => Some((11, 1)),
            | TypeKind::Scalar(Scalar::Float) => Some((24, 2)),
            | TypeKind::Scalar(Scalar::Double) => Some((53, 3)),
            // `long double` has the target's format: `double`'s (MSVC),
            // binary128 (WebAssembly, AArch64 Linux) or x87's.
            | TypeKind::Scalar(Scalar::LongDouble) => {
                let target = self.types.target;
                Some(if target.long_double_is_double() {
                    (53, 3)
                } else if target.long_double_is_binary128() {
                    (113, 5)
                } else {
                    (64, 4)
                })
            },
            | TypeKind::Scalar(Scalar::Float128) => Some((113, 5)),
            | _ => None,
        }
    }

    fn floating_rank(&self, ty: TypeId) -> u32 {
        self.float_semantics(ty).map_or(0, |(_, rank)| rank)
    }

    /// Whether the floating `value` keeps its value rounded to `ty`
    /// (`IsSameFloatAfterCast`).
    fn same_after_round(&self, value: crate::float_parsing::LongDouble, ty: TypeId) -> bool {
        let Some((precision, _)) = self.float_semantics(ty) else {
            return false;
        };
        if value.is_nan() || value.is_infinite() || value.is_zero() {
            return true;
        }
        let Some((_, biased, significand)) = value.x87_parts() else {
            return false;
        };
        let exponent = i32::from(biased) - 16383;
        let Some((maximum, minimum)) = exponent_range(precision) else {
            return true;
        };
        if exponent > maximum {
            return false;
        }
        // Below the smallest normal exponent fewer bits are kept.
        let kept = if exponent < minimum {
            precision.saturating_sub((minimum - exponent).unsigned_abs())
        } else {
            precision
        };
        kept != 0 && significand.trailing_zeros() >= 64 - kept
    }

    /// The enumeration tag of type `ty`, if it is one.
    pub(super) fn enum_tag(&self, ty: TypeId) -> Option<usize> {
        match self.types.nodes[ty.unqualified().index] {
            | TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Enum => Some(id),
            | _ => None,
        }
    }

    /// The enumeration an enumeration constant `e` names belongs to (Clang's
    /// `getEnumCoercedType`).
    fn enum_constant_tag(&self, e: &'tu Expression<'tu>) -> Option<usize> {
        let E::Identifier(_) = e.kind else {
            return None;
        };
        let binding = self.expression_info(e).binding?;
        (self.bindings[binding].kind == BindingKind::Enumerator)
            .then(|| self.reachability.enumerator_tags.get(&binding).copied())
            .flatten()
    }
}

/// Which operation brings its operands to a common type (Clang's
/// `ArithConvKind`), which its enumeration warnings name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ArithmeticKind {
    Arithmetic,
    Bitwise,
    Comparison,
    Conditional,
    CompoundAssignment,
}

impl ArithmeticKind {
    const fn words(self) -> &'static str {
        match self {
            | Self::Arithmetic => "arithmetic between",
            | Self::Bitwise => "bitwise operation between",
            | Self::Comparison => "comparison of",
            | Self::Conditional => "conditional expression between",
            | Self::CompoundAssignment => "compound assignment of",
        }
    }

    const fn joiner(self) -> &'static str {
        match self {
            | Self::Comparison => "with",
            | Self::CompoundAssignment => "from",
            | _ => "and",
        }
    }
}

/// The kind of usual arithmetic conversions `operator` makes, if any.
const fn arithmetic_conversion_kind(operator: B) -> Option<ArithmeticKind> {
    match operator {
        | B::Multiplication | B::Division | B::Modulo | B::Addition | B::Subtraction =>
            Some(ArithmeticKind::Arithmetic),
        | B::BitwiseAnd | B::BitwiseXor | B::BitwiseOr => Some(ArithmeticKind::Bitwise),
        | B::LessThan
        | B::GreaterThan
        | B::LessThanOrEqual
        | B::GreaterThanOrEqual
        | B::Equal
        | B::NotEqual => Some(ArithmeticKind::Comparison),
        | B::MultiplicationAssignment
        | B::DivisionAssignment
        | B::ModuloAssignment
        | B::AdditionAssignment
        | B::SubtractionAssignment
        | B::BitwiseAndAssignment
        | B::BitwiseXorAssignment
        | B::BitwiseOrAssignment => Some(ArithmeticKind::CompoundAssignment),
        | _ => None,
    }
}

const fn is_comparison(operator: B) -> bool {
    matches!(
        operator,
        B::LessThan
            | B::GreaterThan
            | B::LessThanOrEqual
            | B::GreaterThanOrEqual
            | B::Equal
            | B::NotEqual
    )
}

pub(super) const fn is_compound_assignment(operator: B) -> bool {
    matches!(
        operator,
        B::MultiplicationAssignment
            | B::DivisionAssignment
            | B::ModuloAssignment
            | B::AdditionAssignment
            | B::SubtractionAssignment
            | B::LeftShiftAssignment
            | B::RightShiftAssignment
            | B::BitwiseAndAssignment
            | B::BitwiseXorAssignment
            | B::BitwiseOrAssignment
    )
}

/// `value`'s low `bits` bits read as an unsigned number: every bit at 128
/// or more. Each width is checked, so no width overflows a shift.
pub(super) fn low_bits(value: i128, bits: u32) -> i128 {
    if bits >= 128 {
        return value;
    }
    let mask = 1_u128
        .checked_shl(bits)
        .map_or(u128::MAX, |bound| bound.wrapping_sub(1));
    (value.cast_unsigned() & mask).cast_signed()
}

/// `value`'s low `bits` bits read as a signed number.
pub(super) fn sign_extended(value: i128, bits: u32) -> i128 {
    if bits == 0 || bits >= 128 {
        return value;
    }
    let shift = 128 - bits;
    (value << shift) >> shift
}

/// The largest and smallest normal binary exponents of the floating format
/// with `precision` significand bits, or `None` for one as wide as bcc's
/// `long double` value or wider.
const fn exponent_range(precision: u32) -> Option<(i32, i32)> {
    match precision {
        | 8 | 24 => Some((127, -126)),
        | 11 => Some((15, -14)),
        | 53 => Some((1023, -1022)),
        | _ => None,
    }
}

/// Whether `operator` stores to its left operand.
const fn is_assignment_operator(operator: B) -> bool {
    matches!(operator, B::Assignment) || is_compound_assignment(operator)
}
