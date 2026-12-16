//! Where the floating environment is accessible, and what that does to
//! folding. `#pragma STDC FENV_ACCESS ON` (placed by the parser,
//! `pragma_fenv.rs`) or `-frounding-math` lets the program change the
//! rounding mode and test the exception flags. There a floating constant
//! expression in a function body is evaluated at execution time, in the
//! current rounding mode and raising its exceptions then: bcc gives such an
//! expression no folded value when an operation in it is inexact or raises
//! any exception, so lowering emits the operation, as Clang's evaluator
//! fails such an operation under dynamic rounding or strict exceptions and
//! GCC's folder keeps an inexact one under `-frounding-math`. An exact
//! operation that raises nothing still folds, since its value and flags
//! are the same in every mode. A floating constant itself (`0.1`) is
//! converted during translation, to nearest, as both compilers do; the
//! initializer of an object with static or thread storage duration and an
//! expression a context requires to be constant are evaluated during
//! translation in the default modes, raising nothing.
//!
//!
//! `#pragma STDC FENV_ROUND` names a constant rounding mode for the
//! operations, conversions and floating constants in its scope (C23
//! §7.6.2). Where it names one other than to nearest, an operation
//! evaluated at execution time is treated as under `FENV_ACCESS`: an
//! inexact one keeps no folded value, and lowering brackets it so that it
//! runs in the constant mode (`lowering/static_rounding.rs`). What is
//! evaluated during translation (a floating constant, a static initializer,
//! an expression a context requires to be constant) is evaluated in that
//! mode by the software floating library
//! ([`crate::float_parsing::RoundingScope`]), and so is a static initializer's
//! conversion to its object's format
//! (`SemanticTranslationUnit::stored_float_bits`); one that rounds a value
//! the library does not compute (`__float128`, `_Float16`, `__bf16`, an
//! integer wider than 64 bits) is refused by name.
//!
//! C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §F.7.2 paragraph 1,
//! p. 448; PDF p. 460; §F.7.3 paragraph 1, p. 449; PDF p. 461; §F.7.4
//! paragraphs 1-3, p. 449; PDF p. 461; §F.7.5 paragraph 1, p. 450; PDF
//! p. 462; §6.6 paragraph 4 footnote 98, p. 95; PDF p. 107. C23 (N3220):
//! §7.6.2 paragraphs 2-4, pp. 213-214; PDF pp. 226-227; §6.4.4.3
//! paragraph 8, p. 62; PDF p. 75.

