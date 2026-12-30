//! GCC's and Clang's `-Wsign-compare`: a comparison whose usual arithmetic
//! conversions turn a signed operand into an unsigned type, unless that
//! operand cannot be negative. It is a warning C99 §5.1.1.3p1 permits about
//! conversions §6.3.1.8p1 defines. The compilers decide that differently, so
//! each has its own reading: GCC asks whether the folded tree is nonnegative
//! ([`Analyzer::cannot_be_negative`]), and Clang computes a value range
//! ([`Analyzer::clang_range`]). Neither looks at an operand that is not
//! evaluated. GCC words the same conversion in a conditional expression's
//! operand.
//! C99: §6.5.8p3, p. 86; PDF p. 98; §6.5.9p4, p. 87; PDF p. 99;
//! §6.5.15p5, p. 90; PDF p. 102.

use super::{
    Analyzer,
    ExpressionInfo,
    Integer,
    SemanticErrorKind,
    clang_constants::ClangConstant,
    types::{
        Scalar,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticFormat,
        DiagnosticGroup,
    },
    diagnostics::format_in,
    translation_phases::parsing::syntax::{
        BinaryOperator as B,
        ConditionalExpression,
        Expression,
        ExpressionType as E,
        UnaryOperator as U,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Checks the binary expression `e`, if `-Wsign-compare` is on and it
    /// compares.
    /// C99: §6.5.8p3, p. 86; PDF p. 98; §6.5.9p4, p. 87; PDF p. 99.
    pub(super) fn check_compared_signs(
        &mut self,
        e: &'tu Expression<'tu>,
        operator: B,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
    ) {
        self.check_type_limits(e, operator, left, right);
        if self.unused.sign_compare
            && matches!(
                operator,
                B::LessThan
                    | B::LessThanOrEqual
                    | B::GreaterThan
                    | B::GreaterThanOrEqual
                    | B::Equal
                    | B::NotEqual
            )
            // Clang's warning is about what runs, which its graph finds in
            // the association a `_Generic` selects.
            && !if self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang
            {
                self.selected_evaluation_inhibited()
            } else {
                self.evaluation_inhibited()
            }
        {
            self.check_sign_compare(
                e,
                operator,
                self.expression_info(left),
                self.expression_info(right),
            );
        }
    }

    /// Checks the comparison `e` of `left` and `right`.
    /// C99: §6.3.1.8p1, pp. 44-45; PDF pp. 56-57.
    fn check_sign_compare(
        &mut self,
        e: &'tu Expression<'tu>,
        operator: B,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
    ) {
        if self.unused.cl {
            self.check_sign_compare_as_cl(e, operator, left, right);
            return;
        }
        let Some(left_signed) = self.converts_sign(left, right) else {
            return;
        };
        let (signed, unsigned) = if left_signed {
            (left, right)
        } else {
            (right, left)
        };
        let compared = self.promoted(unsigned);
        let Some((bits, _)) = self.integer_type(compared) else {
            return;
        };
        let comparison = Comparison {
            operator,
            left,
            right,
            signed,
            unsigned,
            bits,
        };
        let quiet = if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            self.gcc_comparison_is_quiet(&comparison)
        } else {
            self.clang_comparison_is_quiet(&comparison)
        };
        if quiet {
            return;
        }
        let Some(name) = self.sign_compare_wording(left.ty, right.ty) else {
            return;
        };
        let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            self.spelled_group_diagnostic(
                DiagnosticGroup::SignCompare,
                SemanticErrorKind::SignCompare,
                site,
                Some(name),
                site,
            );
        } else {
            // Clang's `DiagRuntimeBehavior`; it underlines both operands,
            // without their parentheses (`AnalyzeComparison` in
            // `SemaChecking.cpp` takes `IgnoreParenImpCasts` of each).
            let operands = [
                Self::without_parentheses(left.expression).source_vectors,
                Self::without_parentheses(right.expression).source_vectors,
            ];
            self.with_highlights(operands, |analyzer| {
                analyzer.warn_if_reachable(
                    e,
                    DiagnosticGroup::SignCompare,
                    SemanticErrorKind::SignCompare,
                    site,
                    Some(name),
                );
            });
        }
    }

    /// `cl`'s C4018 (a relational comparison, at level 3) and C4389 (an
    /// equality comparison, at level 4): the operands' promoted types are of
    /// one width and differ in sign, neither operand is a constant, whatever
    /// its value (`-1 < u` draws neither), and the signed one is no
    /// promoted `unsigned char` or `unsigned short`. `cl` keeps an unsigned
    /// bit-field unsigned where C promotes it to `int`, and warns about it
    /// where bcc does not. Microsoft Learn: "Compiler Warning (level 3)
    /// C4018", "Compiler Warning (level 4) C4389".
    /// C99: §6.3.1.8p1, pp. 44-45; PDF pp. 56-57.
    fn check_sign_compare_as_cl(
        &mut self,
        e: &'tu Expression<'tu>,
        operator: B,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
    ) {
        if left.ice || right.ice {
            return;
        }
        let (left_type, right_type) = (self.promoted(left), self.promoted(right));
        let (Some((left_bits, left_signed)), Some((right_bits, right_signed))) =
            (self.integer_type(left_type), self.integer_type(right_type))
        else {
            return;
        };
        if left_signed == right_signed || left_bits != right_bits {
            return;
        }
        let signed = if left_signed { left } else { right };
        if self.cl_narrow_unsigned(signed.expression) {
            return;
        }
        let (group, kind) = if matches!(operator, B::Equal | B::NotEqual) {
            (
                DiagnosticGroup::SignCompareEquality,
                SemanticErrorKind::SignCompareEquality,
            )
        } else {
            (DiagnosticGroup::SignCompare, SemanticErrorKind::SignCompare)
        };
        let text = format_in!(
            self.scratch,
            "'{}': signed/unsigned mismatch",
            super::always_nonnull::binary_spelling(operator)
        );
        let name = self.context.string_cache.intern(text);
        let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
        self.spelled_group_diagnostic(group, kind, site, Some(name), site);
    }

    /// Whether `e`, under its parentheses and casts, has an unsigned type
    /// narrower than `int` other than `_Bool`, whose promoted value `cl`
    /// knows is not negative (`uc < u` and `(int)uc < u` draw no C4018).
    fn cl_narrow_unsigned(&self, mut e: &'tu Expression<'tu>) -> bool {
        while let E::Parenthesized { expression: inner }
        | E::Cast {
            operand_expression: inner,
            ..
        } = e.kind
        {
            e = inner;
        }
        let ty = self
            .types
            .non_atomic(self.expression_info(e).ty)
            .unqualified();
        if matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Bool)) {
            return false;
        }
        let int = self
            .types
            .target
            .integer(Scalar::Int)
            .map_or(32, |(bits, _)| bits);
        self.integer_type(ty)
            .is_some_and(|(bits, signed)| !signed && bits < int)
    }

    /// GCC's `warn_for_sign_compare`, and `shorten_compare`, which settles a
    /// relational comparison of two constants or of an unsigned value with
    /// zero before it gets there.
    fn gcc_comparison_is_quiet(&self, comparison: &Comparison<'tu>) -> bool {
        let Comparison {
            operator,
            left,
            right,
            signed,
            unsigned,
            bits,
        } = *comparison;
        let equality = matches!(operator, B::Equal | B::NotEqual);
        if !equality && left.ice && right.ice {
            return true;
        }
        let zero =
            |info: ExpressionInfo<'tu>| info.ice && info.integer.is_some_and(Integer::is_zero);
        if matches!(operator, B::LessThan | B::GreaterThanOrEqual) && zero(right)
            || matches!(operator, B::GreaterThan | B::LessThanOrEqual) && zero(left)
        {
            return true;
        }
        if self.gcc_comparison_is_shortened(comparison) {
            return true;
        }
        if self.cannot_be_negative(signed.expression) {
            return true;
        }
        // An unsigned constant that fits the signed type compares equal or
        // not whichever way the conversion goes.
        equality
            && unsigned.ice
            && unsigned
                .integer
                .and_then(Integer::to_i128)
                .is_some_and(|value| value >= 0 && (bits >= 128 || value < 1i128 << (bits - 1)))
    }

    /// Whether `shorten_compare` settles a comparison of a constant with an
    /// operand widened from a narrower type: GCC reads the operand through
    /// its widening casts, and a value outside that type's range decides the
    /// result. For a signed operand it decides only an equality, and the
    /// constant counts as signed.
    fn gcc_comparison_is_shortened(&self, comparison: &Comparison<'tu>) -> bool {
        let Comparison {
            operator,
            left,
            right,
            bits,
            ..
        } = *comparison;
        let (constant, operand, operator) = match (left.ice, right.ice) {
            | (false, true) => (right, left, operator),
            | (true, false) => (
                left,
                right,
                match operator {
                    | B::LessThan => B::GreaterThan,
                    | B::GreaterThan => B::LessThan,
                    | B::LessThanOrEqual => B::GreaterThanOrEqual,
                    | B::GreaterThanOrEqual => B::LessThanOrEqual,
                    | other => other,
                },
            ),
            | _ => return false,
        };
        let Some(value) = constant.integer.and_then(Integer::to_i128) else {
            return false;
        };
        let Some((narrow, signed)) = self.narrowest_source(operand.expression) else {
            return false;
        };
        if narrow >= bits || bits > MAX_MODELED_BITS {
            return false;
        }
        let value = truncated(value, bits);
        let equality = matches!(operator, B::Equal | B::NotEqual);
        if signed {
            // Sign-extend from `bits`.
            let unused = 128 - bits;
            let value = (value << unused).cast_signed() >> unused;
            return equality && !(-(1 << (narrow - 1))..1 << (narrow - 1)).contains(&value);
        }
        let maximum = truncated(-1, narrow);
        match operator {
            | B::LessThan | B::GreaterThanOrEqual => value == 0 || value > maximum,
            | B::GreaterThan | B::LessThanOrEqual => value >= maximum,
            | _ => value > maximum,
        }
    }

    /// The bits and signedness of `e` through its widening casts.
    fn narrowest_source(&self, e: &'tu Expression<'tu>) -> Option<(u32, bool)> {
        let e = Self::without_parentheses(e);
        let found = self.integer_type(self.expression_info(e).ty)?;
        if let E::Cast {
            operand_expression, ..
        } = e.kind
            && let Some(source) = self.narrowest_source(operand_expression)
            && source.0 < found.0
        {
            return Some(source);
        }
        Some(found)
    }

    /// Clang's `AnalyzeComparison`, which ranges both operands and leaves
    /// alone a comparison whose result is a constant.
    fn clang_comparison_is_quiet(&mut self, comparison: &Comparison<'tu>) -> bool {
        let Comparison {
            operator,
            left,
            right,
            signed,
            unsigned,
            bits,
        } = *comparison;
        let (left_ice, right_ice) = (self.clang_ice_operand(left), self.clang_ice_operand(right));
        if left_ice && right_ice {
            return true;
        }
        // The signed operand's range starts from its value, which Clang's
        // evaluator finds ignoring side effects (a comma's left operand):
        // bcc's folded value, else its evaluation. Clang suppresses the
        // warning only once it has proved the operand non-negative, so a
        // value bcc cannot establish (an undefined operation, as
        // `__builtin_abs(INT_MIN)`) proves nothing and the ranges below
        // decide, as Clang's do when its evaluation fails.
        // A `__builtin_constant_p` answer bcc folds is no value to Clang's
        // evaluator here.
        let value = self.known_value(signed);
        if value.is_some_and(|value| value >= 0) {
            return true;
        }
        if left_ice != right_ice
            && self.clang_tautology(
                operator,
                if left_ice { left } else { right },
                left_ice,
                if left_ice { right } else { left },
                bits,
            )
        {
            return true;
        }
        // An `_Atomic` signed type does not have signed integer
        // representation, so there is nothing for Clang to convert.
        if matches!(self.types.nodes[signed.ty.index], TypeKind::Atomic(_))
            || self.clang_range(signed.expression, u32::MAX).non_negative
        {
            return true;
        }
        // A narrow unsigned value cannot collide with a converted negative
        // one.
        matches!(operator, B::Equal | B::NotEqual)
            && self.clang_range(unsigned.expression, u32::MAX).width < bits
    }

    /// Clang's `CheckTautologicalComparison`: whether every value of `other`
    /// compares the same way with `constant`, which another option reports.
    /// An in-range constant from a macro or an enumerator does not count.
    pub(super) fn clang_tautology(
        &mut self,
        operator: B,
        constant: ExpressionInfo<'tu>,
        constant_on_left: bool,
        other: ExpressionInfo<'tu>,
        bits: u32,
    ) -> bool {
        // The value `getIntegerConstantExpr` finds; without one bcc can
        // establish (an object's size bcc does not find, arithmetic on an
        // undefined shift's value), the ranges decide.
        let Some(value) = self
            .clang_integer_constant(constant.expression)
            .value()
            .and_then(Integer::to_i128)
        else {
            return false;
        };
        // `CheckTautologicalComparison` ranges the other operand exactly.
        let approximate = std::mem::replace(&mut self.implicit_conversions.exact, true);
        let range = self.clang_range(other.expression, u32::MAX);
        self.implicit_conversions.exact = approximate;
        // Above 128 bits the order of a constant `i128` holds against an
        // operand narrower than 128 bits is the one its low 128 bits give.
        let wide = bits > MAX_MODELED_BITS;
        let mut range = range;
        if wide && range.width >= MAX_MODELED_BITS {
            // A negative constant made unsigned lies above every value of a
            // non-negative operand narrower than the comparison: the order
            // its low 128 bits give against a narrower range.
            if value >= 0 || !range.non_negative || range.width >= bits - 1 {
                return false;
            }
            range.width = MAX_MODELED_BITS - 2;
        }
        let bits = bits.min(MAX_MODELED_BITS);
        let value = truncated(value, bits);
        let order = range.compare(value, bits);
        if order.constant_result(operator, constant_on_left).is_none() {
            return false;
        }
        let type_order = self.clang_type_range(other.ty).compare(value, bits);
        let by_type = !wide
            && type_order
                .constant_result(operator, constant_on_left)
                .is_some();
        if !by_type && range.width == 0 {
            return false;
        }
        // The comparison by type, when it decides, is the one Clang reads
        // whether the constant is in range from.
        let in_range = if by_type {
            type_order.in_range
        } else {
            order.in_range
        };
        // `IsEnumConstOrFromMacro` asks of the constant past its
        // parentheses and the operand a selection selects
        // (`IgnoreParenImpCasts`): `(INT_MIN >> 32)` starts in a macro.
        // An enumerator counts, not another named constant.
        let constant = self.selected_operand(constant.expression);
        let enumerator = matches!(constant.kind, E::Identifier(_))
            && self
                .expression_info(constant)
                .binding
                .is_some_and(|binding| {
                    matches!(self.bindings[binding].kind, super::BindingKind::Enumerator)
                });
        !(in_range && (enumerator || self.written_by_macro(constant.source_vectors)))
    }

    /// Clang's `IsEnumConstOrFromMacro` of a constant's place: a macro's
    /// expansion produced its first token, from the replacement list or an
    /// argument, and the macro is not `true` or `false`.
    fn written_by_macro(&self, source: crate::translation_phases::SourceVectors) -> bool {
        if source.length() == 0 || !self.context.produced_by_macro_expansion(source) {
            return false;
        }
        let name = if self.context.written_by_macro_body(source) {
            self.context.immediate_macro_name(source)
        } else {
            self.context.outermost_macro_name(source)
        };
        !matches!(name, Some("true" | "false"))
    }

    /// Clang's `TryGetExprRange`, with its approximation of sums: the fewest
    /// bits that hold `e`'s value, at most `limit`, and whether it can be
    /// negative. An implicit conversion narrows nothing but passes on a
    /// narrower operand; an explicit one is as wide as its type.
    pub(super) fn clang_range(&mut self, e: &'tu Expression<'tu>, limit: u32) -> IntRange {
        // `IgnoreParens` also steps into the operand a `_Generic` or
        // `__builtin_choose_expr` selects.
        let e = self.selected_operand(e);
        // The implicit conversion walk asks of every operand: each range is
        // computed once there.
        // A range that rests on a value bcc cannot establish as Clang does is
        // unknown, which taints every range computed from it
        // ([`Self::range_unknown`]).
        if self.implicit_conversions.walking {
            let key = (
                std::ptr::from_ref(e).addr(),
                limit,
                self.implicit_conversions.exact,
            );
            if let Some(&(range, unknown)) = self.implicit_conversions.ranges.get(&key) {
                self.implicit_conversions.unknown |= unknown;
                return range;
            }
            let outer = std::mem::take(&mut self.implicit_conversions.unknown);
            let range = self.computed_clang_range(e, limit);
            let unknown = self.implicit_conversions.unknown;
            self.implicit_conversions.unknown = outer || unknown;
            _ = self
                .implicit_conversions
                .ranges
                .insert(key, (range, unknown));
            return range;
        }
        self.computed_clang_range(e, limit)
    }

    /// [`Self::clang_range`] of `e`, parentheses and selections stepped
    /// through, computed.
    fn computed_clang_range(&mut self, e: &'tu Expression<'tu>, limit: u32) -> IntRange {
        #[cfg(test)]
        self.review_step(7);
        // `TryGetExprRange` first tries `EvaluateAsRValue`, which ignores
        // side effects; the walk asks so, and `-Wsign-compare` as before.
        // A `case` value is evaluated in a constant context, where
        // `__builtin_constant_p` of an operand that does not fold is 0, as
        // bcc's semantic value has it.
        let constant_context =
            self.implicit_conversions.in_case && self.expression_info(e).integer.is_some();
        // An out-of-range floating conversion's value is the bound (or 0 for
        // a NaN) that Clang's evaluator gives it too, going on past the
        // undefined conversion.
        // C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
        let overflowed = self.expression_info(e).folding.overflowed();
        let from_walk = !(constant_context || overflowed) && self.implicit_conversions.walking;
        let value = if constant_context || overflowed {
            self.expression_info(e).integer
        } else if from_walk {
            match self.evaluate_ignoring_side_effects(e) {
                | Some(super::emission::Value::Integer(value))
                    if self.integer_type(self.expression_info(e).ty).is_some() =>
                    Some(value),
                | _ => None,
            }
        } else {
            self.folded_integer(e)
        };
        // Clang's evaluator goes on past an undefined operation on constants
        // (a signed overflow wraps), where bcc's stops. The walk reports no
        // constant conversion of such a value, so a range from it is unknown
        // there.
        let value = match value {
            | Some(value) => Some(value),
            | None => match self.wrapped_value(e) {
                | Some(_) if self.implicit_conversions.walking => {
                    self.implicit_conversions.unknown = true;
                    None
                },
                | wrapped => wrapped,
            },
        };
        // The walk's evaluation answers a query as Clang does, so a query
        // that typing answered otherwise leaves its value Clang's.
        if let Some(value) = value.and_then(Integer::to_i128)
            && (constant_context
                || !self.unfolded_query(e)
                || from_walk && self.query_answers_differ(e))
        {
            return IntRange::of_value(value, limit);
        }
        if let Some(range) = value.and_then(|value| self.wide_value_range(value, limit)) {
            return range;
        }
        if self.implicit_conversions.walking && self.value_unknown(e) {
            self.implicit_conversions.unknown = true;
        }
        let info = self.expression_info(e);
        let whole = self.clang_type_range(info.ty);
        match e.kind {
            | E::Conditional(c) => {
                // `EvaluateAsBooleanCondition` ignores side effects, as the
                // walk's evaluation does.
                let condition = c.condition_expression;
                let taken = self.folded_condition(condition).or_else(|| {
                    let taken = self.walk_condition_truth(condition);
                    if taken.is_none() && self.value_unknown(condition) {
                        self.implicit_conversions.unknown = true;
                    }
                    taken
                });
                if let Some(taken) = taken {
                    let arm = if taken {
                        c.then_expression
                    } else {
                        c.else_expression
                    };
                    return self.clang_converted_range(arm, info.ty, limit);
                }
                let then = self.clang_converted_range(c.then_expression, info.ty, limit);
                let other = self.clang_converted_range(c.else_expression, info.ty, limit);
                IntRange::join(then, other)
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => self.clang_binary_range(
                info.ty,
                whole,
                operator,
                left_expression,
                right_expression,
                limit,
            ),
            | E::Unary {
                operator,
                operand_expression,
            } => match operator {
                | U::LogicalNot => IntRange::BOOL,
                | U::Indirection | U::AddressOf => whole,
                | U::Minus | U::BitwiseNot if whole.non_negative =>
                    self.clang_converted_range(operand_expression, info.ty, limit),
                | U::Minus => {
                    let operand = self.clang_converted_range(operand_expression, info.ty, limit);
                    IntRange {
                        width:        operand.width.saturating_add(1).min(limit),
                        non_negative: false,
                    }
                },
                | U::BitwiseNot => {
                    let operand = self.clang_converted_range(operand_expression, info.ty, limit);
                    IntRange {
                        width:        (operand.width + u32::from(operand.non_negative)).min(limit),
                        non_negative: false,
                    }
                },
                | _ => self.clang_range(operand_expression, limit),
            },
            | _ => info.bit_field.map_or(whole, |width| IntRange {
                width,
                non_negative: whole.non_negative,
            }),
        }
    }

    /// The range of a non-negative value wider than `i128` holds (a
    /// bit-precise constant of more than 128 bits): its active bits, as
    /// `GetValueRange` counts them. A negative one keeps its type's range.
    fn wide_value_range(&self, value: Integer, limit: u32) -> Option<IntRange> {
        _ = value.wide?;
        let zero = Integer {
            value: 0,
            wide: None,
            ..value
        };
        if value.signed && self.wide.compare(value, zero) == std::cmp::Ordering::Less {
            return None;
        }
        // The least width whose unsigned maximum holds the value, by binary
        // search: a bit-precise type may be a million bits wide.
        let fits = |bits: u32| {
            self.wide
                .compare(value, self.wide.bound(bits, false, false))
                != std::cmp::Ordering::Greater
        };
        let (mut low, mut high) = (129, value.bits.max(129));
        if !fits(high) {
            low = high;
        }
        while low < high {
            let middle = low + (high - low) / 2;
            if fits(middle) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        let width = low;
        Some(IntRange {
            width:        width.min(limit),
            non_negative: true,
        })
    }

    /// The value of a shift count or divisor as Clang's
    /// `getIntegerConstantExpr` finds it ([`Self::clang_integer_constant`]),
    /// which folds a call of a builtin on a constant
    /// (`__builtin_ctz(0xf00u)`) too; an operand that is such a constant
    /// bcc cannot fold makes the range computed from it unknown.
    fn clang_constant_operand(&mut self, e: &'tu Expression<'tu>) -> Option<i128> {
        match self.clang_integer_constant(e) {
            | ClangConstant::Value(value) => value.to_i128(),
            | ClangConstant::Unknown => {
                self.implicit_conversions.unknown = true;
                None
            },
            | ClangConstant::None => None,
        }
    }

    /// The binary half of [`Self::clang_range`], in a type of range `whole`.
    fn clang_binary_range(
        &mut self,
        ty: TypeId,
        whole: IntRange,
        operator: B,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        limit: u32,
    ) -> IntRange {
        let width = whole.width;
        // A compound assignment to a bit-field gives a value Clang promotes
        // as the bit-field's (`isPromotableBitField`), which bcc's types do
        // not say: its range is unknown.
        if super::implicit_conversions::is_compound_assignment(operator)
            && self.expression_info(left).bit_field.is_some()
        {
            self.implicit_conversions.unknown = true;
        }
        let combine: fn(IntRange, IntRange) -> IntRange = match operator {
            | B::LogicalAnd
            | B::LogicalOr
            | B::LessThan
            | B::LessThanOrEqual
            | B::GreaterThan
            | B::GreaterThanOrEqual
            | B::Equal
            | B::NotEqual => return IntRange::BOOL,
            | B::Assignment => return self.clang_converted_range(right, ty, limit),
            | B::Comma => return self.clang_range(right, limit),
            | B::RightShift | B::RightShiftAssignment => {
                let mut range = self.clang_converted_range(left, ty, limit);
                if let Some(shift) = self.clang_constant_operand(right)
                    && shift >= 0
                {
                    range.narrow_by(shift);
                }
                return range;
            },
            | B::LeftShift => {
                let one = matches!(Self::without_casts(left).kind, E::Constant(_))
                    && self
                        .expression_info(Self::without_casts(left))
                        .integer
                        .and_then(Integer::to_i128)
                        == Some(1);
                return IntRange {
                    width,
                    non_negative: one || whole.non_negative,
                };
            },
            | B::Division => {
                let mut range = self.clang_converted_range(left, ty, width);
                if let Some(divisor) = self.clang_constant_operand(right) {
                    // `APSInt::logBase2` of the divisor converted to the
                    // operation's type: one past every width for zero, the
                    // sign bit for a negative one.
                    let log2 = match divisor {
                        | value if value > 0 => i128::from(value.ilog2()),
                        | value if value < 0 => i128::from(width) - 1,
                        | _ => i128::MAX,
                    };
                    range.narrow_by(log2);
                    range.width = range.width.min(limit);
                    return range;
                }
                let other = self.clang_converted_range(right, ty, width);
                return IntRange {
                    width:        range.width,
                    non_negative: range.non_negative && other.non_negative,
                };
            },
            | B::BitwiseAnd | B::BitwiseAndAssignment => IntRange::bit_and,
            | B::Modulo => IntRange::rem,
            // Clang approximates a sum, difference or product by the wider
            // operand except where it asks for exact ranges.
            | B::Addition if self.implicit_conversions.exact => IntRange::sum,
            | B::Multiplication if self.implicit_conversions.exact => IntRange::product,
            | B::Addition | B::Multiplication | B::BitwiseOr | B::BitwiseXor => IntRange::join,
            | B::Subtraction
                if !matches!(
                    self.types.nodes[self.expression_info(left).ty.index],
                    TypeKind::Pointer(_) | TypeKind::Array(..)
                ) =>
                if self.implicit_conversions.exact {
                    IntRange::difference
                } else {
                    IntRange::join
                },
            | _ => return whole,
        };
        // A compound assignment's left operand is the object itself, and
        // its right one converts to the operation's type, not the result's.
        let (left, right) = if operator == B::BitwiseAndAssignment {
            let operation = self.converted_or_own(right);
            (
                self.clang_range(left, width),
                self.clang_converted_range(right, operation, width),
            )
        } else {
            (
                self.clang_converted_range(left, ty, width),
                self.clang_converted_range(right, ty, width),
            )
        };
        let combined = combine(left, right);
        IntRange {
            width:        combined.width.min(limit),
            non_negative: combined.non_negative || whole.non_negative,
        }
    }

    /// [`Self::clang_range`] of `e` converted implicitly to `ty`, as the
    /// usual arithmetic conversions leave an operand. An operand already
    /// of type `ty` has no conversion in Clang's tree, so keeps its range.
    fn clang_converted_range(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        limit: u32,
    ) -> IntRange {
        if self.expression_info(e).ty.unqualified() == ty.unqualified() {
            return self.clang_range(e, limit);
        }
        // Clang evaluates the conversion itself first: a constant has the
        // range of its converted value, a floating one's toward zero.
        // C99: §6.3.1.3p2-p3, p. 43; PDF p. 55; §6.3.1.4p1, p. 43; PDF p. 55.
        // A binary128 constant's value is exact too.
        let converted_floating = if self.implicit_conversions.walking
            && let Some((bits, signed)) = self.integer_type(ty)
            && self.float_semantics(self.expression_info(e).ty).is_some()
            && let Some(converted) = self.floating_constant_to_integer(e, bits, signed)
        {
            match converted {
                | super::implicit_conversions::ConvertedConstant::Fits(value) => Some(Integer {
                    value,
                    bits: 128,
                    signed: true,
                    wide: None,
                }),
                // Out of range, the conversion is undefined; Clang's
                // evaluator goes on with a value of its own
                // (`APFloat::convertToInteger`), which the walk does not
                // establish.
                // C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55.
                | super::implicit_conversions::ConvertedConstant::OutOfRange => {
                    self.implicit_conversions.unknown = true;
                    return self.clang_type_range(ty);
                },
            }
        } else {
            None
        };
        if let Some((bits, signed)) = self.integer_type(ty)
            && let Some(value) = converted_floating
                .or_else(|| self.folded_integer(e))
                .and_then(Integer::to_i128)
        {
            let wrapped = truncated(value, bits);
            if !signed {
                return IntRange {
                    width:        128 - truncated(wrapped.cast_signed(), limit).leading_zeros(),
                    non_negative: true,
                };
            }
            let converted = if bits < MAX_MODELED_BITS && wrapped >> (bits - 1) != 0 {
                (wrapped | !((1_u128 << bits) - 1)).cast_signed()
            } else {
                wrapped.cast_signed()
            };
            return IntRange::of_value(converted, limit);
        }
        let output = self.clang_type_range(ty);
        let operand = self.clang_range(e, limit.min(output.width));
        if operand.width >= output.width {
            output
        } else {
            IntRange {
                width:        operand.width,
                non_negative: operand.non_negative || output.non_negative,
            }
        }
    }

    /// Clang's `IntRange::forValueOfType`; any other type has no useful range.
    pub(super) fn clang_type_range(&self, ty: TypeId) -> IntRange {
        // A complex integer ranges as its element type.
        if let TypeKind::Scalar(scalar) = self.types.nodes[ty.unqualified().index]
            && scalar.real_type() != scalar
        {
            return self.types.target.integer(scalar.real_type()).map_or(
                IntRange::UNKNOWN,
                |(width, signed)| IntRange {
                    width,
                    non_negative: !signed,
                },
            );
        }
        self.integer_type(ty)
            .map_or(IntRange::UNKNOWN, |(width, signed)| IntRange {
                width,
                non_negative: !signed,
            })
    }

    fn without_casts(mut e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
        loop {
            match e.kind {
                | E::Parenthesized { expression } => e = expression,
                | E::Cast {
                    operand_expression, ..
                } => e = operand_expression,
                | _ => return e,
            }
        }
    }

    /// GCC's words for a conditional whose signed operand converts to the
    /// other's unsigned type.
    /// C99: §6.5.15p5, p. 90; PDF p. 102.
    pub(super) fn check_conditional_sign(
        &mut self,
        then_value: &'tu Expression<'tu>,
        else_value: &'tu Expression<'tu>,
    ) {
        if self.context.configuration.compiler_identity() != CompilerIdentity::Gcc
            || self.evaluation_inhibited()
        {
            return;
        }
        let (left, right) = (
            self.expression_info(then_value),
            self.expression_info(else_value),
        );
        let Some(left_signed) = self.converts_sign(left, right) else {
            return;
        };
        let (signed, unsigned) = if left_signed {
            (left, right)
        } else {
            (right, left)
        };
        if self.cannot_be_negative(signed.expression) {
            return;
        }
        // GCC names the unsigned operand's own type, which differs from its
        // promoted one only for an enumeration.
        let unsigned_type = if self.enum_tag(unsigned.ty).is_some() {
            unsigned.ty.unqualified()
        } else {
            self.promoted(unsigned).unqualified()
        };
        let from = self.type_spelling(signed.ty.unqualified(), true);
        let to = self.type_spelling(unsigned_type, true);
        if let (Some(from), Some(to)) = (from, to) {
            let text = format_in!(
                self.scratch,
                "operand of '?:' changes signedness from '{from}' to '{to}' due to unsignedness \
                 of other operand"
            );
            let name = self.context.string_cache.intern(text);
            self.spelled_group_diagnostic(
                DiagnosticGroup::SignCompare,
                SemanticErrorKind::SignCompare,
                signed.expression.source_vectors,
                Some(name),
                signed.expression.source_vectors,
            );
        }
    }

    /// Whether the usual arithmetic conversions of two integer operands make
    /// a signed one unsigned, and if so whether that one is `left`.
    fn converts_sign(
        &mut self,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
    ) -> Option<bool> {
        let (left_type, right_type) = (self.promoted(left), self.promoted(right));
        let (left_bits, left_signed) = self.integer_type(left_type)?;
        let (right_bits, right_signed) = self.integer_type(right_type)?;
        if left_signed == right_signed {
            return None;
        }
        // The wider signed type holds every value of the unsigned one.
        let signed_bits = if left_signed { left_bits } else { right_bits };
        let unsigned_bits = if left_signed { right_bits } else { left_bits };
        (signed_bits <= unsigned_bits).then_some(left_signed)
    }

    fn promoted(&mut self, info: ExpressionInfo<'tu>) -> TypeId {
        self.promote(info, info.ty.unqualified())
    }

    /// GCC's `tree_expr_nonnegative_warnv_p` after `fold_for_warn`: whether
    /// `e`'s value is known not to be negative.
    fn cannot_be_negative(&self, e: &'tu Expression<'tu>) -> bool {
        self.folded_sign(e).nonnegative
    }

    /// What `fold` and then the proof know of `e`, from its operands, once for
    /// each node. `fold` reduces what has no bearing on the value, and a form
    /// it does not reduce answers by its code: a clamp folds to `MAX_EXPR`, a
    /// mask moves through a cast or a shift, and an unknown form is not known.
    /// C99: §6.5.3.3p5, p. 79; PDF p. 91; §6.5.8p6, p. 86; PDF p. 98;
    /// §6.5.9p3, p. 87; PDF p. 99; §6.5.10-§6.5.14, pp. 87-89; PDF pp. 99-101;
    /// §6.5.15p4, p. 90; PDF p. 102.
    fn folded_sign(&self, e: &'tu Expression<'tu>) -> FoldedSign {
        let e = Self::without_parentheses(e);
        let info = self.expression_info(e);
        // A constant with no value here (`1 / 0`, `1 << -1`, a wide `_BitInt`)
        // answers by its form.
        if info.ice
            && let Some(value) = info.integer.and_then(Integer::to_i128)
        {
            return FoldedSign::constant(value);
        }
        // `_Generic` and `__builtin_choose_expr` are the operand they select.
        // C11: §6.5.1.1p4, p. 79; PDF p. 97.
        if let Some(selected) = info.selected_expression {
            return self.folded_sign(selected);
        }
        let folded = match e.kind {
            | E::Unary {
                operator,
                operand_expression,
            } => self.unary_sign(info.ty, operator, operand_expression),
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => self.binary_sign(operator, left_expression, right_expression),
            | E::Conditional(c) => {
                let condition = self.folded_sign(c.condition_expression);
                match condition.value {
                    | Some(0) => self.folded_sign(c.else_expression),
                    | Some(_) => self.folded_sign(c.then_expression),
                    | None => {
                        let then_sign = self.folded_sign(c.then_expression);
                        FoldedSign::proved(
                            self.clamp_cannot_be_negative(c)
                                // `a ? 1 : a` is either that constant or zero.
                                || (then_sign.value.is_some()
                                    && then_sign.nonnegative
                                    && self.same_operand(c.condition_expression, c.else_expression))
                                || (then_sign.nonnegative
                                    && self.cannot_be_negative(c.else_expression)),
                        )
                    },
                }
            },
            // `a ?: b` is `a ? a : b`, with `a` once.
            | E::OmittedConditional(c) => {
                let condition = self.folded_sign(c.condition_expression);
                match condition.value {
                    | Some(0) => self.folded_sign(c.else_expression),
                    | Some(_) => condition,
                    | None => FoldedSign::proved(
                        condition.nonnegative && self.cannot_be_negative(c.else_expression),
                    ),
                }
            },
            | E::Cast {
                operand_expression, ..
            } => self.cast_sign(info.ty, operand_expression),
            | E::Call {
                function_expression,
                ..
            } => FoldedSign::proved(self.call_cannot_be_negative(function_expression)),
            | E::StatementExpression(block) => self
                .statement_expression_tail(block)
                .map_or(FoldedSign::UNKNOWN, |(_, tail)| self.folded_sign(tail)),
            | _ => FoldedSign::UNKNOWN,
        };
        match (folded.value, self.integer_type(info.ty)) {
            | (Some(value), _) => self.converted_constant(info.ty, value),
            | (None, Some((_, false))) => FoldedSign::proved(true),
            | _ => folded,
        }
    }

    /// `value` as a constant of the integer type `ty`, which a type wider than
    /// the host's range leaves unknown unless it is unsigned.
    /// C99: §6.3.1.2p1, p. 43; PDF p. 55; §6.3.1.3p1-3, p. 43; PDF p. 55.
    fn converted_constant(&self, ty: TypeId, value: i128) -> FoldedSign {
        if self.types.nodes[self.types.non_atomic(ty).index] == TypeKind::Scalar(Scalar::Bool) {
            return FoldedSign::constant(i128::from(value != 0));
        }
        let Some((bits, signed)) = self.integer_type(ty) else {
            return FoldedSign::constant(value);
        };
        if bits >= MAX_MODELED_BITS {
            return if signed {
                FoldedSign::constant(value)
            } else {
                FoldedSign::proved(true)
            };
        }
        let low = truncated(value, bits);
        let negative = signed && low >> (bits - 1) == 1;
        let extended = if negative {
            low | u128::MAX << bits
        } else {
            low
        };
        FoldedSign::constant(extended.cast_signed())
    }

    fn unary_sign(&self, ty: TypeId, operator: U, operand: &'tu Expression<'tu>) -> FoldedSign {
        match operator {
            // A `NON_LVALUE_EXPR` of the promoted operand.
            | U::Plus => self.cast_sign(ty, operand),
            | U::Extension => self.folded_sign(operand),
            | U::Minus | U::BitwiseNot => {
                // `- -a` and `~~a` are `a`.
                if let E::Unary {
                    operator: inner,
                    operand_expression,
                } = Self::without_parentheses(operand).kind
                    && inner == operator
                {
                    return self.folded_sign(operand_expression);
                }
                self.folded_sign(operand)
                    .value
                    .and_then(|value| match operator {
                        | U::Minus => value.checked_neg(),
                        | _ => Some(!value),
                    })
                    .map_or(FoldedSign::UNKNOWN, FoldedSign::constant)
            },
            | U::LogicalNot => self
                .folded_sign(operand)
                .value
                .map_or(FoldedSign::proved(true), |value| {
                    FoldedSign::constant(i128::from(value == 0))
                }),
            | _ => FoldedSign::UNKNOWN,
        }
    }

    /// `match.pd`'s reductions of an integer operation, and otherwise
    /// `tree_binary_nonnegative_warnv_p`. A reduction applies to an operand
    /// with side effects too, which stays as a comma's left operand, but to
    /// no floating operand, whose NaNs and signed zeros survive it.
    fn binary_sign(
        &self,
        operator: B,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
    ) -> FoldedSign {
        let (first, second) = (self.folded_sign(left), self.folded_sign(right));
        match operator {
            // Neither a `COMPOUND_EXPR` nor a `MODIFY_EXPR` is a constant,
            // whatever it ends with.
            | B::Comma => return FoldedSign::proved(second.nonnegative),
            | B::Assignment => {
                let stored = second.value.map_or(second, |value| {
                    self.converted_constant(self.expression_info(left).ty, value)
                });
                return FoldedSign::proved(stored.nonnegative);
            },
            | _ => {},
        }
        if let Some(base) = Self::compound_base(operator) {
            return FoldedSign::proved(self.binary_sign(base, left, right).nonnegative);
        }
        if matches!(
            operator,
            B::LessThan
                | B::LessThanOrEqual
                | B::GreaterThan
                | B::GreaterThanOrEqual
                | B::Equal
                | B::NotEqual
                | B::LogicalAnd
                | B::LogicalOr
        ) {
            return FoldedSign::proved(true);
        }
        let integers = self.integer_type(self.expression_info(left).ty).is_some()
            && self.integer_type(self.expression_info(right).ty).is_some();
        if let Some(folded) = integers
            .then(|| self.reduced_sign(operator, (left, first), (right, second)))
            .flatten()
        {
            return folded;
        }
        FoldedSign::proved(match operator {
            | B::BitwiseAnd => first.nonnegative || second.nonnegative,
            | B::Multiplication if self.same_operand(left, right) => true,
            | B::BitwiseOr | B::BitwiseXor | B::Multiplication | B::Division =>
                first.nonnegative && second.nonnegative,
            // `a + a` folds to `a * 2`.
            | B::Addition if integers && self.same_operand(left, right) => first.nonnegative,
            | B::Addition =>
                self.zero_extended_sum_fits(left, right)
                    || self.disjoint_masks(left, right)
                    || (Self::is_truth_value(left) && second.value.is_some_and(|value| value >= 0))
                    || (Self::is_truth_value(right) && first.value.is_some_and(|value| value >= 0))
                    || (!integers && first.nonnegative && second.nonnegative),
            | B::Modulo => first.nonnegative,
            | B::RightShift => second.value.is_some_and(|shift| shift >= 0) && first.nonnegative,
            // `(a & m) << n` folds to `(a << n) & (m << n)`.
            | B::LeftShift => {
                let bits = self.integer_type(self.expression_info(left).ty);
                let shift = self.expression_info(right);
                match (
                    self.positive_mask(left),
                    shift
                        .integer
                        .filter(|_| shift.ice)
                        .and_then(Integer::to_i128),
                    bits,
                ) {
                    | (Some(mask), Some(shift), Some((bits, _))) =>
                        (0..i128::from(bits)).contains(&shift)
                            && i128::from(128 - mask.leading_zeros()) + shift < i128::from(bits),
                    | _ => false,
                }
            },
            | _ => false,
        })
    }

    /// What `fold` leaves of an operation whose result one operand decides,
    /// or that leaves the other as it was, if it leaves less.
    /// C99: §6.5.5p4-6, p. 82; PDF p. 94; §6.5.6p5-6, p. 83; PDF p. 95;
    /// §6.5.7p3, p. 84; PDF p. 96; §6.5.10-§6.5.12, pp. 87-88; PDF pp. 99-100.
    fn reduced_sign(
        &self,
        operator: B,
        (left, first): (&'tu Expression<'tu>, FoldedSign),
        (right, second): (&'tu Expression<'tu>, FoldedSign),
    ) -> Option<FoldedSign> {
        let constant = |value| Some(FoldedSign::constant(value));
        if let (Some(a), Some(b)) = (first.value, second.value)
            && let Some(value) = Self::constant_operation(operator, a, b)
        {
            return constant(value);
        }
        let same =
            || first.value.is_none() && second.value.is_none() && self.same_operand(left, right);
        match (operator, first.value, second.value) {
            | (B::BitwiseXor | B::Subtraction | B::Modulo | B::RightShift, ..) if same() =>
                constant(0),
            | (B::Division, ..) if same() => constant(1),
            | (B::BitwiseOr | B::BitwiseAnd, ..) if same() => Some(first),
            | (B::BitwiseAnd, ..) if self.complements(left, right) => constant(0),
            // One operand decides the result.
            | (B::Multiplication | B::BitwiseAnd | B::LeftShift | B::RightShift, Some(0), _)
            | (B::Multiplication | B::BitwiseAnd, _, Some(0))
            | (B::Division | B::Modulo, Some(0), None)
            | (B::Modulo, _, Some(1 | -1)) => constant(0),
            | (B::BitwiseOr, Some(-1), _) | (B::BitwiseOr, _, Some(-1)) => constant(-1),
            // One operand leaves the other as it was.
            | (B::Multiplication, Some(1), _)
            | (B::Addition | B::BitwiseXor | B::BitwiseOr, Some(0), _)
            | (B::BitwiseAnd, Some(-1), _) => Some(second),
            | (B::Multiplication | B::Division, _, Some(1))
            | (
                B::Addition
                | B::Subtraction
                | B::BitwiseXor
                | B::BitwiseOr
                | B::LeftShift
                | B::RightShift,
                _,
                Some(0),
            )
            | (B::BitwiseAnd, _, Some(-1)) => Some(first),
            | _ => None,
        }
    }

    /// `a` and `~a`, in either order.
    fn complements(&self, left: &'tu Expression<'tu>, right: &'tu Expression<'tu>) -> bool {
        let complement_of = |e: &'tu Expression<'tu>, other: &'tu Expression<'tu>| {
            matches!(Self::without_parentheses(e).kind, E::Unary {
                operator: U::BitwiseNot,
                operand_expression,
            } if self.same_operand(operand_expression, other))
        };
        complement_of(left, right) || complement_of(right, left)
    }

    /// `(a & m) + (b & n)` with no bit in common folds to a bitwise or.
    fn disjoint_masks(&self, left: &'tu Expression<'tu>, right: &'tu Expression<'tu>) -> bool {
        self.positive_mask(left)
            .zip(self.positive_mask(right))
            .is_some_and(|(m, n)| m & n == 0)
    }

    /// A value of zero or one, with which `fold` distributes an operation over
    /// the two cases.
    /// C99: §6.5.3.3p5, p. 79; PDF p. 91; §6.5.8p6, p. 86; PDF p. 98.
    fn is_truth_value(e: &'tu Expression<'tu>) -> bool {
        matches!(
            Self::without_parentheses(e).kind,
            E::Unary {
                operator: U::LogicalNot,
                ..
            } | E::Binary {
                operator: B::LessThan
                    | B::LessThanOrEqual
                    | B::GreaterThan
                    | B::GreaterThanOrEqual
                    | B::Equal
                    | B::NotEqual
                    | B::LogicalAnd
                    | B::LogicalOr,
                ..
            }
        )
    }

    /// The value of an operation on two folded values, within the host's
    /// range. A shift or a divisor it does not define stays unfolded.
    fn constant_operation(operator: B, a: i128, b: i128) -> Option<i128> {
        match operator {
            | B::Multiplication => a.checked_mul(b),
            | B::Addition => a.checked_add(b),
            | B::Subtraction => a.checked_sub(b),
            | B::Division => a.checked_div(b),
            | B::Modulo => a.checked_rem(b),
            | B::BitwiseAnd => Some(a & b),
            | B::BitwiseOr => Some(a | b),
            | B::BitwiseXor => Some(a ^ b),
            | _ => None,
        }
    }

    /// The operation a compound assignment stores the result of.
    /// C99: §6.5.16.2p3, p. 93; PDF p. 105.
    const fn compound_base(operator: B) -> Option<B> {
        Some(match operator {
            | B::MultiplicationAssignment => B::Multiplication,
            | B::DivisionAssignment => B::Division,
            | B::ModuloAssignment => B::Modulo,
            | B::AdditionAssignment => B::Addition,
            | B::SubtractionAssignment => B::Subtraction,
            | B::LeftShiftAssignment => B::LeftShift,
            | B::RightShiftAssignment => B::RightShift,
            | B::BitwiseAndAssignment => B::BitwiseAnd,
            | B::BitwiseXorAssignment => B::BitwiseXor,
            | B::BitwiseOrAssignment => B::BitwiseOr,
            | _ => return None,
        })
    }

    /// `PLUS_EXPR`: the sum of two zero extensions is nonnegative if both are
    /// at least two bits narrower than the result. Nothing else about a sum
    /// is proved, a sum with a constant included.
    /// C99: §6.3.1.1p2, pp. 42-43; PDF pp. 54-55; §6.5.6p5, p. 83; PDF p. 95.
    fn zero_extended_sum_fits(
        &self,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
    ) -> bool {
        let extended = |e: &'tu Expression<'tu>| {
            let mut e = Self::without_parentheses(e);
            while let E::Cast {
                operand_expression, ..
            } = e.kind
            {
                let inner = Self::without_parentheses(operand_expression);
                let (Some((to, _)), Some((from, _))) = (
                    self.integer_type(self.expression_info(e).ty),
                    self.integer_type(self.expression_info(inner).ty),
                ) else {
                    return None;
                };
                if to <= from {
                    break;
                }
                e = inner;
            }
            let info = self.expression_info(e);
            if info.ice {
                return None;
            }
            // An `INTEGER_TYPE`: neither `_Bool` nor an enumeration.
            let plain = match self.types.nodes[self.types.non_atomic(info.ty).index] {
                | TypeKind::Scalar(scalar) => scalar != Scalar::Bool,
                | TypeKind::BitInt { .. } => true,
                | _ => false,
            };
            self.integer_type(info.ty)
                .filter(|&(_, signed)| plain && !signed)
                .map(|(bits, _)| info.bit_field.unwrap_or(bits))
        };
        let Some((result, _)) = self
            .integer_type(self.expression_info(left).ty)
            .zip(self.integer_type(self.expression_info(right).ty))
            .map(|(a, b)| if a.0 >= b.0 { a } else { b })
        else {
            return false;
        };
        extended(left)
            .zip(extended(right))
            .is_some_and(|(a, b)| a.max(b) + 1 < result.max(32))
    }

    /// The nonnegative constant `e` masks with, if it is such a bitwise and.
    fn positive_mask(&self, e: &'tu Expression<'tu>) -> Option<i128> {
        let mut e = Self::without_parentheses(e);
        while let E::Unary {
            operator: U::Plus,
            operand_expression,
        } = e.kind
        {
            e = Self::without_parentheses(operand_expression);
        }
        let E::Binary {
            operator: B::BitwiseAnd,
            left_expression,
            right_expression,
        } = e.kind
        else {
            return None;
        };
        [left_expression, right_expression]
            .into_iter()
            .find_map(|operand| {
                let operand = self.expression_info(operand);
                operand
                    .integer
                    .filter(|_| operand.ice)
                    .and_then(Integer::to_i128)
                    .filter(|&value| value >= 0)
            })
    }

    /// A conditional GCC folds to `MAX_EXPR`, which either nonnegative
    /// operand bounds, to `MIN_EXPR`, which needs both, or to `ABS_EXPR`.
    fn clamp_cannot_be_negative(&self, c: &'tu ConditionalExpression<'tu>) -> bool {
        let E::Binary {
            operator,
            left_expression: left,
            right_expression: right,
        } = Self::without_parentheses(c.condition_expression).kind
        else {
            return false;
        };
        let less = match operator {
            | B::LessThan | B::LessThanOrEqual => true,
            | B::GreaterThan | B::GreaterThanOrEqual => false,
            | _ => return false,
        };
        let (then_value, else_value) = (c.then_expression, c.else_expression);
        if self.constant_clamp_cannot_be_negative(operator, left, right, then_value, else_value) {
            return true;
        }
        let larger = if self.same_operand(left, then_value) && self.same_operand(right, else_value)
        {
            !less
        } else if self.same_operand(left, else_value) && self.same_operand(right, then_value) {
            less
        } else {
            let zero = |e: &'tu Expression<'tu>| {
                let info = self.expression_info(e);
                info.ice && info.integer.is_some_and(Integer::is_zero)
            };
            let (value, value_is_less) = if zero(right) {
                (left, less)
            } else if zero(left) {
                (right, !less)
            } else {
                return false;
            };
            // `a < 0 ? -a : a` and `a > 0 ? a : -a`.
            let negated = |e: &'tu Expression<'tu>| {
                matches!(Self::without_parentheses(e).kind, E::Unary {
                    operator: U::Minus,
                    operand_expression,
                } if self.same_operand(operand_expression, value))
            };
            return if value_is_less {
                negated(then_value) && self.same_operand(else_value, value)
            } else {
                negated(else_value) && self.same_operand(then_value, value)
            };
        };
        if larger {
            self.cannot_be_negative(left) || self.cannot_be_negative(right)
        } else {
            self.cannot_be_negative(left) && self.cannot_be_negative(right)
        }
    }

    /// `a < 1 ? 0 : a` and its like, whose bound is one off the constant the
    /// comparison names, which GCC also folds to `MAX_EXPR`.
    fn constant_clamp_cannot_be_negative(
        &self,
        operator: B,
        left: &'tu Expression<'tu>,
        right: &'tu Expression<'tu>,
        then_value: &'tu Expression<'tu>,
        else_value: &'tu Expression<'tu>,
    ) -> bool {
        let constant = |e: &'tu Expression<'tu>| {
            let info = self.expression_info(e);
            info.integer.filter(|_| info.ice).and_then(Integer::to_i128)
        };
        let (value, compared, operator) = match (constant(left), constant(right)) {
            | (None, Some(compared)) => (left, compared, operator),
            | (Some(compared), None) => (
                right,
                compared,
                match operator {
                    | B::LessThan => B::GreaterThan,
                    | B::GreaterThan => B::LessThan,
                    | B::LessThanOrEqual => B::GreaterThanOrEqual,
                    | _ => B::LessThanOrEqual,
                },
            ),
            | _ => return false,
        };
        // Against the limit of the operand's type, GCC's comparison decides
        // itself, or names the one value there is.
        if let Some((bits, true)) = self.integer_type(self.expression_info(value).ty)
            && bits <= 128
        {
            let highest = i128::MAX >> (128 - bits);
            let lowest = -highest - 1;
            match operator {
                | B::GreaterThan if compared >= highest =>
                    return self.cannot_be_negative(else_value),
                | B::LessThanOrEqual if compared >= highest =>
                    return self.cannot_be_negative(then_value),
                | B::LessThan if compared <= lowest => return self.cannot_be_negative(else_value),
                | B::GreaterThanOrEqual if compared <= lowest =>
                    return self.cannot_be_negative(then_value),
                | B::GreaterThanOrEqual
                    if compared == highest && self.same_operand(then_value, value) =>
                    return self.cannot_be_negative(else_value),
                | B::LessThan if compared == highest && self.same_operand(else_value, value) =>
                    return self.cannot_be_negative(then_value),
                | _ => {},
            }
        }
        // The bound is what the constant arm gives for every value up to
        // `limit`. Past the host's range the proof is declined.
        let (limit, bound) = match operator {
            | B::LessThan if self.same_operand(else_value, value) =>
                (compared.checked_sub(1), then_value),
            | B::LessThanOrEqual if self.same_operand(else_value, value) =>
                (Some(compared), then_value),
            | B::GreaterThan if self.same_operand(then_value, value) =>
                (Some(compared), else_value),
            | B::GreaterThanOrEqual if self.same_operand(then_value, value) =>
                (compared.checked_sub(1), else_value),
            | _ => return false,
        };
        let Some(limit) = limit else {
            return false;
        };
        constant(bound).is_some_and(|bound| {
            bound >= 0 && (bound == limit || limit.checked_add(1) == Some(bound))
        })
    }

    /// GCC's `operand_equal_p`, for operands without side effects.
    pub(in crate::translation_phases::semantic_analysis) fn same_operand(
        &self,
        a: &'tu Expression<'tu>,
        b: &'tu Expression<'tu>,
    ) -> bool {
        let (a, b) = (self.without_value_casts(a), self.without_value_casts(b));
        let (left, right) = (self.expression_info(a), self.expression_info(b));
        // Reading either again is another effect, which `operand_equal_p` does
        // not compare away.
        if self.is_effectful_read(a) || self.is_effectful_read(b) {
            return false;
        }
        if left.ice && right.ice {
            return left.integer.and_then(Integer::to_i128)
                == right.integer.and_then(Integer::to_i128);
        }
        match (a.kind, b.kind) {
            | (E::Identifier(_), E::Identifier(_)) =>
                left.binding.is_some() && left.binding == right.binding,
            | (
                E::Binary {
                    operator: first,
                    left_expression: first_left,
                    right_expression: first_right,
                },
                E::Binary {
                    operator: second,
                    left_expression: second_left,
                    right_expression: second_right,
                },
            ) =>
                first == second
                    && !Self::is_assignment(first)
                    && ((self.same_operand(first_left, second_left)
                        && self.same_operand(first_right, second_right))
                        || (matches!(
                            first,
                            B::Addition
                                | B::Multiplication
                                | B::BitwiseAnd
                                | B::BitwiseOr
                                | B::BitwiseXor
                                | B::Equal
                                | B::NotEqual
                        ) && self.same_operand(first_left, second_right)
                            && self.same_operand(first_right, second_left))),
            | (
                E::Cast {
                    operand_expression: first,
                    ..
                },
                E::Cast {
                    operand_expression: second,
                    ..
                },
            ) =>
                left.ty.unqualified() == right.ty.unqualified() && self.same_operand(first, second),
            | (
                E::Unary {
                    operator: first,
                    operand_expression: first_operand,
                },
                E::Unary {
                    operator: second,
                    operand_expression: second_operand,
                },
            ) =>
                first == second
                    && matches!(
                        first,
                        U::Minus | U::Plus | U::BitwiseNot | U::LogicalNot | U::Indirection
                    )
                    && self.same_operand(first_operand, second_operand),
            | (
                E::DirectMember {
                    base_expression: first,
                    member: first_member,
                },
                E::DirectMember {
                    base_expression: second,
                    member: second_member,
                },
            )
            | (
                E::IndirectMember {
                    base_expression: first,
                    member: first_member,
                },
                E::IndirectMember {
                    base_expression: second,
                    member: second_member,
                },
            ) => first_member.name == second_member.name && self.same_operand(first, second),
            | _ => false,
        }
    }

    /// `e` without parentheses or a cast that keeps every value: to the same
    /// signedness and at least the same width.
    /// C99: §6.3.1.3p1, p. 43; PDF p. 55.
    fn without_value_casts(&self, e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
        let mut e = Self::without_parentheses(e);
        while let E::Cast {
            operand_expression, ..
        } = e.kind
        {
            let inner = Self::without_parentheses(operand_expression);
            match (
                self.integer_type(self.expression_info(e).ty),
                self.integer_type(self.expression_info(inner).ty),
            ) {
                | (Some((to, to_signed)), Some((from, from_signed)))
                    if to >= from && to_signed == from_signed =>
                    e = inner,
                | _ => break,
            }
        }
        e
    }

    /// A conversion keeps a value nonnegative if the type is wider than an
    /// unsigned source, or holds a nonnegative signed one; a mask that fits
    /// moves through a narrowing one. A folded value converts as a constant.
    /// C99: §6.3.1.3p1-3, p. 43; PDF p. 55.
    fn cast_sign(&self, ty: TypeId, operand: &'tu Expression<'tu>) -> FoldedSign {
        let source = self.expression_info(operand);
        let folded = self.folded_sign(operand);
        let Some((to, _)) = self.integer_type(ty) else {
            return FoldedSign::UNKNOWN;
        };
        let Some((from, signed)) = self.integer_type(source.ty) else {
            // `FIX_TRUNC_EXPR` truncates toward zero.
            // C99: §6.3.1.4p1, p. 43; PDF p. 55.
            let floating = matches!(
                self.types.nodes[self.types.non_atomic(source.ty).index],
                TypeKind::Scalar(scalar) if scalar.floating()
            );
            return FoldedSign::proved(floating && folded.nonnegative);
        };
        let from = source.bit_field.unwrap_or(from);
        if let Some(value) = folded.value {
            return self.converted_constant(ty, value);
        }
        if signed {
            if to >= from && folded.nonnegative {
                return FoldedSign::proved(true);
            }
        } else if to > from {
            return FoldedSign::proved(true);
        }
        FoldedSign::proved(
            self.positive_mask(operand)
                .is_some_and(|mask| to >= 128 || mask < 1i128 << (to - 1)),
        )
    }

    /// GCC folds `abs` and knows the results of the bit-counting builtins.
    /// GNU extension: GCC manual, "Other Builtins".
    fn call_cannot_be_negative(&self, function: &'tu Expression<'tu>) -> bool {
        let E::Identifier(name) = Self::without_parentheses(function).kind else {
            return false;
        };
        let name = self.context.string_cache.at(name.name);
        matches!(name, "abs" | "labs" | "llabs" | "imaxabs")
            || name.strip_prefix("__builtin_").is_some_and(|builtin| {
                matches!(
                    builtin,
                    "abs"
                        | "labs"
                        | "llabs"
                        | "imaxabs"
                        | "ffs"
                        | "ffsl"
                        | "ffsll"
                        | "clz"
                        | "clzl"
                        | "clzll"
                        | "clrsb"
                        | "clrsbl"
                        | "clrsbll"
                        | "popcount"
                        | "popcountl"
                        | "popcountll"
                        | "parity"
                        | "parityl"
                        | "parityll"
                )
            })
    }

    /// The comparison's words with both operand types as each compiler spells
    /// them: GCC drops their qualifiers.
    fn sign_compare_wording(
        &mut self,
        left: TypeId,
        right: TypeId,
    ) -> Option<crate::util::string_cache::StringCacheId> {
        let gcc = self.context.configuration.diagnostic_format() == DiagnosticFormat::Gcc;
        let (left, right) = if gcc {
            (
                self.types.non_atomic(left).unqualified(),
                self.types.non_atomic(right).unqualified(),
            )
        } else {
            (left, right)
        };
        let left = self.type_spelling(left, gcc)?;
        let right = self.type_spelling(right, gcc)?;
        let text = if gcc {
            format_in!(
                self.scratch,
                "comparison of integer expressions of different signedness: '{left}' and '{right}'"
            )
        } else {
            format_in!(
                self.scratch,
                "comparison of integers of different signs: '{left}' and '{right}'"
            )
        };
        Some(self.context.string_cache.intern(text))
    }
}

/// What folding says of an expression's sign: its value, if it folds to one,
/// and whether the proof knows it is not negative.
#[derive(Clone, Copy)]
struct FoldedSign {
    value:       Option<i128>,
    nonnegative: bool,
}

impl FoldedSign {
    const UNKNOWN: Self = Self::proved(false);

    const fn constant(value: i128) -> Self {
        Self {
            value:       Some(value),
            nonnegative: value >= 0,
        }
    }

    const fn proved(nonnegative: bool) -> Self {
        Self {
            value: None,
            nonnegative,
        }
    }
}

/// One comparison [`Analyzer::check_sign_compare`] found to convert a signed
/// operand; `bits` is the width of the type it compares in.
#[derive(Clone, Copy)]
struct Comparison<'tu> {
    operator: B,
    left:     ExpressionInfo<'tu>,
    right:    ExpressionInfo<'tu>,
    signed:   ExpressionInfo<'tu>,
    unsigned: ExpressionInfo<'tu>,
    bits:     u32,
}

