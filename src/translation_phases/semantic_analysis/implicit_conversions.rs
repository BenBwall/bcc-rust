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
            declaration_syntax::InitializerType,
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
    float_text::append_text(out, value, precision, scratch);
}

impl Analyzer<'_, '_, '_> {
    /// The decimal digits Clang prints a constant of the floating type `ty`
    /// with: its significand bits × 59 / 196, rounded up.
    pub(super) fn clang_float_digits(&self, ty: TypeId) -> u32 {
        let bits = self.float_semantics(ty).map_or(64, |(bits, _)| bits);
        (bits * 59).div_ceil(196)
    }
}

/// What the walk keeps between the full expressions it checks.
pub(super) struct ConversionState<'tu, 's> {
    /// A group this walk reports may be on, under Clang's rules.
    pub(super) on:       bool,
    /// The finished full expressions not walked yet, with the function
    /// they belong to, if any, and how they are finished.
    roots:               ArenaVec<'s, (Option<usize>, &'tu Expression<'tu>, Finished)>,
    /// The value of the `return` statement being analyzed, by address, and
    /// the statement's place: Clang's context location for it.
    pub(super) returned: Option<(usize, SourceVectors)>,
    /// The walk's work list, kept for the next full expression: the
    /// scratch arena keeps every block it hands out until the analysis
    /// ends.
    work:                ArenaVec<'s, Item<'tu>>,
    /// The roots of the function being walked, kept likewise.
    walked:              ArenaVec<'s, (&'tu Expression<'tu>, Finished)>,
}

/// How a full expression the walk checks is finished.
#[derive(Clone, Copy)]
enum Finished {
    /// As it is, in the type its own conversions leave it, in the context
    /// that starts at the place given (`ActOnFinishFullExpr`'s `CC`).
    Plain(SourceVectors),
    /// As a statement's condition, also taken as a truth value at the
    /// statement's keyword (`Sema::CheckBooleanCondition`).
    Condition(SourceVectors),
    /// As a `case` value converted to the switch's promoted type
    /// (`Sema::ActOnCaseExpr`).
    Case(TypeId),
}