use super::{
    Analyzer,
    ExpressionInfo,
    Work,
    errors::SemanticErrorKind,
};
use crate::{
    configuration::RuleSet,
    float_parsing::{
        ExceptionWatch,
        RoundingScope,
        SoftRounding,
    },
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
            Statement,
        },
        pragma_fenv::{
            FenvPlacement,
            FenvPragmaKind,
            RoundingDirection,
        },
        preprocessing::FloatTokenType,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Whether a floating operation analyzed now runs in the program's
    /// floating environment, so that one that is inexact or raises an
    /// exception keeps no folded value ([`Self::drop_dynamic_value`]): the
    /// environment is accessible here and the operation is evaluated at
    /// execution time ([`Self::translation_time`]).
    /// C99: §F.7.4 paragraph 2, p. 449; PDF p. 461.
    ///
    /// A `constexpr` object's initializer is a constant expression the
    /// translation evaluates (C23 §6.7.2p5-6), in a constant rounding mode
    /// if one is named, as Clang 23 evaluates it, and in the default mode
    /// under `FENV_ACCESS`, as every required constant.
    pub(super) fn dynamic_floating(&self) -> bool {
        (self.fenv_access || self.directed_rounding().is_some())
            && self.underspecified == 0
            && (!self.translation_time() || self.runtime_array_bound())
    }

    /// A watch of the floating exceptions the expression analyzed next
    /// raises while it folds, if the floating environment can matter
    /// anywhere in the unit: under `-frounding-math`, or where a `#pragma
    /// STDC FENV_ACCESS` or `FENV_ROUND` was read. Without either no place
    /// is dynamic and no constant rounding mode is installed, so
    /// [`Self::drop_dynamic_value`] has nothing to do.
    /// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199.
    pub(super) fn watch_floating_exceptions(&self) -> Option<ExceptionWatch> {
        (self.context.configuration.rounding_math() || !self.context.fenv_pragmas.is_empty())
            .then(ExceptionWatch::start)
    }

    /// The constant rounding mode `#pragma STDC FENV_ROUND` sets where
    /// analysis stands, unless it is to nearest or `FE_DYNAMIC`.
    /// C23 (N3220): §7.6.2 paragraph 3, p. 213; PDF p. 226.
    pub(super) fn directed_rounding(&self) -> Option<RoundingDirection> {
        self.static_rounding.and_then(RoundingDirection::directed)
    }

    /// Sets the direction `#pragma STDC FENV_ROUND` names from here on,
    /// and the software library's with it.
    pub(super) fn set_static_rounding(&mut self, direction: Option<RoundingDirection>) {
        self.static_rounding = direction;
        // The previous scope gives its direction back before the next
        // one is installed.
        self.soft_rounding = None;
        self.soft_rounding = self.directed_rounding().map(|direction| {
            RoundingScope::install(match direction {
                | RoundingDirection::Downward => SoftRounding::Downward,
                | RoundingDirection::Upward => SoftRounding::Upward,
                | RoundingDirection::TowardZero => SoftRounding::TowardZero,
                | RoundingDirection::Dynamic | RoundingDirection::ToNearest =>
                    SoftRounding::ToNearest,
            })
        });
    }

    /// Whether the expression analyzed now is an array bound in a function
    /// or in a parameter list (a definition evaluates its parameters'
    /// bounds on entry, and a prototype's bound is no constant either way)
    /// that is not the initializer of a static object: such a bound is a
    /// context [`Self::translation_time`] counts as constant, but where the
    /// environment is accessible an operation in it that is inexact or
    /// raises an exception keeps no value, so the bound is not an integer
    /// constant expression and the array has variable length, its bound
    /// evaluated at execution time, as GCC under `-frounding-math` and
    /// Clang under strict floating point make it (an object with static
    /// storage duration then may not have that type).
    /// C99: §6.7.5.2 paragraphs 2 and 4, p. 116; PDF p. 128; §F.7.4
    /// paragraph 2, p. 449; PDF p. 461.
    fn runtime_array_bound(&self) -> bool {
        self.array_bound_typing
            && !self.initializing_static()
            && (self.functions.current.is_some()
                || self.scopes[self.scope].kind == super::ScopeKind::Prototype)
    }

    /// Drops the value `info` folded for `e` when the operation `e` performs
    /// in a [`Self::dynamic_floating`] place raised an exception (as
    /// `watch` saw from the software floating library and the conversions
    /// that note one; no watch, where nothing can be dynamic): inexact,
    /// overflow, underflow, invalid or division by zero. A floating constant, a
    /// name and the expressions that only pass an operand's value on keep
    /// theirs; they compute nothing.
    pub(super) fn drop_dynamic_value(
        &mut self,
        e: &'tu Expression<'tu>,
        info: &mut ExpressionInfo<'tu>,
        watch: Option<ExceptionWatch>,
    ) {
        use ExpressionType as E;
        let Some(watch) = watch else {
            return;
        };
        let raised = watch.finish();
        if let Some(direction) = self.directed_rounding()
            && self.initializing_static()
        {
            _ = self
                .context
                .fenv_initializers
                .insert(std::ptr::from_ref(e).addr(), direction);
        }
        if crate::float_parsing::take_rounded_to_nearest() && !self.dynamic_floating() {
            self.refuse_nearest_only_fold(e);
            return;
        }
        if !raised
            || !self.dynamic_floating()
            || matches!(
                e.kind,
                E::Constant(_)
                    | E::Identifier(_)
                    | E::Parenthesized { .. }
                    | E::Generic(_)
                    | E::StringLiteral(_)
            )
        {
            return;
        }
        info.integer = None;
        info.set_floating(None);
        info.set_binary128(None);
        info.ice = false;
    }

    /// The value of the floating constant `e`, of a standard floating type
    /// and spelled `value` was converted to nearest from, converted again
    /// in the constant rounding mode in effect, as C23 requires and Clang
    /// does (`0.1` downward is `0x1.9999999999999p-4`). Other constants,
    /// and every constant outside such a mode, keep `value`. A spelling
    /// bcc cannot read back (one that `##` formed) or a `long double` of a
    /// target whose `long double` is binary128 is refused by name.
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226; §6.4.4.3
    /// paragraph 8, p. 62; PDF p. 75.
    pub(super) fn directed_constant(
        &mut self,
        e: &'tu Expression<'tu>,
        value: FloatTokenType,
    ) -> FloatTokenType {
        let value = self.convert_directed_constant(e, value);
        self.report_deferred_range(e, value);
        value
    }

    /// [`Self::directed_constant`]'s conversion.
    fn convert_directed_constant(
        &mut self,
        e: &'tu Expression<'tu>,
        value: FloatTokenType,
    ) -> FloatTokenType {
        use FloatTokenType as F;
        if self.directed_rounding().is_none()
            || !matches!(
                value,
                F::Float(_)
                    | F::Double(_)
                    | F::LongDouble(_)
                    | F::ImaginaryFloat(_)
                    | F::ImaginaryDouble(_)
                    | F::ImaginaryLongDouble(_)
            )
        {
            return value;
        }
        self.reconvert_constant(e, value).unwrap_or_else(|| {
            self.refuse_nearest_only_fold(e);
            value
        })
    }

    /// Reports the standard floating constant `e`, whose value is `value`,
    /// out of its type's range, where the preprocessor left that to
    /// semantic analysis after a constant rounding mode other than to
    /// nearest (`Context::deferred_float_ranges`): a nonzero constant that
    /// became zero, or one that became infinity, in the mode it was
    /// converted in (upward, `1e-500` is the least subnormal, as Clang 23
    /// reads it without a warning).
    /// C99: §6.4.4 paragraph 2, p. 54; PDF p. 66.
    #[inline(never)]
    fn report_deferred_range(&mut self, e: &'tu Expression<'tu>, value: FloatTokenType) {
        use FloatTokenType as F;
        if !self.context.fenv_round_directed {
            return;
        }
        let Some(vector) = self.context.get_source_vectors(e.source_vectors).first() else {
            return;
        };
        if !self
            .context
            .deferred_float_ranges
            .contains(&(vector.source_file_index, vector.range().start))
        {
            return;
        }
        let (zero, infinite) = match value {
            | F::Float(v) | F::ImaginaryFloat(v) => (v == 0.0, v.is_infinite()),
            | F::Double(v) | F::ImaginaryDouble(v) => (v.get() == 0.0, v.get().is_infinite()),
            | F::LongDouble(v) | F::ImaginaryLongDouble(v) => (v.is_zero(), v.is_infinite()),
            | _ => return,
        };
        let error = if infinite {
            crate::float_parsing::FloatRangeError::Overflow
        } else if zero {
            crate::float_parsing::FloatRangeError::Underflow
        } else {
            return;
        };
        self.context.preprocessor_error(
            crate::translation_phases::preprocessing::PreprocessorError {
                error_type:     crate::translation_phases::preprocessing::PreprocessorErrorType::FloatConstantOutOfRange {
                    type_name: value.type_name(),
                    error,
                },
                source_vectors: e.source_vectors,
            },
        );
    }

    /// [`Self::directed_constant`]'s conversion, in the installed mode;
    /// `None` where bcc cannot convert the spelling.
    #[inline(never)]
    fn reconvert_constant(
        &self,
        e: &'tu Expression<'tu>,
        value: FloatTokenType,
    ) -> Option<FloatTokenType> {
        // The spelling without digit separators or an imaginary suffix,
        // ending in its type suffix and a NUL: a token `##` formed is the
        // text of the tokens pasted, in order.
        let mut text = crate::util::bump::ArenaString::new_in(self.scratch);
        for vector in self.context.get_source_vectors(e.source_vectors) {
            let spelling = self
                .context
                .source_text(vector.source_file_index)?
                .get(vector.range())?;
            for c in spelling
                .chars()
                .filter(|&c| !matches!(c, '\'' | 'i' | 'I' | 'j' | 'J'))
            {
                text.push(c);
            }
        }
        text.push('\0');
        // The spelling read to nearest must give the constant's own value,
        // or it is not the constant's.
        let nearest = {
            let _nearest = RoundingScope::install(SoftRounding::ToNearest);
            Self::convert_spelling(&text, value, &self.types.target)
        };
        if nearest != Some(value) {
            return None;
        }
        Self::convert_spelling(&text, value, &self.types.target)
    }

    /// The constant `value` is converted from `text` in the installed
    /// direction; `None` where bcc cannot read it.
    fn convert_spelling(
        text: &str,
        value: FloatTokenType,
        layout: &crate::target::TargetLayout,
    ) -> Option<FloatTokenType> {
        use FloatTokenType as F;
        let parsed =
            |result: Result<FloatTokenType, crate::float_parsing::ParseFloatError>| match result {
                | Ok(token) | Err(crate::float_parsing::ParseFloatError::OutOfRange(token, _)) =>
                    Some(token),
                | Err(crate::float_parsing::ParseFloatError::Invalid(_)) => None,
            };
        let long_double = || {
            if layout.long_double_is_binary128() {
                None
            } else if layout.long_double_is_double() {
                parsed(
                    crate::float_parsing::string_to_binary64_long_double(text).map(F::LongDouble),
                )
            } else {
                parsed(crate::float_parsing::string_to_long_double(text).map(F::LongDouble))
            }
        };
        let double = || {
            parsed(
                crate::float_parsing::string_to_double(text)
                    .map(|value| F::Double(crate::util::packed::Packed::new(value))),
            )
        };
        let float = || parsed(crate::float_parsing::string_to_float(text).map(F::Float));
        Some(match (value, long_double, double, float) {
            | (F::Float(_), _, _, float) => float()?,
            | (F::ImaginaryFloat(_), _, _, float) => match float()? {
                | F::Float(v) => F::ImaginaryFloat(v),
                | _ => return None,
            },
            | (F::Double(_), _, double, _) => double()?,
            | (F::ImaginaryDouble(_), _, double, _) => match double()? {
                | F::Double(v) => F::ImaginaryDouble(v),
                | _ => return None,
            },
            | (F::LongDouble(_), long_double, _, _) => long_double()?,
            | (F::ImaginaryLongDouble(_), long_double, _, _) => match long_double()? {
                | F::LongDouble(v) => F::ImaginaryLongDouble(v),
                | _ => return None,
            },
            | _ => return None,
        })
    }

    /// Refuses the constant `e` evaluates during translation in a constant
    /// rounding mode other than to nearest, where an operation in it rounded
    /// a value the software library does not compute in that mode.
    #[inline(never)]
    fn refuse_nearest_only_fold(&mut self, e: &'tu Expression<'tu>) {
        self.error(
            SemanticErrorKind::FenvRoundUnmodelled,
            e.source_vectors,
            None,
            None,
        );
    }

    /// Enters the compound statement `s`, which sets the access and the
    /// rounding direction its pragmas ask for until it ends.
    pub(super) fn enter_fenv_block(&mut self, s: &'tu Statement<'tu>) {
        if let Some(&block) = self.context.fenv_blocks.get(&std::ptr::from_ref(s).addr()) {
            if let Some(on) = block.access {
                self.work.push(Work::RestoreFenvAccess(self.fenv_access));
                self.fenv_access = on || self.context.configuration.rounding_math();
            }
            if let Some(direction) = block.round {
                self.work.push(Work::RestoreFenvRound(self.static_rounding));
                self.set_static_rounding(Some(direction));
            }
        }
    }

    /// The direction `#pragma STDC FENV_ROUND` sets at file scope for the
    /// external declaration that ends before output token `end`: the last
    /// file-scope pragma before that end, if any.
    pub(super) fn file_fenv_round(&self, end: usize) -> Option<RoundingDirection> {
        let pragmas = &self.context.fenv_pragmas;
        pragmas[..pragmas.partition_point(|pragma| pragma.position < end)]
            .iter()
            .rev()
            .filter(|pragma| pragma.placement == FenvPlacement::FileScope)
            .find_map(|pragma| match pragma.kind {
                | FenvPragmaKind::Round(direction) => Some(direction),
                | FenvPragmaKind::Access(_) => None,
            })
    }

    /// The access in effect at file scope for the external declaration that
    /// ends before output token `end`: `-frounding-math`, or else the last
    /// file-scope pragma before that end. A pragma misplaced inside the
    /// declaration counts from the declaration's start.
    pub(super) fn file_fenv_access(&self, end: usize) -> bool {
        if self.context.configuration.rounding_math() {
            return true;
        }
        let pragmas = &self.context.fenv_pragmas;
        pragmas[..pragmas.partition_point(|pragma| pragma.position < end)]
            .iter()
            .rev()
            .filter(|pragma| pragma.placement == FenvPlacement::FileScope)
            .find_map(|pragma| match pragma.kind {
                | FenvPragmaKind::Access(on) => Some(on),
                | FenvPragmaKind::Round(_) => None,
            })
            .unwrap_or(false)
    }

    /// Refuses each `#pragma STDC FENV_ACCESS` or `FENV_ROUND` that stands
    /// neither between external declarations (an output-token ordinal in
    /// `root_ends`, or 0) nor before the first item of a compound
    /// statement, as Clang does. GCC ignores the pragmas wherever they
    /// stand.
    pub(super) fn check_fenv_placement(&mut self, root_ends: &[usize]) {
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang {
            return;
        }
        for index in 0..self.context.fenv_pragmas.len() {
            let pragma = self.context.fenv_pragmas[index];
            let misplaced = match pragma.placement {
                | FenvPlacement::BlockStart => false,
                | FenvPlacement::BlockMisplaced => true,
                | FenvPlacement::FileScope =>
                    pragma.position != 0 && root_ends.binary_search(&pragma.position).is_err(),
            };
            if misplaced {
                self.error(
                    match pragma.kind {
                        | FenvPragmaKind::Access(_) => SemanticErrorKind::MisplacedFenvAccess,
                        | FenvPragmaKind::Round(_) => SemanticErrorKind::MisplacedFenvRound,
                    },
                    pragma.source,
                    None,
                    None,
                );
            }
        }
    }
}