/// Clang's `IntRange`: a value fits `width` bits, a sign bit among them unless
/// it is `non_negative`.
#[derive(Clone, Copy)]
pub(super) struct IntRange {
    pub(super) width:        u32,
    pub(super) non_negative: bool,
}

impl IntRange {
    const BOOL: Self = Self {
        width:        1,
        non_negative: true,
    };
    const UNKNOWN: Self = Self {
        width:        64,
        non_negative: false,
    };

    /// `GetValueRange`.
    fn of_value(value: i128, limit: u32) -> Self {
        if value < 0 {
            return Self {
                width:        129 - value.leading_ones(),
                non_negative: false,
            };
        }
        let value = truncated(value, limit);
        Self {
            width:        128 - value.leading_zeros(),
            non_negative: true,
        }
    }

    const fn value_bits(self) -> u32 {
        if self.non_negative {
            self.width
        } else {
            self.width.saturating_sub(1)
        }
    }

    fn join(left: Self, right: Self) -> Self {
        let non_negative = left.non_negative && right.non_negative;
        Self {
            width: left.value_bits().max(right.value_bits()) + u32::from(!non_negative),
            non_negative,
        }
    }

    /// Clang's `IntRange::sum`.
    fn sum(left: Self, right: Self) -> Self {
        let non_negative = left.non_negative && right.non_negative;
        Self {
            width: left
                .value_bits()
                .max(right.value_bits())
                .saturating_add(1 + u32::from(!non_negative)),
            non_negative,
        }
    }

