//! Two questions GCC asks of an expression with no side effect: whether
//! folding takes two operands for one (`operand_equal_p`), which turns
//! `c ? e : e` into `(c, e)`, and whether evaluating it for nothing leaves
//! a statement, which only reading memory into a temporary does:
//!
//! ```c
//! (void)(c ? 0.0 : 0.0);    /* `c` alone: one operand, the other folded  */
//! (void)(c ? 0.0 : -0.0);   /* `if (c) ; else ;`: the zeros differ       */
//! (void)-y;                 /* nothing: `y` is a register's value        */
//! (void)-s;                 /* `_1 = s;`: a static object is in memory   */
//! ```
//!
//! GCC: `operand_compare::operand_equal_p` and `fold_ternary_loc` in
//! `fold-const.cc`; `gimplify_expr` and `gimplify_compound_lval` in
//! `gimplify.cc`; `is_gimple_val` and `is_gimple_min_invariant` in
//! `gimple-expr.cc`.
//! C99: §6.5.15, pp. 90-91; PDF pp. 102-103; §6.8.3p2, p. 132; PDF p. 144.

use crate::{
    float_parsing::LongDouble,
    translation_phases::{
        parsing::syntax::Expression,
        preprocessing::StringTokenType,
        semantic_analysis::{
            Analyzer,
            ConstantClass,
            ExpressionInfo,
            ExpressionType as E,
            Scalar,
            TagKind,
            TypeId,
            TypeKind,
            UnaryOperator,
            constants::Floating,
            reachability::B,
            unused::GccLocation,
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Whether GCC's folding takes `a` and `b`, the operands of a
    /// conditional expression of type `ty` that have no side effect, for
    /// one: constants of one value in `ty`, a floating one bit for bit, so
    /// that `0.0` and `-0.0` differ and a NaN equals only itself; one
    /// string; names of one object or function; and the same operation on
    /// such operands, a commutative one in either order.
    pub(super) fn gcc_operands_equal(
        &self,
        a: &'tu Expression<'tu>,
        b: &'tu Expression<'tu>,
        ty: TypeId,
    ) -> bool {
        let (a, b) = (Self::without_parentheses(a), Self::without_parentheses(b));
        if let Some(equal) = self.gcc_constants_equal(a, b, ty) {
            return equal;
        }
        if self.computes_more(a, true) || self.computes_more(b, true) {
            return false;
        }
        // Operands below the arms keep their own types.
        let same = |a: &'tu Expression<'tu>, b: &'tu Expression<'tu>| {
            self.gcc_operands_equal(a, b, self.expression_info(a).ty)
        };
        match (a.kind, b.kind) {
            | (E::Identifier(_), E::Identifier(_)) => {
                let binding = self.expression_info(a).binding;
                binding.is_some() && binding == self.expression_info(b).binding
            },
            | (E::StringLiteral(a), E::StringLiteral(b)) => self.gcc_strings_equal(a, b),
            | (
                E::Unary {
                    operator: operator_a,
                    operand_expression: operand_a,
                },
                E::Unary {
                    operator: operator_b,
                    operand_expression: operand_b,
                },
            ) => operator_a == operator_b && same(operand_a, operand_b),
            | (
                E::Binary {
                    operator: operator_a,
                    left_expression: left_a,
                    right_expression: right_a,
                },
                E::Binary {
                    operator: operator_b,
                    left_expression: left_b,
                    right_expression: right_b,
                },
            ) if operator_a == operator_b
                && !Self::is_assignment(operator_a)
                && !matches!(operator_a, B::Comma | B::LogicalAnd | B::LogicalOr) =>
                (same(left_a, left_b) && same(right_a, right_b))
                    || (commutative(operator_a) && same(left_a, right_b) && same(right_a, left_b)),
            | (
                E::DirectMember {
                    base_expression: base_a,
                    member: member_a,
                },
                E::DirectMember {
                    base_expression: base_b,
                    member: member_b,
                },
            )
            | (
                E::IndirectMember {
                    base_expression: base_a,
                    member: member_a,
                },
                E::IndirectMember {
                    base_expression: base_b,
                    member: member_b,
                },
            ) => member_a.name == member_b.name && same(base_a, base_b),
            | (
                E::Cast {
                    operand_expression: operand_a,
                    ..
                },
                E::Cast {
                    operand_expression: operand_b,
                    ..
                },
            ) =>
                self.expression_info(a).ty.index == self.expression_info(b).ty.index
                    && same(operand_a, operand_b),
            | (E::Conditional(a), E::Conditional(b)) =>
                same(a.condition_expression, b.condition_expression)
                    && same(a.then_expression, b.then_expression)
                    && same(a.else_expression, b.else_expression),
            | _ => false,
        }
    }

    /// [`Self::gcc_operands_equal`] of `a` and `b` if either is an
    /// arithmetic or null pointer constant.
    fn gcc_constants_equal(
        &self,
        a: &'tu Expression<'tu>,
        b: &'tu Expression<'tu>,
        ty: TypeId,
    ) -> Option<bool> {
        let (a, b) = (self.expression_info(a), self.expression_info(b));
        let constant = |info: &ExpressionInfo<'tu>| {
            !info.runtime_query
                && (info.integer.is_some()
                    || info.floating().is_some()
                    || info.binary128().is_some())
        };
        match (constant(&a), constant(&b)) {
            | (false, false) => return None,
            | (true, true) => {},
            | _ => return Some(false),
        }
        if let (Some(a), Some(b)) = (a.binary128(), b.binary128()) {
            return Some(a == b);
        }
        if a.binary128().is_some() || b.binary128().is_some() {
            return Some(false);
        }
        let floating = match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(scalar) => scalar.floating(),
            | _ => false,
        };
        if floating {
            let value = |info: &ExpressionInfo<'tu>| {
                info.floating().or_else(|| {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "GCC converts an integer arm to the floating type"
                    )]
                    let value = info.integer?.to_i128()? as f64;
                    Some(Floating::real(LongDouble::from_double(value)))
                })
            };
            return Some(match (value(&a), value(&b)) {
                | (Some(a), Some(b)) => identical(a.real, b.real) && identical(a.imag, b.imag),
                | _ => false,
            });
        }
        let (Some(a), Some(b)) = (a.integer, b.integer) else {
            return Some(false);
        };
        Some(match self.integer_type(ty) {
            | Some((bits, signed)) if bits <= 128 => a.cast(bits, signed) == b.cast(bits, signed),
            | _ => a.to_i128().is_some() && a.to_i128() == b.to_i128(),
        })
    }

    /// Whether `e` is a call of a builtin GCC folds to an arithmetic
    /// constant, with arguments that have no side effect, or a sign or a
    /// conversion of one, which folding makes a constant too.
    pub(super) fn gcc_constant_call(&self, e: &'tu Expression<'tu>) -> bool {
        let info = self.expression_info(e);
        if info.runtime_query
            || !(info.integer.is_some() || info.floating().is_some() || info.binary128().is_some())
        {
            return false;
        }
        let mut e = e;
        loop {
            e = match Self::without_parentheses(e).kind {
                | E::Unary {
                    operator: UnaryOperator::Plus | UnaryOperator::Minus,
                    operand_expression,
                }
                | E::Cast {
                    operand_expression, ..
                } => operand_expression,
                | E::Call { arguments, .. } =>
                    return arguments
                        .iter()
                        .all(|&argument| !self.computes_more(argument, true)),
                | _ => return false,
            };
        }
    }

    /// Whether two string literals hold the same units of one kind.
    fn gcc_strings_equal(&self, a: StringTokenType, b: StringTokenType) -> bool {
        let (a, b) = match (a, b) {
            | (StringTokenType::String(a), StringTokenType::String(b))
            | (StringTokenType::WideString(a), StringTokenType::WideString(b)) => (a, b),
            | (
                StringTokenType::EncodedString(a, encoding_a),
                StringTokenType::EncodedString(b, encoding_b),
            ) if encoding_a == encoding_b => (a, b),
            | _ => return false,
        };
        self.context.literal_units(a) == self.context.literal_units(b)
    }

    /// Whether evaluating `e`, which has no side effect, for nothing leaves
    /// a statement, and the place of the last one if it is not `e`'s.
    /// GCC drops a name, a conversion between scalar types of one kind and
    /// the operation itself, but first computes each operand of an
    /// operation, and each pointer or index a reference reads, into a
    /// temporary unless it is a value already ([`Self::gcc_value`]): a read
    /// of memory is a statement. Each statement takes the place of the
    /// nearest expression around it that GCC gimplifies on its own and
    /// that has one: not a name, nor what it strips from `e`.
    pub(super) fn gcc_discarded_statement(&self, e: &'tu Expression<'tu>) -> Discarded {
        let mut e = e;
        loop {
            e = Self::without_parentheses(e);
            e = match e.kind {
                | E::Cast {
                    operand_expression, ..
                } if self.gcc_converts_in_place(e, operand_expression) => operand_expression,
                | E::Unary {
                    operator: UnaryOperator::Plus | UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                // A function a pointer designates is the pointer again.
                | E::Unary {
                    operator: UnaryOperator::Indirection,
                    operand_expression,
                } if self.gcc_designates_function(e) => operand_expression,
                | E::Cast {
                    operand_expression, ..
                }
                | E::Unary {
                    operator:
                        UnaryOperator::Minus | UnaryOperator::BitwiseNot | UnaryOperator::LogicalNot,
                    operand_expression,
                } => return self.gcc_operand_statement(operand_expression),
                | E::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } if !Self::is_assignment(operator)
                    && !matches!(
                        operator,
                        B::Comma | B::LogicalAnd | B::LogicalOr | B::Subscript
                    ) =>
                    return self
                        .gcc_operand_statement(right_expression)
                        .or_else(|| self.gcc_operand_statement(left_expression)),
                // An address is computed on its own.
                | E::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } =>
                    return match self.gcc_reference_statement(operand_expression) {
                        | Discarded::Nothing => Discarded::Nothing,
                        | _ => Discarded::at(self.gcc_location(operand_expression)),
                    },
                | _ => return self.gcc_reference_statement(e),
            };
        }
    }

    /// [`Self::gcc_discarded_statement`] of `e` computed into a temporary:
    /// none if it is a value, else at its own place if it has one.
    fn gcc_operand_statement(&self, e: &'tu Expression<'tu>) -> Discarded {
        if self.gcc_value(e) {
            Discarded::Nothing
        } else {
            Discarded::at(self.gcc_location(e))
        }
    }

    /// Whether GCC reads a pointer or an index from memory, or computes one,
    /// to find the object the reference `e` designates, and the place of
    /// the last statement doing it if it is not `e`'s.
    fn gcc_reference_statement(&self, e: &'tu Expression<'tu>) -> Discarded {
        let e = Self::without_parentheses(e);
        match e.kind {
            | E::DirectMember {
                base_expression, ..
            }
            | E::Unary {
                operator: UnaryOperator::Real | UnaryOperator::Imag,
                operand_expression: base_expression,
            } => self.gcc_reference_statement(base_expression),
            // The pointer is read where the member is.
            | E::IndirectMember {
                base_expression, ..
            } if !self.gcc_value(base_expression) => Discarded::at(self.gcc_location(e)),
            | E::Unary {
                operator: UnaryOperator::Indirection,
                operand_expression,
            } => self.gcc_pointer_statement(operand_expression),
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                right_expression,
            } => {
                let (base, index) = if self.is_array(right_expression) {
                    (right_expression, left_expression)
                } else {
                    (left_expression, right_expression)
                };
                if self.is_array(base) {
                    self.gcc_operand_statement(index)
                        .or_else(|| self.gcc_reference_statement(base))
                } else if self.expression_info(index).integer.is_some() {
                    // A pointer plus a constant is a reference through it.
                    self.gcc_operand_statement(base)
                } else {
                    Discarded::Around
                }
            },
            | _ => Discarded::Nothing,
        }
    }

    /// [`Self::gcc_reference_statement`] of the object the pointer `e`
    /// points to: a pointer plus a constant is a reference through it.
    fn gcc_pointer_statement(&self, e: &'tu Expression<'tu>) -> Discarded {
        let e = Self::without_parentheses(e);
        match e.kind {
            | E::Binary {
                operator: B::Addition | B::Subtraction,
                left_expression,
                right_expression,
            } if self.expression_info(right_expression).integer.is_some() =>
                self.gcc_operand_statement(left_expression),
            | _ => self.gcc_operand_statement(e),
        }
    }

    /// Whether `e` has an array type, which designates the array.
    fn is_array(&self, e: &'tu Expression<'tu>) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(self.expression_info(e).ty).index],
            TypeKind::Array(..)
        )
    }

    /// Whether `e` designates a function.
    fn gcc_designates_function(&self, e: &'tu Expression<'tu>) -> bool {
        matches!(
            self.types.nodes[self.expression_info(e).ty.index],
            TypeKind::Function { .. }
        )
    }

    /// Whether GCC takes the operand `e` as it is, with no statement to
    /// compute it (`is_gimple_val`): a constant, the value of an object in a
    /// register, or an address that does not change.
    fn gcc_value(&self, e: &'tu Expression<'tu>) -> bool {
        let e = Self::without_parentheses(e);
        let info = self.expression_info(e);
        if (info.integer.is_some() || info.floating().is_some() || info.binary128().is_some())
            && !info.runtime_query
        {
            return true;
        }
        match e.kind {
            | E::Identifier(_) => !self.gcc_in_memory(e),
            | E::StringLiteral(_) => true,
            | E::Unary {
                operator: UnaryOperator::AddressOf,
                operand_expression,
            } =>
                info.constant == ConstantClass::Address || self.gcc_fixed_place(operand_expression),
            | _ => false,
        }
    }

    /// Whether the reference `e` designates an object of the function, or
    /// a member or a constant element of one, whose address does not change
    /// (`is_gimple_min_invariant`).
    fn gcc_fixed_place(&self, e: &'tu Expression<'tu>) -> bool {
        let e = Self::without_parentheses(e);
        match e.kind {
            | E::Identifier(_) => self.expression_info(e).binding.is_some(),
            | E::DirectMember {
                base_expression, ..
            } => self.gcc_fixed_place(base_expression),
            | E::Binary {
                operator: B::Subscript,
                left_expression,
                right_expression,
            } =>
                self.expression_info(right_expression).integer.is_some()
                    && self.is_array(left_expression)
                    && self.gcc_fixed_place(left_expression),
            | _ => false,
        }
    }

    /// Whether the cast `e` of `operand` is a conversion GCC strips from an
    /// expression evaluated for nothing (`NOP_EXPR`): to `void`, or between
    /// integer and pointer types, or between floating types, but not to
    /// `_Bool`, which compares, nor between integer and floating types.
    fn gcc_converts_in_place(
        &self,
        e: &'tu Expression<'tu>,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        #[derive(PartialEq)]
        enum Kind {
            Integer,
            Floating,
            Other,
        }
        let kind = |ty: TypeId| match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(scalar) if scalar.complex() => Kind::Other,
            | TypeKind::Scalar(scalar) if scalar.floating() => Kind::Floating,
            | TypeKind::Scalar(Scalar::Bool) => Kind::Other,
            | TypeKind::Scalar(_) | TypeKind::BitInt { .. } | TypeKind::Pointer(_) => Kind::Integer,
            | TypeKind::Tag(tag) if self.types.tags[tag].kind == TagKind::Enum => Kind::Integer,
            | _ => Kind::Other,
        };
        if self.is_void_or_unknown(e) {
            return true;
        }
        let (to, from) = (
            kind(self.expression_info(e).ty),
            kind(self.expression_info(operand).ty),
        );
        to != Kind::Other && to == from
    }
}

/// What evaluating an expression for nothing leaves
/// ([`Analyzer::gcc_discarded_statement`]).
#[derive(Clone, Copy)]
pub(super) enum Discarded {
    /// No statement.
    Nothing,
    /// A statement at the place of the expression around it.
    Around,
    /// A statement at its own place.
    At(GccLocation),
}

impl Discarded {
    /// A statement at `location`, or around it without one.
    fn at(location: Option<GccLocation>) -> Self {
        location.map_or(Self::Around, Self::At)
    }

    fn or_else(self, other: impl FnOnce() -> Self) -> Self {
        match self {
            | Self::Nothing => other(),
            | left => left,
        }
    }
}

/// Whether two floating values are one bit for bit (`real_identical`).
fn identical(a: LongDouble, b: LongDouble) -> bool {
    match (a.x87_parts(), b.x87_parts()) {
        | (Some(a), Some(b)) => a == b,
        | _ => a.value == b.value,
    }
}

/// Whether `left operator right` is `right operator left`.
const fn commutative(operator: B) -> bool {
    matches!(
        operator,
        B::Addition
            | B::Multiplication
            | B::BitwiseAnd
            | B::BitwiseOr
            | B::BitwiseXor
            | B::Equal
            | B::NotEqual
    )
}
