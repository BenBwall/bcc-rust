//! Which `__builtin_constant_p` operands the optimizer may be asked about.
//!
//! The builtin never evaluates its operand (GCC manual: "the argument is
//! not evaluated"), yet a query answered late needs the operand's value as
//! an IR value: lowering computes it into the block of the query, the
//! optimizer answers, and the computation is dead afterwards. That is only
//! the source's meaning when computing the value can be neither observed
//! nor fail, whether it is later removed or stays:
//!
//! ```c
//! __builtin_constant_p (({ while (*p) {} 1; }))   // would run the loop
//! __builtin_constant_p (f (123))                  // would call f
//! __builtin_constant_p (sizeof *(int (*)[++a]) 0) // would increment a
//! ```
//!
//! [`Analyzer::speculatable_query_operand`] accepts an operand by its
//! form, not by what it lacks: straight-line arithmetic over constants,
//! parameters and the unit's own objects, each of a real arithmetic type
//! that is one IR value. Everything else keeps the front end's answer. It is
//! the one predicate: semantic analysis marks a query late by it
//! (`constant_query_answered_late`), and lowering emits an `is_constant`
//! for exactly the marked queries, checking in debug builds that the
//! operand added only instructions that may run speculatively to the
//! current block.
//!
//! GNU extension: GCC manual, "Other Built-in Functions Provided by GCC",
//! `__builtin_constant_p`.