impl<'s> ConversionState<'_, 's> {
    pub(super) fn new(scratch: &'s crate::util::bump::Bump, on: bool) -> Self {
        Self {
            on,
            roots: ArenaVec::new_in(scratch),
            returned: None,
            work: ArenaVec::new_in(scratch),
            walked: ArenaVec::new_in(scratch),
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
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Keeps the full expression `e`, just finished, for the walk: one
    /// evaluated, outside a constant expression, under Clang's rules.
    pub(super) fn note_finished_full_expression(&mut self, e: &'tu Expression<'tu>) {
        if self.implicit_conversions.on
            && self.constant_contexts == 0
            && !self.in_unevaluated_operand()
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            let function = self.functions.current.map(|function| function.id);
            // Clang's context is a returned value's `return`, an
            // initializer's declarator name, or else the expression's own
            // place.
            let address = std::ptr::from_ref(e).addr();
            let cc = match self.implicit_conversions.returned {
                | Some((value, keyword)) if value == address => keyword,
                | _ => match self.functions.initializer {
                    | Some(binding) => self.bindings[binding].name.source_vectors,
                    | None => Self::clang_location(e),
                },
            };
            self.implicit_conversions
                .roots
                .push((function, e, Finished::Plain(cc)));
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
        if self.implicit_conversions.on
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            let function = self.functions.current.map(|function| function.id);
            self.implicit_conversions
                .roots
                .push((function, e, Finished::Condition(keyword)));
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
            self.implicit_conversions
                .roots
                .push((function, e, Finished::Case(ty)));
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
        if self.implicit_conversions.roots.is_empty() {
            return;
        }
        let mut mine = std::mem::replace(
            &mut self.implicit_conversions.walked,
            ArenaVec::new_in(self.scratch),
        );
        mine.clear();
        self.implicit_conversions
            .roots
            .retain(|&(owner, e, finished)| {
                if owner == function {
                    mine.push((e, finished));
                    false
                } else {
                    true
                }
            });
        let bool_type = self.types.scalar(Scalar::Bool);
        self.with_report_order(ReportOrder::AtOwnPlace, |analyzer| {
            for &(e, finished) in &mine {
                match finished {
                    | Finished::Plain(cc) => {
                        let target = analyzer.converted_or_own(e);
                        analyzer.analyze_conversions(e, target, cc);
                    },
                    | Finished::Condition(keyword) => {
                        let operand = analyzer.stripped(e);
                        analyzer.check_bool_like(operand, bool_type, keyword);
                    },
                    | Finished::Case(ty) => {
                        let value = analyzer.stripped(e);
                        let cc = Self::clang_location(value);
                        if !Self::same_type(analyzer.expression_info(value).ty, ty) {
                            analyzer.check_conversion(value, ty, cc, None, true);
                        }
                        let own = analyzer.expression_info(value).ty;
                        analyzer.analyze_conversions(value, own, cc);
                    },
                }
            }
        });
        self.implicit_conversions.walked = mine;
    }

    /// The type `e`'s implicit conversions leave it, or its own.
    fn converted_or_own(&self, e: &'tu Expression<'tu>) -> TypeId {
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
        work.push(Item { e, target, cc });
        while let Some(item) = work.pop() {
            self.analyze_conversion_step(item, &mut work);
        }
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
        }: Item<'tu>,
        work: &mut ArenaVec<'_, Item<'tu>>,
    ) {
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
            });
            let right = self.stripped(right_expression);
            let right_type = self.expression_info(right).ty;
            work.push(Item {
                e:      right,
                target: right_type,
                cc:     operator,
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
        let mut push = |analyzer: &mut Self, child: &'tu Expression<'tu>| {
            // `assert(0 && "message")` leaves its string alone.
            if logical_and && matches!(analyzer.stripped(child).kind, E::StringLiteral(_)) {
                return;
            }
            work.push(Item {
                e: child,
                target: analyzer.converted_or_own(child),
                cc,
            });
        };
        match e.kind {
            | E::Binary {
                left_expression,
                right_expression,
                ..
            } => {
                push(self, left_expression);
                push(self, right_expression);
            },
            | E::Unary {
                operand_expression, ..
            } => push(self, operand_expression),
            | E::DirectMember {
                base_expression, ..
            }
            | E::IndirectMember {
                base_expression, ..
            } => push(self, base_expression),
            | E::Call {
                function_expression,
                arguments,
            } => {
                push(self, function_expression);
                for &argument in arguments {
                    push(self, argument);
                }
            },
            | E::CompoundLiteral { initializer, .. } => {
                let mut pending = ArenaVec::new_in(self.scratch);
                pending.push(initializer);
                while let Some(initializer) = pending.pop() {
                    match initializer.kind {
                        | InitializerType::AssignmentExpression(value) => push(self, value),
                        | InitializerType::InitializerList(list) =>
                            for element in list.elements {
                                pending.push(element.initializer);
                            },
                    }
                }
            },
            | E::Builtin(builtin) =>
                for operand in builtin.operands {
                    if let SyntaxOperand::Expression(operand) = *operand {
                        push(self, operand);
                    }
                },
            | _ => {},
        }
        // The operands of `&&`, `||` and `!` convert to a truth value
        // (`CheckBoolLikeConversion`).
        let bool_type = self.types.scalar(Scalar::Bool);
        match e.kind {
            | E::Binary {
                operator: operator @ (B::LogicalAnd | B::LogicalOr),
                left_expression,
                right_expression,
            } => {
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
        self.analyze_conversions(
            c.condition_expression,
            self.converted_or_own(c.condition_expression),
            question,
        );
        // Clang takes the condition as a truth value as it builds the
        // conditional (`ActOnConditionalOp`).
        let bool_type = self.types.scalar(Scalar::Bool);
        let condition = self.stripped(c.condition_expression);
        self.check_bool_like(condition, bool_type, question);
        let then = if matches!(e.kind, E::OmittedConditional(_)) {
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
        for operand in [then, c.else_expression] {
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
        if left_info.ice && right_info.ice {
            both(self, work);
            return;
        }
        if left_info.ice != right_info.ice {
            let E::Binary { operator, .. } = e.kind else {
                return;
            };
            let (constant, other) = if left_info.ice {
                (left_info, right_info)
            } else {
                (right_info, left_info)
            };
            if self.clang_tautology(operator, constant, left_info.ice, other, bits) {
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
        });
        if let Some(width) = self.expression_info(left).bit_field
            && self.check_bit_field_store(self.expression_info(left).ty, width, right, operator)
        {
            let right = self.stripped(right);
            work.push(Item {
                e:      right,
                target: self.expression_info(right).ty,
                cc:     operator,
            });
            return;
        }
        work.push(Item {
            e:      right,
            target: self.converted_or_own(right),
            cc:     operator,
        });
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
        });
        work.push(Item {
            e:      right,
            target: self.converted_or_own(right),
            cc:     operator,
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
            let site = Self::clang_location(self.stripped(right));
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
                analyzer.type_spelling(ty, false)
            },
            | None => analyzer.type_spelling(ty, false),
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
            self.type_spelling(from, false),
            self.type_spelling(to, false),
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
                    if let Some(Value::Floating(value)) = self.evaluate_value(e, 0)
                        && self.same_after_round(value.real, target_part)
                    {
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
                // A constant is checked as a constant
                // (`-Wimplicit-const-int-float-conversion`).
                if range.width > precision
                    && !self.expression_info(e).ice
                    && let (Some(from), Some(to)) = (
                        self.type_spelling(source, false),
                        self.type_spelling(target, false),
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
        let target_range_signed = target_signed;
        if range.width > target_bits {
            // A constant is reported as a constant conversion, where the
            // code runs; an assignment's own check reports one to a type it
            // models ([`Self::owns_constant`]).
            if let Some(Value::Integer(value)) = self.evaluate_ignoring_side_effects(e) {
                if (owned_constants || self.owns_constant(target))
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
                    self.type_spelling(source, false),
                    self.type_spelling(target, false),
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
                    self.type_spelling(source, false),
                    self.type_spelling(target, false),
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
            if (owned_constants || self.owns_constant(target))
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
                self.type_spelling(from_type, false),
                self.type_spelling(target, false),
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
        let from = self.type_spelling(source, false)?;
        let to = self.type_spelling(target, false)?;
        let original = value.to_i128()?;
        // `PrettyPrintInRange`: the value's low bits in the target's range.
        let kept = if bits == 0 {
            0
        } else if bits >= 128 {
            original
        } else {
            let low = original & ((1_i128 << bits) - 1);
            if signed && low & (1_i128 << (bits - 1)) != 0 {
                low - (1_i128 << bits)
            } else {
                low
            }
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
        let character = matches!(
            self.types.nodes[target.unqualified().index],
            TypeKind::Scalar(Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar)
        );
        !(character
            && self
                .context
                .source_spelling(Context::first_token_vector(cc))
                .is_some_and(|text| text.starts_with('{')))
    }

    /// Whether `ty` is one of the standard integer types or `_Bool` (a
    /// Clang `BuiltinType`), not an enumeration or a bit-precise type.
    fn builtin_integer(&self, ty: TypeId) -> bool {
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
        let Some(Value::Floating(value)) = self.evaluate_ignoring_side_effects(e) else {
            self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
            return;
        };
        // A literal is reported where an assignment converts it
        // (`-Wliteral-conversion`).
        if literal {
            return;
        }
        let Some((bits, signed)) = self.integer_type(target) else {
            return;
        };
        let (outcome, integer) = float_text::to_integer(value.real, bits.min(128), signed);
        if outcome == float_text::Converted::Exact {
            self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
            return;
        }
        let (Some(from), Some(to)) = (
            self.type_spelling(source, false),
            self.type_spelling(target, false),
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
        float_text::append_text(&mut written, value.real, digits, self.scratch);
        let (group, words) = if integer == 0 {
            if value.real.is_zero() {
                self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
                return;
            }
            (G::FloatZeroConversion, "changes non-zero value from")
        } else {
            let extreme = if signed {
                integer == (1_i128 << (bits.min(128) - 1)).wrapping_sub(1)
                    || integer == (1_i128 << (bits.min(128) - 1)).wrapping_neg()
            } else {
                bits >= 128 && integer == -1 || bits < 128 && integer == (1_i128 << bits) - 1
            };
            if !extreme {
                self.conversion_warning(G::FloatConversion, site, source, target, float_integer);
                return;
            }
            (G::FloatOverflowConversion, "changes value from")
        };
        let kept = if is_bool {
            if value.real.is_zero() {
                "false"
            } else {
                "true"
            }
        } else {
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
        if self.is_bool_type(ty) {
            return false;
        }
        let original = self.stripped(value);
        let Some(Value::Integer(constant)) = self.evaluate_ignoring_side_effects(original) else {
            return false;
        };
        let Some(number) = constant.to_i128() else {
            return false;
        };
        let negative = constant.signed && number < 0;
        let mut original_width = constant.bits;
        if (!constant.signed || negative)
            && matches!(
                original.kind,
                E::Unary {
                    operator: U::Minus | U::BitwiseNot,
                    ..
                }
            )
        {
            original_width = if negative {
                129 - number.leading_ones()
            } else {
                129 - number.leading_zeros()
            };
        }
        if original_width <= width {
            return false;
        }
        let signed_field = self.integer_type(ty).is_some_and(|(_, signed)| signed);
        // The value the bit-field keeps, extended back.
        let mask = if width >= 128 {
            -1_i128
        } else {
            (1_i128 << width) - 1
        };
        let mut kept = number & mask;
        if signed_field && width < 128 && kept & (1_i128 << (width - 1)) != 0 {
            kept -= 1_i128 << width;
        }
        // `APSInt::isSameValue` compares as the original's sign says.
        let original_value = if constant.signed {
            number
        } else if constant.bits < 128 {
            number & ((1_i128 << constant.bits) - 1)
        } else {
            number
        };
        let kept_compared = if constant.signed || signed_field {
            kept
        } else {
            kept & if original_width >= 128 {
                -1
            } else {
                (1_i128 << original_width) - 1
            }
        };
        if original_value == kept_compared {
            return false;
        }
        let Some(from) = self.type_spelling(self.expression_info(original).ty, false) else {
            return false;
        };
        let one_bit = width == 1 && number == 1;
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

    fn is_bool_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[ty.unqualified().index],
            TypeKind::Scalar(Scalar::Bool)
        )
    }

    /// The part type of a complex floating type.
    fn complex_part(&mut self, ty: TypeId) -> Option<TypeId> {
        let part = match self.types.nodes[ty.unqualified().index] {
            | TypeKind::Scalar(Scalar::ComplexFloat) => Scalar::Float,
            | TypeKind::Scalar(Scalar::ComplexDouble) => Scalar::Double,
            | TypeKind::Scalar(Scalar::ComplexLongDouble) => Scalar::LongDouble,
            | TypeKind::Scalar(Scalar::ComplexFloat16) => Scalar::Float16,
            | TypeKind::Scalar(Scalar::ComplexFloat128) => Scalar::Float128,
            | _ => return None,
        };
        Some(self.types.scalar(part))
    }

    /// A real floating type's significand bits and its rank among the
    /// floating types (`getFloatingTypeSemanticOrder`).
    fn float_semantics(&self, ty: TypeId) -> Option<(u32, u32)> {
        match self.types.nodes[ty.unqualified().index] {
            | TypeKind::Scalar(Scalar::BFloat16) => Some((8, 0)),
            | TypeKind::Scalar(Scalar::Float16 | Scalar::Fp16) => Some((11, 1)),
            | TypeKind::Scalar(Scalar::Float) => Some((24, 2)),
            | TypeKind::Scalar(Scalar::Double) => Some((53, 3)),
            | TypeKind::Scalar(Scalar::LongDouble) => Some((64, 4)),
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
        let (maximum, minimum) = match precision {
            | 8 | 24 => (127, -126),
            | 11 => (15, -14),
            | 53 => (1023, -1022),
            | _ => return true,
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

const fn is_compound_assignment(operator: B) -> bool {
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