    /// Clang's `IntRange::difference`.
    fn difference(left: Self, right: Self) -> Self {
        let widen = !left.non_negative || !right.non_negative;
        let non_negative = left.non_negative && right.width == 0;
        Self {
            width: left
                .value_bits()
                .max(right.value_bits())
                .saturating_add(u32::from(widen) + u32::from(!non_negative)),
            non_negative,
        }
    }

    /// Clang's `IntRange::product`.
    fn product(left: Self, right: Self) -> Self {
        let widen = !left.non_negative && !right.non_negative;
        let non_negative = left.non_negative && right.non_negative;
        Self {
            width: left
                .value_bits()
                .saturating_add(right.value_bits())
                .saturating_add(u32::from(widen) + u32::from(!non_negative)),
            non_negative,
        }
    }

    fn bit_and(left: Self, right: Self) -> Self {
        let mut width = left.width.max(right.width);
        if left.non_negative {
            width = width.min(left.width);
        }
        if right.non_negative {
            width = width.min(right.width);
        }
        Self {
            width,
            non_negative: left.non_negative || right.non_negative,
        }
    }

    fn rem(left: Self, right: Self) -> Self {
        Self {
            width:        left.value_bits().min(right.value_bits()) + u32::from(!left.non_negative),
            non_negative: left.non_negative,
        }
    }