use super::super::{
    Analyzer,
    ArrayBound,
    BindingKind,
    ConstantClass,
    Duration,
    ExpressionType,
    Linkage,
    TypeId,
    TypeKind,
};
use crate::{
    builtins::BuiltinOperation as CommonBuiltin,
    translation_phases::parsing::{
        declaration_syntax::TypeQualifiers,
        syntax::{
            BinaryOperator,
            Expression,
            UnaryOperator,
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Whether lowering the query operand `operand` for its value adds
    /// only instructions that may run where the source runs nothing: no
    /// call (a `pure` or `const` one included, which the unit would then
    /// have to link), no read through a pointer or a subscript, of a
    /// volatile, atomic, thread-local or register object or one with
    /// external linkage, no control flow (`&&`, `||`, `?:`, a
    /// statement expression), no variably modified type whose size
    /// expression would run, no integer division that can trap, nothing
    /// that writes. What remains:
    ///
    /// - an integer constant expression, which lowers to its value;
    /// - a floating constant;
    /// - a parameter, an automatic object or a static object without external
    ///   linkage, or a member of one that is a structure or union, read as one
    ///   value;
    /// - an element of a string literal at a constant index inside it;
    /// - `+ - ~ !`, a cast, and `* + - << >> < > <= >= == != & ^ |` of such
    ///   operands, and `/` and `%` by a constant that is not 0 and, in a signed
    ///   division, not -1, or of floating operands;
    /// - a nested `__builtin_constant_p` answered late itself;
    /// - a comma of two such operands.
    ///
    /// Every subexpression's type is a real arithmetic type of at most 128
    /// bits. Where the floating environment is observable
    /// (`#pragma STDC FENV_ACCESS ON`, `-ftrapping-math`,
    /// `-fsignaling-nans`) only integer types pass, since a floating
    /// operation raises flags the source's unevaluated operand does not;
    /// under `-ftrapv` nothing passes, since arithmetic may then trap.
    /// C99: §6.5.5 paragraph 5, p. 82; PDF p. 94 (division by zero);
    /// §6.6 paragraph 6, p. 95; PDF p. 107 (integer constant expressions);
    /// §7.6.1 paragraph 2, p. 187; PDF p. 199 (`FENV_ACCESS`).
    pub(in crate::translation_phases::semantic_analysis) fn speculatable_query_operand(
        &mut self,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        let configuration = self.context.configuration;
        if configuration.trapv() {
            return false;
        }
        let integers_only = self.context.fenv_access
            || configuration.signaling_nans()
            || !configuration.no_trapping_math()
                && configuration.gives_floating_point(
                    crate::configuration::RelaxedFloatingPoint::NoTrappingMath,
                );
        let scratch = self.scratch;
        let mut work = ArenaVec::new_in(scratch);
        work.push(operand);
        while let Some(expression) = work.pop() {
            let info = self.expression_info(expression);
            if !self.query_value_type(info.ty, integers_only)
                || info.ty.qualifiers.contains(TypeQualifiers::VOLATILE)
            {
                return false;
            }
            // An integer constant expression is not evaluated: lowering
            // emits its value. One that holds a query of its own is.
            if info.ice
                && info.constant == ConstantClass::Arithmetic
                && info.integer.is_some()
                && !info.runtime_query
                && !info.late_query
            {
                continue;
            }
            match expression.kind {
                | ExpressionType::Constant(_) | ExpressionType::Boolean(_) => {},
                // A nested query answered late lowers to an `is_constant`
                // of an operand that passed this predicate when it was
                // marked.
                | ExpressionType::Call { .. }
                    if info.late_query && self.constant_query_call(expression) => {},
                | ExpressionType::Identifier(_) => {
                    let Some(binding) = info.binding else {
                        return false;
                    };
                    if !self.own_object(binding) {
                        return false;
                    }
                },
                | ExpressionType::DirectMember {
                    base_expression, ..
                } =>
                    if !self.own_aggregate(base_expression) {
                        return false;
                    },
                | ExpressionType::Parenthesized { expression: inner }
                | ExpressionType::Unary {
                    operator:
                        UnaryOperator::Extension
                        | UnaryOperator::Plus
                        | UnaryOperator::Minus
                        | UnaryOperator::BitwiseNot
                        | UnaryOperator::LogicalNot,
                    operand_expression: inner,
                }
                | ExpressionType::Cast {
                    operand_expression: inner,
                    ..
                } => work.push(inner),
                // `"hi"[0]`: a read of the literal's own array, in bounds.
                | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    left_expression,
                    right_expression,
                } =>
                    if !self.literal_element(left_expression, right_expression) {
                        return false;
                    },
                | ExpressionType::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } => {
                    let allowed = match operator {
                        | BinaryOperator::Multiplication
                        | BinaryOperator::Addition
                        | BinaryOperator::Subtraction
                        | BinaryOperator::LeftShift
                        | BinaryOperator::RightShift
                        | BinaryOperator::LessThan
                        | BinaryOperator::GreaterThan
                        | BinaryOperator::LessThanOrEqual
                        | BinaryOperator::GreaterThanOrEqual
                        | BinaryOperator::Equal
                        | BinaryOperator::NotEqual
                        | BinaryOperator::BitwiseAnd
                        | BinaryOperator::BitwiseXor
                        | BinaryOperator::BitwiseOr
                        | BinaryOperator::Comma => true,
                        | BinaryOperator::Division | BinaryOperator::Modulo =>
                            match self.integer_type(info.ty) {
                                | None => true,
                                | Some(operation) => self.safe_divisor(right_expression, operation),
                            },
                        | _ => false,
                    };
                    if !allowed {
                        return false;
                    }
                    work.push(left_expression);
                    work.push(right_expression);
                },
                | _ => return false,
            }
        }
        true
    }

    /// Whether `expression` calls `__builtin_constant_p`, whose
    /// [`late_query`](super::super::ExpressionInfo::late_query) mark is its
    /// own answer, not one of a query in its operand.
    /// GNU extension: GCC manual, "Other Builtins", `__builtin_constant_p`.
    pub(in crate::translation_phases::semantic_analysis) fn constant_query_call(
        &self,
        expression: &'tu Expression<'tu>,
    ) -> bool {
        let ExpressionType::Call {
            function_expression,
            ..
        } = expression.kind
        else {
            return false;
        };
        self.expression_info(self.selected_designator(function_expression))
            .binding
            .and_then(|binding| self.bindings[binding].origin.descriptor())
            .is_some_and(|descriptor| descriptor.operation == CommonBuiltin::Constant)
    }

    /// Whether `binding` is an object whose storage this unit certainly
    /// has, so that reading it cannot trap: a parameter, an automatic
    /// object that is no register variable, or a static object without
    /// external linkage, which no other unit can define, replace or leave
    /// undefined, and which is no `weakref` (GCC's other name for a weak
    /// symbol of another unit, whose address may be null). A thread-local
    /// object is reached through its thread's block.
    /// C99: §6.2.2 paragraphs 3 and 6, p. 30; PDF p. 42; §6.2.4, p. 32;
    /// PDF p. 44. GNU extension: GCC manual, "Common Variable Attributes",
    /// `weakref`.
    fn own_object(&mut self, binding: usize) -> bool {
        let data = self.bindings[binding];
        match (data.kind, data.duration) {
            | (BindingKind::Parameter, _) | (BindingKind::Object, Duration::Automatic) =>
                !self.register_variables.contains_key(&binding),
            | (BindingKind::Object, Duration::Static) =>
                data.linkage != Linkage::External && !self.declared_weak(binding),
            | _ => false,
        }
    }

    /// Whether `base` names a structure or union object of this unit's own
    /// ([`Self::own_object`]), or a member of one that is itself a
    /// structure or union, none of them volatile or atomic, so that
    /// reading a member of it cannot trap.
    fn own_aggregate(&mut self, mut base: &'tu Expression<'tu>) -> bool {
        loop {
            let info = self.expression_info(base);
            if info.ty.qualifiers.contains(TypeQualifiers::VOLATILE)
                || !matches!(self.types.nodes[info.ty.index], TypeKind::Tag(_))
            {
                return false;
            }
            match base.kind {
                | ExpressionType::Parenthesized { expression: inner }
                | ExpressionType::DirectMember {
                    base_expression: inner,
                    ..
                } => base = inner,
                | ExpressionType::Identifier(_) =>
                    return info.binding.is_some_and(|binding| self.own_object(binding)),
                | _ => return false,
            }
        }
    }

    /// Whether `array[index]` reads an element of a string literal at a
    /// constant index inside it, the terminator included: a load from a
    /// constant object this unit defines, which cannot trap.
    /// C99: §6.4.5 paragraph 5, p. 63; PDF p. 75.
    fn literal_element(
        &self,
        mut array: &'tu Expression<'tu>,
        index: &'tu Expression<'tu>,
    ) -> bool {
        while let ExpressionType::Parenthesized { expression: inner } = array.kind {
            array = inner;
        }
        let ExpressionType::StringLiteral(_) = array.kind else {
            return false;
        };
        let TypeKind::Array(_, ArrayBound::Constant(length)) =
            self.types.nodes[self.expression_info(array).ty.index]
        else {
            return false;
        };
        let index = self.expression_info(index);
        index.ice
            && index.constant == ConstantClass::Arithmetic
            && index
                .integer
                .and_then(crate::translation_phases::semantic_analysis::Integer::to_u64)
                .is_some_and(|index| index < length)
    }

    /// Whether a value of type `ty` is one IR integer or floating value
    /// whose arithmetic is instructions: a real arithmetic type of at most
    /// 128 bits, and an integer one if `integers_only`. Among the floating
    /// types only those of the binary32, binary64 and x87 classes pass; the
    /// 16-bit formats carry excess precision and `_Float128` is computed by
    /// the support library. An atomic type is neither.
    fn query_value_type(&self, ty: TypeId, integers_only: bool) -> bool {
        if !self.real(ty) || (integers_only && self.integer_type(ty).is_none()) {
            return false;
        }
        match self.types.nodes[ty.index] {
            | TypeKind::BitInt { width, .. } => width <= 128,
            // Classes 1 to 3 of `Scalar::floating_rank`, four ranks each.
            | TypeKind::Scalar(scalar) if scalar.floating() =>
                (4..16).contains(&scalar.floating_rank(3)),
            | _ => true,
        }
    }

    /// Whether `divisor` is an integer constant that, converted to the
    /// division's type of `bits` bits and signedness `signed`, is not 0 and,
    /// for a signed division, not -1, so that dividing by it cannot trap
    /// whatever the dividend is: `INT_MIN / -1` overflows, and an unsigned
    /// division never does. Lowering checks the `sdiv`, `srem`, `udiv` or
    /// `urem` it emits by the same rule.
    /// C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57 (the division's
    /// type); §6.5.5 paragraphs 5-6, p. 82; PDF p. 94.
    fn safe_divisor(&self, divisor: &'tu Expression<'tu>, (bits, signed): (u32, bool)) -> bool {
        let info = self.expression_info(divisor);
        if !info.ice || info.constant != ConstantClass::Arithmetic || !(1..=128).contains(&bits) {
            return false;
        }
        let Some(value) = info.integer else {
            return false;
        };
        let mask = u128::MAX >> (128 - bits);
        let pattern = value.value.cast_unsigned() & mask;
        pattern != 0 && !(signed && pattern == mask)
    }
}