    /// Drops `amount` low bits, as a right shift or a division does.
    fn narrow_by(&mut self, amount: i128) {
        self.width = u32::try_from(amount)
            .ok()
            .filter(|&amount| amount < self.width)
            .map_or(u32::from(!self.non_negative), |amount| self.width - amount);
    }

    /// Clang's `PromotedRange::compare`: `value`, already in the comparison's
    /// unsigned type of `bits`, against this range converted to that type.
    fn compare(self, value: u128, bits: u32) -> ComparedValue {
        let top = truncated(-1, bits);
        let (minimum, maximum) = if self.width == 0 {
            (0, 0)
        } else if self.non_negative {
            (
                0,
                if self.width >= bits {
                    top
                } else {
                    truncated(-1, self.width)
                },
            )
        } else if self.width > bits || self.width > MAX_MODELED_BITS {
            (0, top)
        } else {
            let half = 1u128 << (self.width - 1);
            (half.wrapping_neg() & top, half - 1)
        };
        let (below, above, in_range) = if minimum > maximum {
            // The range wraps around through the type's largest value.
            if value == 0 {
                (true, false, true)
            } else if value == top {
                (false, true, true)
            } else if value >= minimum || value <= maximum {
                (false, false, true)
            } else {
                return ComparedValue::NOT_EQUAL;
            }
        } else if value < minimum {
            return ComparedValue::LESS;
        } else if value > maximum {
            return ComparedValue::GREATER;
        } else {
            (value == minimum, value == maximum, true)
        };
        ComparedValue {
            less: false,
            below,
            greater: false,
            above,
            equal: below && above,
            not_equal: false,
            in_range,
        }
    }
}

/// What always holds of a constant against a range, as flags: Clang's
/// `PromotedRange::ComparisonResult`.
#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Clang's own flags, each an independent fact."
)]
struct ComparedValue {
    /// Below every value of the range.
    less:      bool,
    /// At most every value.
    below:     bool,
    /// Above every value.
    greater:   bool,
    /// At least every value.
    above:     bool,
    equal:     bool,
    not_equal: bool,
    in_range:  bool,
}

impl ComparedValue {
    const GREATER: Self = Self {
        less:      false,
        below:     false,
        greater:   true,
        above:     true,
        equal:     false,
        not_equal: true,
        in_range:  false,
    };
    const LESS: Self = Self {
        less:      true,
        below:     true,
        greater:   false,
        above:     false,
        equal:     false,
        not_equal: true,
        in_range:  false,
    };
    const NOT_EQUAL: Self = Self {
        less:      false,
        below:     false,
        greater:   false,
        above:     false,
        equal:     false,
        not_equal: true,
        in_range:  false,
    };

    /// `PromotedRange::constantValue`: the comparison's result, if these
    /// flags settle it.
    fn constant_result(self, operator: B, constant_on_left: bool) -> Option<bool> {
        let constant_on_right = !constant_on_left;
        let (holds, fails) = match operator {
            | B::Equal => (self.equal, self.not_equal),
            | B::NotEqual => (self.not_equal, self.equal),
            | _ => {
                let less_or_at_least =
                    matches!(operator, B::LessThan | B::GreaterThanOrEqual) != constant_on_right;
                let (holds, fails) = if less_or_at_least {
                    (self.less, self.above)
                } else {
                    (self.greater, self.below)
                };
                if matches!(operator, B::GreaterThanOrEqual | B::LessThanOrEqual) {
                    (fails, holds)
                } else {
                    (holds, fails)
                }
            },
        };
        if holds {
            Some(true)
        } else if fails {
            Some(false)
        } else {
            None
        }
    }
}

/// The widest comparison whose constants fit the range arithmetic; a wider
/// `_BitInt` has no constant result here.
const MAX_MODELED_BITS: u32 = 128;

/// `value` as an unsigned number of `bits`, at most all of them.
const fn truncated(value: i128, bits: u32) -> u128 {
    if bits >= MAX_MODELED_BITS {
        value.cast_unsigned()
    } else {
        value.cast_unsigned() & ((1 << bits) - 1)
    }
}
