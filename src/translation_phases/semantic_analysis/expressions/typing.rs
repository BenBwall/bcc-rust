//! Phase-7 operator types, value conversions and expression-result storage.
//! The entry file reduces expressions after their children; these methods check
//! individual operators without traversing child syntax recursively. Statement
//! control flow and initializer subobjects are checked by their own analyzers.
//! C99: §6.3, pp. 42-48; PDF pp. 54-60;
//! §6.5, pp. 67-94; PDF pp. 79-106.

use std::num::NonZeroU8;

use super::{
    ConstantClass,
    ConstantFolding,
    Conversion,
    ConversionKind,
    ExpressionInfo,
    ValueCategory,
};
use crate::{
    configuration::CStandard,
    diagnostics::format_in,
    translation_phases::{
        parsing::{
            declaration_syntax::TypeQualifiers,
            syntax::{
                BinaryOperator,
                ConditionalExpression,
                Constant,
                Expression,
                ExpressionSlot,
                ExpressionType,
                Identifier,
                SelectionHeader,
                UnaryOperator,
            },
        },
        preprocessing::{
            FloatTokenType,
            LiteralEncoding,
            LiteralUnit,
            StringTokenType,
        },
        semantic_analysis::{
            Analyzer,
            BindingKind,
            ClErrorCode,
            Duration,
            Linkage,
            SemanticErrorKind,
            Work,
            compiler_wording::VoidUse,
            integer::Integer,
            scopes::Namespace,
            types::{
                Scalar,
                TagKind,
                TypeId,
                TypeKind,
            },
        },
    },
    util::{
        arena_list::ArenaList,
        bump::ArenaVec,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// C99: §6.5.3.1-§6.5.3.3, pp. 78-80; PDF pp. 90-92;
    /// postfix increments §6.5.2.4, p. 75; PDF p. 87.
    /// C99: §6.5.3.3 paragraph 5, p. 79; PDF p. 91 (`!` records only the
    /// operand's lvalue conversion or decay).
    pub(super) fn type_unary(
        &mut self,
        e: &'tu Expression<'tu>,
        op: UnaryOperator,
        operand: ExpressionInfo<'tu>,
    ) -> ExpressionInfo<'tu> {
        use UnaryOperator as U;
        if self.types.unanalyzed(operand.ty) {
            let ty = self.types.recovery_type(&[operand.ty]);
            return Self::expression_result(e, ty);
        }
        if op == U::Extension {
            return ExpressionInfo {
                expression: e,
                ..operand
            };
        }
        if op == U::AddressOf {
            let operand = self.resolve_function_value(operand, None);
            self.retain_subobject_extent(
                e,
                operand.expression,
                crate::translation_phases::semantic_analysis::object_sizes::Formation::Address,
            );
            // Anything may write a parameter through its address.
            self.note_parameter_write(operand.binding);
            self.note_nonnull_change(e);
            // A lane of a vector rvalue, or for Clang of an atomic vector,
            // is a value ("cannot take the address of an rvalue").
            if operand.vector_element() && operand.category == ValueCategory::Rvalue {
                return self.invalid_expression(e, SemanticErrorKind::InvalidAddressOperand);
            }
            // GCC lets a vector element's address be taken; Clang does
            // not ("address of vector element requested").
            if operand.vector_element()
                && self.context.configuration.compiler_identity().rules()
                    != crate::configuration::RuleSet::Gcc
            {
                return self.vector_error(e);
            }
            let indirect = matches!(
                operand.expression.kind,
                ExpressionType::Unary {
                    operator: U::Indirection,
                    ..
                } | ExpressionType::Binary {
                    operator: BinaryOperator::Subscript,
                    ..
                }
            );
            if operand.bit_field.is_some()
                || operand.register
                || (!indirect
                    && !matches!(
                        operand.category,
                        ValueCategory::Lvalue
                            | ValueCategory::ModifiableLvalue
                            | ValueCategory::FunctionDesignator
                    ))
            {
                return self.invalid_expression(e, SemanticErrorKind::InvalidAddressOperand);
            }
            self.note_gcc_addressable(operand.expression);
            let ty = self.types.intern(TypeKind::Pointer(operand.ty));
            let mut info = Self::expression_result(e, ty);
            info.reverse_storage = self.address_storage_order(e, operand);
            info.binding = operand
                .binding
                .filter(|&binding| self.bindings[binding].kind == BindingKind::Function);
            if operand.static_address {
                info.constant = ConstantClass::Address;
                info.integer = self
                    .integer_address(operand.expression)
                    .map(|value| Integer::int(value).cast(64, false));
            }
            return info;
        }
        // GNU: bcc refuses to step a hardbool object, which GCC 14 does on
        // its pattern (`HardboolFault::Update`).
        if matches!(
            op,
            U::PreIncrement | U::PreDecrement | U::PostIncrement | U::PostDecrement
        ) && self.types.hardbool(operand.ty).is_some()
        {
            return self.invalid_expression(
                e,
                SemanticErrorKind::Hardbool(super::super::errors::HardboolFault::Update),
            );
        }
        let ty = self.converted(operand);
        if let Some((element, _, _)) = self.vector(ty) {
            if matches!(op, U::Plus | U::Minus)
                || (op == U::BitwiseNot && self.integer_type(element).is_some())
            {
                // GCC's opaque comparison mask stays opaque.
                let mut result = Self::expression_result(e, ty);
                result.vector_role = operand.vector_role;
                return result;
            }
            // GCC steps every lane of a vector lvalue; Clang refuses.
            // GNU extension: GCC manual, "Vector Extensions".
            if matches!(
                op,
                U::PreIncrement | U::PreDecrement | U::PostIncrement | U::PostDecrement
            ) && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc
                && operand.category == ValueCategory::ModifiableLvalue
                && (!matches!(self.types.nodes[operand.ty.index], TypeKind::Atomic(_))
                    || self.gcc_steps_atomic_vector(element, operand))
            {
                self.note_parameter_write(operand.binding);
                return Self::expression_result(e, ty);
            }
            return self.vector_error(e);
        }
        if op == U::Indirection {
            let Some(target) = self.pointer_target(ty) else {
                // `cl`'s error C2100 names an arithmetic operand's type.
                // Microsoft Learn: "Compiler Error C2100".
                if !e.recovered
                    && self.context.configuration.msvc_wording()
                    && self.arithmetic(ty)
                    && let Some(spelled) = self.msvc_type_spelling(ty)
                {
                    let words = format_in!(
                        self.scratch,
                        "you cannot dereference an operand of type '{spelled}'"
                    );
                    let site = e.operator_source_vectors.unwrap_or(e.source_vectors);
                    self.cl_error(ClErrorCode::Indirection, site, words, None);
                    return Self::expression_result(e, self.types.unknown());
                }
                return self.invalid_expression(e, SemanticErrorKind::InvalidUnaryOperand);
            };
            if self.void_type(target) && !self.indirection_cancelled(e) {
                self.pointer_diagnostic(
                    crate::configuration::DiagnosticGroup::VoidPtrDereference,
                    e.operator_source_vectors.unwrap_or(e.source_vectors),
                );
            }
            let mut info = Self::expression_result(e, target);
            info.category = if matches!(self.types.nodes[target.index], TypeKind::Function { .. }) {
                ValueCategory::FunctionDesignator
            } else {
                self.object_category(target)
            };
            info.static_address = self.address_value(operand);
            info.reverse_storage = self.indirection_storage_order(e, operand, target);
            return info;
        }
        if matches!(
            op,
            U::PreIncrement | U::PreDecrement | U::PostIncrement | U::PostDecrement
        ) {
            if operand.category != ValueCategory::ModifiableLvalue
                && !self.tcc_writes_read_only(e, &operand)
            {
                return self.invalid_expression(e, SemanticErrorKind::ExpectedModifiableLvalue);
            }
            self.note_parameter_write(operand.binding);
            let complex = matches!(
                self.types.nodes[self.types.non_atomic(ty).index],
                TypeKind::Scalar(s) if s.complex()
            );
            if !(self.real(ty)
                || complex
                || self
                    .pointer_target(ty)
                    .is_some_and(|t| self.pointer_arithmetic_target(t)))
            {
                return self.invalid_expression(e, SemanticErrorKind::InvalidUnaryOperand);
            }
            if complex {
                self.report_complex_step(e, matches!(op, U::PreIncrement | U::PostIncrement));
            }
            if let Some(target) = self.pointer_target(ty) {
                self.report_void_arithmetic(e, target);
            }
            self.check_bool_operation(e, op, operand);
            let mut result = Self::expression_result(e, ty);
            // GCC also gives the old value a postfix operator yields the
            // bit-field's own type, where Clang gives it the declared type.
            if matches!(op, U::PreIncrement | U::PreDecrement)
                || self.context.configuration.compiler_identity()
                    == crate::configuration::CompilerIdentity::Gcc
            {
                result.promotion_width = operand.promotion_width;
            }
            return result;
        }
        // GNU: `~` of a complex value is its conjugate (GCC manual,
        // "Complex Numbers"); Clang accepts it too.
        let conjugate = op == U::BitwiseNot
            && matches!(
                self.types.nodes[self.types.non_atomic(ty).index],
                TypeKind::Scalar(s) if s.complex()
            );
        if conjugate {
            self.report_extension(
                crate::configuration::Feature::RealImag,
                "`~` for complex conjugation",
                e.source_vectors,
            );
        }
        if !match op {
            | U::Plus | U::Minus => self.arithmetic(ty),
            | U::BitwiseNot => self.integer_type(ty).is_some() || conjugate,
            | U::LogicalNot => self.scalar_type(ty),
            | _ => true,
        } {
            return self.invalid_expression(e, SemanticErrorKind::InvalidUnaryOperand);
        }
        if matches!(op, U::Real | U::Imag) {
            return self.real_imag(e, op, operand);
        }
        if op == U::BitwiseNot && !conjugate {
            self.check_bool_operation(e, op, operand);
        }
        let ty = if op == U::LogicalNot {
            self.truth_value_warning(operand, e.source_vectors, false);
            // C99 §6.5.3.3p5: `!E` compares E with 0, like `&&` and `||`,
            // and converts nothing; an `int` conversion would read `!0.5`
            // as `!0`.
            self.types.scalar(Scalar::Int)
        } else {
            let promoted = self.promote(operand, ty);
            self.convert(operand.expression, promoted, ConversionKind::Arithmetic);
            promoted
        };
        let mut info = Self::expression_result(e, ty);
        info.unfolded_binary128 = operand.unfolded_binary128;
        info.integer = operand
            .integer
            .and_then(|v| self.wide.unary(v, op))
            .and_then(|v| self.bit_int_result(v, ty));
        if info.integer.is_none()
            && let Some(value) = operand.integer
        {
            self.fold_exceptional_unary(e, op, value, &mut info);
        }
        if op == U::LogicalNot {
            info.integer =
                Self::constant_truth(operand).map(|truth| Integer::int(i128::from(!truth)));
        }
        if self.integer_type(ty).is_none() {
            // Unary `+` and `-` keep a `_Float16` or `__bf16` operand's
            // excess.
            let half = self.half_type(ty) && matches!(op, U::Minus | U::Plus);
            let value = if half {
                operand.floating()
            } else {
                self.floating_value(operand)
            };
            // A real operand's imaginary part stays +0, whatever sign negating
            // it would give, as a conversion to a complex type reads it
            // (C99 §6.3.1.7p1).
            let complex = self.complex_type(ty);
            let value = value.map(|value| {
                if op == U::Minus && complex {
                    Self::floating_negate(value)
                } else if op == U::Minus {
                    super::super::Floating::real(value.real.negate())
                } else if conjugate {
                    super::super::Floating {
                        real: value.real,
                        imag: value.imag.negate(),
                    }
                } else {
                    value
                }
            });
            // Negating a NaN only flips its sign (C99 Annex F.3); rounding it
            // again would quiet a signaling one.
            let nan = |value: &super::super::Floating| {
                value
                    .real
                    .x87_parts()
                    .is_some_and(|(_, exponent, significand)| {
                        exponent == 0x7FFF && significand << 1 != 0
                    })
            };
            let value = if half {
                value.map(|value| self.half_result(value, &mut info))
            } else {
                value.and_then(|value| {
                    if nan(&value) {
                        Some(value)
                    } else {
                        self.round_floating(value, ty)
                    }
                })
            };
            info.set_floating(value);
        }
        info.ice = operand.ice;
        if operand.constant == ConstantClass::Arithmetic {
            info.constant = ConstantClass::Arithmetic;
        }
        if self.binary128_type(ty) {
            // Unary plus converts nothing and minus flips the sign, NaNs
            // included (C99 Annex F.3).
            let folded = (op == U::Minus || op == U::Plus)
                .then(|| self.binary128_value(operand))
                .flatten();
            info.set_binary128(folded.map(|value| {
                if op == U::Minus && self.complex_type(ty) {
                    value.negate()
                } else if op == U::Minus {
                    super::super::constants::Binary128Value::real(value.real.negate())
                } else {
                    value
                }
            }));
            self.mark_unfolded_binary128(&mut info);
        }
        if self.decimal_format(ty).is_some() {
            // Minus flips the sign bit, of a NaN too, as GCC's `-` does in
            // registers (IEEE 754-2008 §5.5.1).
            info.set_decimal(
                operand
                    .decimal()
                    .filter(|_| matches!(op, U::Minus | U::Plus))
                    .map(|value| {
                        if op == U::Minus {
                            value.negate()
                        } else {
                            value
                        }
                    }),
            );
        }
        info
    }

    /// A left shift into the sign bit, which C99 §6.5.7p4 leaves undefined.
    /// C99: §6.5.7 paragraph 4, p. 84; PDF p. 96.
    fn report_sign_bit_shift(&mut self, e: &'tu Expression<'tu>) {
        if !self.tainted {
            self.report_extension(
                crate::configuration::Feature::SignBitShifts,
                "left shift into the sign bit",
                e.operator_source_vectors.unwrap_or(e.source_vectors),
            );
        }
    }

    /// Whether `offset` can move an address constant: an integer constant
    /// expression, or a value that only folding exceptional operands gave.
    /// C99: §6.6 paragraph 7, p. 96; PDF p. 108.
    pub(super) fn folded_offset(offset: ExpressionInfo<'tu>) -> bool {
        (offset.ice || offset.folding.exceptional()) && offset.integer.is_some()
    }

    /// The operand of a subscript `left[right]` that is not `pointer`: the
    /// index, which C99 lets either operand be. C99: §6.5.2.1 paragraph 2,
    /// p. 70; PDF p. 82.
    fn subscript_index<'a>(
        pointer: ExpressionInfo<'a>,
        [left, right]: [ExpressionInfo<'a>; 2],
    ) -> ExpressionInfo<'a> {
        if std::ptr::eq(pointer.expression, left.expression) {
            right
        } else {
            left
        }
    }

    /// Clang's `-Wchar-subscripts` for the subscript `e` of the integer
    /// operand `index`, either one: a plain `char` index, unless an integer
    /// constant expression gives it a value that is not negative, at the
    /// `[` with the index underlined (`CreateBuiltinArraySubscriptExpr` in
    /// `SemaExpr.cpp`; `warn_subscript_is_char` in
    /// `DiagnosticSemaKinds.td`). `char` may be signed, so a character above
    /// 127 makes a negative subscript.
    /// C99: §6.5.2.1p2, p. 70; PDF p. 82; §6.2.5p15, p. 35; PDF p. 47.
    fn char_subscript_warning(&mut self, e: &'tu Expression<'tu>, index: ExpressionInfo<'tu>) {
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Clang
            || !matches!(
                self.types.nodes[self.types.non_atomic(index.ty).index],
                TypeKind::Scalar(Scalar::Char)
            )
            || (index.ice
                && index
                    .integer
                    .and_then(Integer::to_i128)
                    .is_some_and(|value| value >= 0))
        {
            return;
        }
        let bracket = crate::translation_phases::Context::first_token_vector(
            e.operator_source_vectors.unwrap_or(e.source_vectors),
        );
        let name = self
            .context
            .string_cache
            .intern("array subscript is of type 'char'");
        let group = crate::configuration::DiagnosticGroup::CharSubscripts;
        self.with_highlights(
            [
                index.expression.source_vectors,
                crate::translation_phases::SourceVectors::default(),
            ],
            |analyzer| {
                analyzer.group_diagnostic(
                    group,
                    SemanticErrorKind::ValueWarning(group),
                    bracket,
                    Some(name),
                    None,
                );
            },
        );
    }

    /// C99: §6.5.5-§6.5.17, pp. 82-94; PDF pp. 94-106.
    pub(super) fn type_binary(
        &mut self,
        e: &'tu Expression<'tu>,
        op: BinaryOperator,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
    ) -> ExpressionInfo<'tu> {
        use BinaryOperator as B;
        if self.types.unanalyzed(left.ty) || self.types.unanalyzed(right.ty) {
            let ty = self.types.recovery_type(&[left.ty, right.ty]);
            return Self::expression_result(e, ty);
        }
        if let Some(result) = self.vector_binary(e, op, left, right) {
            return result;
        }
        let compound = match op {
            | B::MultiplicationAssignment => Some(B::Multiplication),
            | B::DivisionAssignment => Some(B::Division),
            | B::ModuloAssignment => Some(B::Modulo),
            | B::AdditionAssignment => Some(B::Addition),
            | B::SubtractionAssignment => Some(B::Subtraction),
            | B::LeftShiftAssignment => Some(B::LeftShift),
            | B::RightShiftAssignment => Some(B::RightShift),
            | B::BitwiseAndAssignment => Some(B::BitwiseAnd),
            | B::BitwiseXorAssignment => Some(B::BitwiseXor),
            | B::BitwiseOrAssignment => Some(B::BitwiseOr),
            | _ => None,
        };
        if op == B::Assignment || compound.is_some() {
            if left.category != ValueCategory::ModifiableLvalue
                && !self.tcc_writes_read_only(e, &left)
            {
                if !e.recovered && self.cl_not_lvalue(op, left) {
                    return Self::expression_result(e, self.types.unknown());
                }
                return self.invalid_expression(e, SemanticErrorKind::ExpectedModifiableLvalue);
            }
            self.note_parameter_write(left.binding);
            self.note_nonnull_change(e);
            if let Some(operation) = compound {
                // This is one bounded delegation, never a traversal of syntax.
                if matches!(operation, B::Addition | B::Subtraction) {
                    // Compound addition is directional, unlike ordinary +.
                    // C99 §6.5.16.2p1, p. 93; PDF p. 105.
                    let valid = if self.pointer_target(left.ty).is_some() {
                        self.integer_type(right.ty).is_some()
                    } else {
                        self.arithmetic(left.ty) && self.arithmetic(right.ty)
                    };
                    if !valid {
                        return self
                            .invalid_expression(e, SemanticErrorKind::InvalidAdditiveOperands);
                    }
                }
            } else if !self.assigned_value_conversion_to(left, right, e) {
                if self.void_value(right.ty) {
                    return self.void_value_used(e, VoidUse::Assignment, left.ty);
                }
                return self.invalid_expression(e, SemanticErrorKind::InvalidAssignment);
            }
            if compound.is_none() {
                self.cl_assignment(e, left, right);
                self.convert(
                    right.expression,
                    self.types.non_atomic(left.ty).unqualified(),
                    ConversionKind::Assignment,
                );
                let mut result =
                    Self::expression_result(e, self.types.non_atomic(left.ty).unqualified());
                result.promotion_width = left.promotion_width;
                return result;
            }
        }
        let op = compound.unwrap_or(op);
        // GCC subscripts a register array without taking its address
        // ("ISO C forbids subscripting 'register' array" under -pedantic);
        // Clang rejects the conversion as anywhere else.
        let gcc_subscript = op == B::Subscript
            && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc;
        // A subscript of a reverse array designates its element in place
        // (GCC's `-Wscalar-storage-order` is for the other decays).
        let subscripted = |operand: ExpressionInfo<'tu>| ExpressionInfo {
            register: operand.register && !gcc_subscript,
            reverse_storage: if op == B::Subscript {
                super::ReverseStorage::NONE
            } else {
                operand.reverse_storage
            },
            ..operand
        };
        let lt = self.converted(subscripted(left));
        let rt = self.converted(subscripted(right));
        let int = self.types.scalar(Scalar::Int);
        if op == B::Comma {
            let mut result = Self::expression_result(e, rt);
            result.promotion_width = right.promotion_width;
            result.reverse_storage = self.sequence_storage_order(right);
            // Extension permitted by C99 §6.6p10 (p. 96; PDF p. 108):
            // fold a comma only when neither operand requires evaluation.
            // It remains ineligible as an integer constant expression.
            if left.constant == ConstantClass::Arithmetic
                && right.constant == ConstantClass::Arithmetic
            {
                result.constant = ConstantClass::Arithmetic;
                result.integer = right.integer;
                // Clang's comma reads its right operand rounded.
                result.set_floating(if self.half_type(rt) {
                    self.floating_value(right)
                } else {
                    right.floating()
                });
                result.set_binary128(right.binary128());
                result.unfolded_binary128 = right.unfolded_binary128;
            }
            return result;
        }
        let mut info = Self::expression_result(e, self.types.unknown());
        let mut arithmetic_operands = None;
        match op {
            | B::Subscript => {
                let pair = if self.integer_type(rt).is_some() {
                    self.pointer_target(lt).map(|t| (t, left))
                } else if self.integer_type(lt).is_some() {
                    self.pointer_target(rt).map(|t| (t, right))
                } else {
                    None
                };
                let Some((target, pointer)) = pair else {
                    return self.invalid_expression(e, SemanticErrorKind::InvalidSubscript);
                };
                if !self.pointer_arithmetic_target(target) {
                    return self.invalid_expression(e, SemanticErrorKind::InvalidSubscript);
                }
                if self.void_type(target) {
                    self.report_extension(
                        crate::configuration::Feature::VoidPointerArithmetic,
                        "subscript of a pointer to void",
                        e.source_vectors,
                    );
                }
                info.ty = target;
                // A `void` element is no object, so it is never read; GNU
                // `&p[i]` still takes its address through the subscript.
                info.category = if self.void_type(target) {
                    ValueCategory::Rvalue
                } else {
                    self.object_category(target)
                };
                let index = Self::subscript_index(pointer, [left, right]);
                self.retain_subscript_base_extent(pointer.expression);
                info.reverse_storage = self.subscript_storage_order(e, pointer, index, target);
                self.char_subscript_warning(e, index);
                info.static_address = self.address_value(pointer) && Self::folded_offset(index);
                // Array decay retains the designated register object, which
                // GCC subscripts; reading a register pointer does not
                // transfer its storage. Clang reported the decay of a
                // register array named directly; any other register array
                // (a structure's member, a parenthesized name) decayed
                // silently, so its element stays register storage and `&`
                // of it is refused there. C99 §6.5.3.2p1, p. 78; PDF p. 90.
                info.register = pointer.register
                    && matches!(self.types.nodes[pointer.ty.index], TypeKind::Array(..))
                    && (gcc_subscript
                        || !matches!(pointer.expression.kind, ExpressionType::Identifier(_)));
                self.fold_string_element(&mut info, pointer, index);
            },
            | B::Multiplication | B::Division | B::Modulo => {
                if !(self.arithmetic(lt) && self.arithmetic(rt))
                    || (op == B::Modulo
                        && (self.integer_type(lt).is_none() || self.integer_type(rt).is_none()))
                {
                    return self
                        .invalid_expression(e, SemanticErrorKind::InvalidArithmeticOperands);
                }
                info.ty = self.checked_common_arithmetic(left, right, lt, rt);
            },
            | B::Addition | B::Subtraction =>
                if self.arithmetic(lt) && self.arithmetic(rt) {
                    info.ty = self.checked_common_arithmetic(left, right, lt, rt);
                } else if let Some(target) = self.pointer_target(lt) {
                    if !self.pointer_arithmetic_target(target) {
                        return self
                            .invalid_expression(e, SemanticErrorKind::InvalidAdditiveOperands);
                    }
                    if self.integer_type(rt).is_some() {
                        self.report_void_arithmetic(e, target);
                        info.ty = lt;
                        info.reverse_storage = self.pointer_sum_storage_order(left, right);
                        if self.address_value(left) && Self::folded_offset(right) {
                            if op == B::Addition && Self::pointer_value(left) == Some(0) {
                                self.error(
                                    SemanticErrorKind::NullPointerArithmetic,
                                    e.operator_source_vectors.unwrap_or(e.source_vectors),
                                    None,
                                    None,
                                );
                            }
                            info.constant = ConstantClass::Address;
                            info.integer = self.absolute_pointer_offset(
                                left,
                                right,
                                target,
                                op == B::Subtraction,
                            );
                        }
                    } else if op == B::Subtraction
                        && self.pointer_target(rt).is_some_and(|t| {
                            self.pointer_arithmetic_target(t)
                                && self.operand_targets_compatible(e, (lt, rt), (target, t), false)
                        })
                    {
                        self.report_void_arithmetic(e, target);
                        info.ty = self.types.scalar(self.types.target.ptrdiff_t);
                        info.integer = self.address_difference(left, right, target);
                        if info.integer.is_some() {
                            info.constant = ConstantClass::Arithmetic;
                            info.folding = ConstantFolding::Address;
                        } else if let Some(labels) = self.label_difference(left, right) {
                            info.constant = ConstantClass::LabelDifference;
                            self.control.record_difference(e, labels);
                        }
                    } else {
                        return self
                            .invalid_expression(e, SemanticErrorKind::InvalidAdditiveOperands);
                    }
                } else if op == B::Addition
                    && self.integer_type(lt).is_some()
                    && self
                        .pointer_target(rt)
                        .is_some_and(|t| self.pointer_arithmetic_target(t))
                {
                    if let Some(target) = self.pointer_target(rt) {
                        self.report_void_arithmetic(e, target);
                    }
                    info.ty = rt;
                    info.reverse_storage = self.pointer_sum_storage_order(right, left);
                    if self.address_value(right) && Self::folded_offset(left) {
                        if Self::pointer_value(right) == Some(0) {
                            self.error(
                                SemanticErrorKind::NullPointerArithmetic,
                                e.operator_source_vectors.unwrap_or(e.source_vectors),
                                None,
                                None,
                            );
                        }
                        info.constant = ConstantClass::Address;
                        info.integer = self.absolute_pointer_offset(
                            right,
                            left,
                            self.pointer_target(rt).expect("validated pointer target"),
                            false,
                        );
                    }
                } else {
                    return self.invalid_expression(e, SemanticErrorKind::InvalidAdditiveOperands);
                },
            | B::LeftShift | B::RightShift | B::BitwiseAnd | B::BitwiseOr | B::BitwiseXor => {
                if self.integer_type(lt).is_none() || self.integer_type(rt).is_none() {
                    return self.invalid_expression(e, SemanticErrorKind::InvalidIntegerOperands);
                }
                info.ty = if matches!(op, B::LeftShift | B::RightShift) {
                    let ty = self.promote(right, rt);
                    self.convert(right.expression, ty, ConversionKind::Arithmetic);
                    let ty = self.promote(left, lt);
                    self.convert(left.expression, ty, ConversionKind::Arithmetic);
                    ty
                } else {
                    self.common_arithmetic(left, right, lt, rt)
                };
            },
            | B::LogicalAnd | B::LogicalOr => {
                // GCC takes the left operand's location from its first token,
                // Clang from the operator.
                let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
                let left_site = if self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Clang
                {
                    operator
                } else {
                    left.expression.source_vectors
                };
                self.truth_value_warning(left, left_site, false);
                self.truth_value_warning(right, operator, false);
                if !self.scalar_type(lt) || !self.scalar_type(rt) {
                    return self.invalid_expression(e, SemanticErrorKind::InvalidLogicalOperands);
                }
                info.ty = int;
            },
            | B::LessThan
            | B::LessThanOrEqual
            | B::GreaterThan
            | B::GreaterThanOrEqual
            | B::Equal
            | B::NotEqual => {
                let equality = matches!(op, B::Equal | B::NotEqual);
                let arithmetic = if equality {
                    self.arithmetic(lt) && self.arithmetic(rt)
                } else {
                    self.real(lt) && self.real(rt)
                };
                if arithmetic {
                    arithmetic_operands = Some(self.checked_common_arithmetic(left, right, lt, rt));
                } else {
                    let null_pair = equality
                        && ((self.nullptr_type(lt) && self.null_pointer_constant(right))
                            || (self.nullptr_type(rt) && self.null_pointer_constant(left))
                            || (self.pointer_target(lt).is_some()
                                && self.null_pointer_constant(right))
                            || (self.pointer_target(rt).is_some()
                                && self.null_pointer_constant(left)));
                    // C99 §6.5.9p2, p. 86; PDF p. 98: null alternatives
                    // apply even when the null constant itself is void *.
                    let valid = if null_pair {
                        let null = if self.pointer_target(lt).is_some() {
                            right
                        } else {
                            left
                        };
                        self.null_conversion_warning(null, true, null.expression.source_vectors);
                        self.null_comparison(op == B::Equal, left, right);
                        true
                    } else if let (Some(lp), Some(rp)) =
                        (self.pointer_target(lt), self.pointer_target(rt))
                    {
                        self.operand_targets_compatible(e, (lt, rt), (lp, rp), equality)
                            && (equality
                                || !matches!(self.types.nodes[lp.index], TypeKind::Function { .. }))
                    } else {
                        false
                    };
                    if !valid
                        && !self.pointer_comparison(
                            left,
                            right,
                            lt,
                            rt,
                            equality,
                            e.operator_source_vectors.unwrap_or(e.source_vectors),
                        )
                    {
                        return self
                            .invalid_expression(e, SemanticErrorKind::InvalidComparisonOperands);
                    }
                }
                info.ty = int;
            },
            | _ => {},
        }
        if self.arithmetic(info.ty) {
            self.report_exceptional_operands(e, op, left, right, info.ty);
            info.unfolded_binary128 = left.unfolded_binary128 || right.unfolded_binary128;
            let operand_type = arithmetic_operands.unwrap_or(info.ty);
            if self.binary128_type(operand_type)
                && left.constant == ConstantClass::Arithmetic
                && right.constant == ConstantClass::Arithmetic
            {
                let complex_type = |ty: TypeId| {
                    matches!(
                        self.types.nodes[ty.index],
                        TypeKind::Scalar(s) if s.complex()
                    )
                };
                let domains = u8::from(complex_type(lt)) | (u8::from(complex_type(rt)) << 1);
                if let Some((left_value, right_value)) =
                    self.binary128_value(left).zip(self.binary128_value(right))
                {
                    if self.binary128_type(info.ty) {
                        info.set_binary128(Self::binary128_binary(
                            op,
                            left_value,
                            right_value,
                            domains,
                            self.nan_source(),
                        ));
                    } else {
                        info.integer = Self::binary128_comparison(op, left_value, right_value);
                    }
                }
                if info.binary128().is_none() && info.integer.is_none() {
                    info.unfolded_binary128 = true;
                }
            }
            self.fold_decimal_operation(op, [left, right], operand_type, &mut info);
            let floating = left.floating().is_some() || right.floating().is_some();
            // A `_Float16` or `__bf16` operation computes in `float`; Clang
            // compares the rounded values.
            let half =
                self.half_type(operand_type) && (self.half_in_float() || self.half_type(info.ty));
            let operand = |info| {
                if half {
                    self.half_operand(info, operand_type)
                } else {
                    self.converted_floating(info, operand_type)
                }
            };
            let complex_integer = matches!(
                self.types.nodes[self.types.non_atomic(operand_type).index],
                TypeKind::Scalar(s) if s.complex_integer()
            );
            if floating
                && complex_integer
                && let Some((left_value, right_value)) = operand(left).zip(operand(right))
            {
                let real_divisor = !matches!(
                    self.types.nodes[self.types.non_atomic(rt).index],
                    TypeKind::Scalar(s) if s.complex()
                );
                let value = self.complex_integer_binary(
                    op,
                    left_value,
                    right_value,
                    operand_type,
                    real_divisor,
                );
                info.set_floating(value.and_then(|value| self.round_floating(value, info.ty)));
                info.integer = Self::floating_comparison(op, left_value, right_value);
            } else if floating
                && let Some((left_value, right_value)) = operand(left).zip(operand(right))
            {
                let value =
                    self.floating_operation(op, [left_value, right_value], [lt, rt], operand_type);
                let value = if half {
                    value.map(|value| self.half_result(value, &mut info))
                } else {
                    value.and_then(|value| self.round_floating(value, info.ty))
                };
                info.set_floating(value);
                info.integer = Self::floating_comparison(op, left_value, right_value);
            }
            info.ice = left.ice && right.ice;
            let mut sign_bit = false;
            if !floating
                && let Some((l, r)) = left.integer.zip(right.integer)
                && let Some((value, into_sign_bit)) = self.bit_int_shift(op, l, r, info.ty)
            {
                info.integer = value;
                sign_bit = into_sign_bit;
            } else if !floating && let Some((l, r)) = left.integer.zip(right.integer) {
                info.integer = self.integer_binary(op, l, r, [lt, rt]);
                if info.integer.is_none()
                    && let Some(value) = l.sign_bit_shift(op, r)
                {
                    info.integer = Some(value);
                    if self.context.configuration.folds_exceptional_constants() {
                        self.fold_sign_bit_shift(l, r, value, true, e, &mut info);
                    } else if !self.tainted {
                        self.report_extension(
                            crate::configuration::Feature::SignBitShifts,
                            "left shift into the sign bit",
                            e.operator_source_vectors.unwrap_or(e.source_vectors),
                        );
                    }
                } else if info.integer.is_none()
                    && let Some((value, negative)) = l.wrapping_shift(op, r)
                {
                    info.integer = Some(value);
                    if self.context.configuration.folds_exceptional_constants() {
                        self.fold_sign_bit_shift(l, r, value, false, e, &mut info);
                    } else if !self.tainted {
                        self.report_extension(
                            crate::configuration::Feature::SignBitShifts,
                            if negative {
                                "left shift of a negative value"
                            } else {
                                "left shift past the sign bit"
                            },
                            e.operator_source_vectors.unwrap_or(e.source_vectors),
                        );
                    }
                }
            }
            if matches!(op, B::LogicalAnd | B::LogicalOr) {
                info.integer = Self::constant_truth(left)
                    .zip(Self::constant_truth(right))
                    .map(|(l, r)| {
                        Integer::int(i128::from(if op == B::LogicalAnd {
                            l && r
                        } else {
                            l || r
                        }))
                    });
            }
            if !matches!(
                op,
                B::LessThan
                    | B::LessThanOrEqual
                    | B::GreaterThan
                    | B::GreaterThanOrEqual
                    | B::Equal
                    | B::NotEqual
                    | B::LogicalAnd
                    | B::LogicalOr
            ) {
                info.integer = info.integer.and_then(|v| self.bit_int_result(v, info.ty));
            }
            if !floating
                && info.integer.is_none()
                && let Some((l, r)) = left.integer.zip(right.integer)
            {
                self.fold_exceptional_binary(e, op, l, r, &mut info);
            }
            if sign_bit {
                self.report_sign_bit_shift(e);
            }
            if let Some((bits, signed)) = self.integer_type(info.ty) {
                info.integer = info.integer.map(|v| self.wide.convert(v, bits, signed));
            }
            if left.constant == ConstantClass::Arithmetic
                && right.constant == ConstantClass::Arithmetic
            {
                info.constant = ConstantClass::Arithmetic;
            }
            if matches!(op, B::LogicalAnd | B::LogicalOr)
                && Self::constant_truth(left)
                    .is_some_and(|v| (op == B::LogicalAnd && !v) || (op == B::LogicalOr && v))
            {
                info.integer = Self::constant_truth(left).map(|v| Integer::int(i128::from(v)));
                // C99 §6.6p3: the unevaluated right operand may contain
                // operators otherwise forbidden in constant expressions.
                info.ice = left.ice;
                if left.constant == ConstantClass::Arithmetic {
                    info.constant = ConstantClass::Arithmetic;
                }
            }
        }
        if compound.is_some() {
            let ty = self.types.non_atomic(left.ty).unqualified();
            self.check_compound_conversion_as_cl(e, left.expression, right.expression, info.ty);
            self.convert(e, ty, ConversionKind::Assignment);
            let mut result = Self::expression_result(e, ty);
            result.operation_type = Some(info.ty);
            result.promotion_width = left.promotion_width;
            return result;
        }
        info
    }

    /// C99: §6.5.15p2-6, pp. 90-91; PDF pp. 102-103.
    pub(super) fn type_conditional(
        &mut self,
        e: &'tu Expression<'tu>,
        c: &'tu ConditionalExpression<'tu>,
    ) -> ExpressionInfo<'tu> {
        let condition = self.expression_info(c.condition_expression);
        let left = self.expression_info(c.then_expression);
        let right = self.expression_info(c.else_expression);
        let ct = self.converted(condition);
        let lt = self.converted(left);
        let rt = self.converted(right);
        if self.types.unanalyzed(ct) || self.types.unanalyzed(lt) || self.types.unanalyzed(rt) {
            let ty = self.types.recovery_type(&[ct, lt, rt]);
            return Self::expression_result(e, ty);
        }
        if !self.scalar_type(ct) {
            return self.invalid_expression(e, SemanticErrorKind::InvalidConditionalOperands);
        }
        // Clang's `?:` hides its condition behind an opaque value.
        if matches!(e.kind, ExpressionType::Conditional(_))
            || self.context.configuration.compiler_identity().rules()
                != crate::configuration::RuleSet::Clang
        {
            self.truth_value_warning(
                condition,
                e.operator_source_vectors.unwrap_or(e.source_vectors),
                true,
            );
        }
        let ty = if self.arithmetic(lt) && self.arithmetic(rt) {
            self.common_arithmetic(left, right, lt, rt)
        } else if self.vector(lt).is_some() && self.vector(rt).is_some() {
            // GNU vectors extend the compatible alternatives of C99 §6.5.15p3.
            // Clang's lax vector conversions also take a vector of another
            // type of the same size, which then reads as the first's.
            match self.types.composite(lt.unqualified(), rt.unqualified()) {
                | Some(ty) => ty,
                | None if self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Clang
                    && self.vector_width(lt) == self.vector_width(rt) =>
                {
                    self.convert(
                        right.expression,
                        lt.unqualified(),
                        ConversionKind::Assignment,
                    );
                    lt.unqualified()
                },
                | None =>
                    return self
                        .invalid_expression(e, SemanticErrorKind::InvalidConditionalOperands),
            }
        } else if (self.nullptr_type(lt) && self.nullptr_type(rt))
            || (matches!(self.types.nodes[lt.index], TypeKind::Scalar(Scalar::Void))
                && matches!(self.types.nodes[rt.index], TypeKind::Scalar(Scalar::Void)))
            || (self.pointer_target(lt).is_some() && self.null_pointer_constant(right))
        {
            lt
        } else if self.pointer_target(rt).is_some() && self.null_pointer_constant(left) {
            rt
        } else if let Some(ty) = {
            let operator = e.operator_source_vectors.unwrap_or(e.source_vectors);
            let colon = crate::translation_phases::Context::token_before(
                e.source_vectors,
                right.expression.source_vectors,
            )
            .unwrap_or(operator);
            self.conditional_pointers(lt, rt, operator, colon)
        } {
            // TCC converts an integer arm to the pointer as a cast converts
            // it (`gen_cast` in `tccgen.c`), warning about its width too.
            if self.context.configuration.compiler_identity()
                == crate::configuration::CompilerIdentity::Tcc
            {
                for (arm, arm_type) in [(left, lt), (right, rt)] {
                    if self.pointer_target(arm_type).is_none() {
                        self.pointer_integer_cast_warning(
                            ty,
                            arm_type,
                            arm,
                            e.operator_source_vectors.unwrap_or(e.source_vectors),
                        );
                    }
                }
            }
            ty
        } else if matches!(self.types.nodes[lt.index], TypeKind::Tag(_))
            && self
                .types
                .composite(lt.unqualified(), rt.unqualified())
                .is_some()
        {
            lt.unqualified()
        } else if let Some(void) = [lt, rt]
            .into_iter()
            .find(|ty| matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void)))
        {
            // GCC and Clang give a conditional with one void alternative
            // void type, discarding the other alternative's value.
            // GNU extension to C99 §6.5.15p3, p. 90; PDF p. 102.
            self.report_extension(
                crate::configuration::Feature::OneVoidConditional,
                "conditional expression with only one void alternative",
                e.operator_source_vectors.unwrap_or(e.source_vectors),
            );
            void
        } else {
            return self.invalid_expression(e, SemanticErrorKind::InvalidConditionalOperands);
        };
        self.convert(left.expression, ty, ConversionKind::Arithmetic);
        self.convert(right.expression, ty, ConversionKind::Arithmetic);
        let mut info = Self::expression_result(e, ty);
        info.reverse_storage = self.conditional_storage_order(e, ty, [left, right]);
        if self.arithmetic(ty)
            && condition.constant == ConstantClass::Arithmetic
            && left.constant == ConstantClass::Arithmetic
            && right.constant == ConstantClass::Arithmetic
            && (condition.unfolded_binary128
                || left.unfolded_binary128
                || right.unfolded_binary128
                || self.binary128_type(ty))
        {
            info.unfolded_binary128 = true;
            info.constant = ConstantClass::Arithmetic;
        }
        if let Some(truth) = Self::constant_truth(condition) {
            let selected = if truth { left } else { right };
            // C99 §6.6p3,6: only the selected arm is evaluated (§6.5.15p4),
            // but an ICE must still have integer type.
            info.ice = self.integer_type(ty).is_some() && condition.ice && selected.ice;
            info.unfolded_binary128 = selected.unfolded_binary128;
            info.integer = selected.integer;
            if self.half_type(ty) && self.half_in_float() {
                // GCC's `?:` keeps the selected operand's excess.
                info.set_floating(self.half_operand(selected, ty));
            } else if self.arithmetic(ty) && self.integer_type(ty).is_none() {
                info.set_floating(self.converted_floating(selected, ty));
            }
            if let Some((bits, signed)) = self.integer_type(ty) {
                info.integer = info.integer.map(|v| self.wide.convert(v, bits, signed));
            }
            if condition.constant == ConstantClass::Arithmetic {
                info.constant = if self.address_value(selected) {
                    ConstantClass::Address
                } else {
                    selected.constant
                };
                // An integer arm converted to the pointer result is an
                // address constant, as an integer cast to a pointer is.
                if self.pointer_target(ty).is_some() && selected.ice && selected.integer.is_some() {
                    info.constant = ConstantClass::Address;
                    info.integer = selected.integer.map(|v| v.cast(64, false));
                }
            }
            if info.constant == ConstantClass::Address {
                info.selected_expression = Some(selected.expression);
            }
            if self.arithmetic(ty) {
                self.convert_binary128(selected, ty, &mut info);
            }
            if condition.constant == ConstantClass::Arithmetic
                && selected.constant == ConstantClass::Arithmetic
                && (selected.decimal().is_some() || self.decimal_format(ty).is_some())
            {
                self.convert_decimal(selected, ty, &mut info);
            }
        }
        info
    }

    /// C99: §6.5.2.2p1-7, pp. 71-72; PDF pp. 83-84.
    pub(super) fn type_call(
        &mut self,
        e: &'tu Expression<'tu>,
        function: ExpressionInfo<'tu>,
        arguments: ArenaList<'tu, &'tu Expression<'tu>>,
    ) -> ExpressionInfo<'tu> {
        let function = self.select_extension_call(e, function, arguments);
        self.x86_immediates(function, arguments);
        self.check_nonnull_arguments(e, function, arguments);
        self.check_format_call(e, function, arguments);
        self.note_allocation_call(e, function.expression);
        let ty = self.converted(function);
        if self.types.unanalyzed(ty) {
            let ty = self.types.recovery_type(&[ty]);
            return Self::expression_result(e, ty);
        }
        let Some(target) = self.pointer_target(ty) else {
            if !e.recovered
                && self.context.configuration.msvc_wording()
                && let ExpressionType::Identifier(name) =
                    self.selected_designator(function.expression).kind
            {
                // `cl`'s error C2063, at the name. Microsoft Learn:
                // "Compiler Error C2063".
                let words = format_in!(
                    self.scratch,
                    "'{}': not a function",
                    self.context.string_cache.at(name.name)
                );
                self.cl_error(ClErrorCode::NotAFunction, name.source_vectors, words, None);
                return Self::expression_result(e, self.types.unknown());
            }
            return self.invalid_expression(e, SemanticErrorKind::InvalidCall);
        };
        // C99 §6.5.2.2p1: defer the function constraint for an unmodeled
        // target.
        if self.types.unanalyzed(target) {
            let ty = self.types.recovery_type(&[target]);
            return Self::expression_result(e, ty);
        }
        let TypeKind::Function {
            result,
            parameters,
            prototype,
            variadic,
            ..
        } = self.types.nodes[target.index]
        else {
            return self.invalid_expression(e, SemanticErrorKind::InvalidCall);
        };
        // The binding a call names. GCC names the called function in its
        // words.
        let named = function.binding.filter(|_| {
            matches!(
                self.selected_designator(function.expression).kind,
                ExpressionType::Identifier(_)
            )
        });
        let callee_name = named.map(|binding| self.bindings[binding].name.name);
        self.call_without_prototype(
            e,
            target,
            named.map(|binding| (binding, function.expression.source_vectors)),
            arguments.len(),
        );
        // C99 §6.5.2.2p2: a prototype fixes the number of arguments; GCC and
        // TCC say which way a call misses it.
        // `cl` names the function by its declaration, and an extra
        // argument at the first. bcc keeps its own words for a call through
        // a pointer, and for a declaration that spells a type by a typedef
        // name, whose spelling `cl` keeps and its type printer does not.
        let cl_callee = named
            .filter(|&binding| {
                self.context.configuration.msvc_wording()
                    && self.bindings[binding].kind == BindingKind::Function
                    && !self.cl_spelled_by_name.contains_key(&binding)
            })
            .and_then(|binding| {
                self.msvc_function_spelling(target, self.bindings[binding].name.name)
            });
        if prototype && arguments.len() < parameters.len() {
            if let Some(callee) = cl_callee {
                let words = format_in!(self.scratch, "'{callee}': too few arguments for call");
                self.cl_error(ClErrorCode::TooFewArguments, e.source_vectors, words, None);
            } else {
                self.error(
                    SemanticErrorKind::TooFewArguments,
                    e.source_vectors,
                    callee_name,
                    None,
                );
            }
        } else if prototype && !variadic && arguments.len() > parameters.len() {
            if let Some(callee) = cl_callee {
                let words = format_in!(self.scratch, "'{callee}': too many arguments for call");
                let site = arguments[parameters.len()].source_vectors;
                self.cl_error(ClErrorCode::TooManyArguments, site, words, None);
            } else {
                self.error(
                    SemanticErrorKind::TooManyArguments,
                    e.source_vectors,
                    callee_name,
                    None,
                );
            }
        }
        let mut failed = prototype
            && (arguments.len() < parameters.len()
                || (!variadic && arguments.len() != parameters.len()));
        let mut unmodeled = self.types.unmodeled_type(result);
        for (index, &argument) in arguments.iter().enumerate() {
            let info = self.expression_info(argument);
            unmodeled = unmodeled.or(self.types.unmodeled_type(info.ty));
            failed |= self.types.unanalyzed(info.ty);
            if prototype && let Some(&parameter) = parameters.get(index) {
                if let Some(member) = self.transparent_union_member(parameter, info) {
                    _ = self.converted(info);
                    self.convert(argument, member, ConversionKind::Assignment);
                    self.convert(argument, parameter, ConversionKind::TransparentUnion);
                    continue;
                }
                let site = super::super::compiler_wording::ConversionSite::Argument {
                    position: index + 1,
                    callee:   callee_name,
                };
                failed |= self.with_argument_parameter(named, index, |analyzer| {
                    let converts = analyzer.assignment_conversion_for(parameter, info, site);
                    if !converts {
                        analyzer.error(
                            SemanticErrorKind::InvalidArgumentType,
                            argument.source_vectors,
                            None,
                            None,
                        );
                    }
                    !converts
                });
                if self.unused.cl {
                    let spelled = self.cl_parameter_spelling(function.expression, index, parameter);
                    self.check_conversion_as_cl(
                        parameter,
                        spelled,
                        info,
                        super::super::cl_warnings::ClConversion::Function,
                        argument.source_vectors,
                    );
                }
                self.convert(argument, parameter, ConversionKind::Assignment);
            } else {
                // A visible old-style definition supplies parameter types
                // for Clang's diagnostics, while calls still use default
                // promotions. No constraint applies (C99 6.5.2.2p6 makes a
                // mismatch undefined), and GCC and TCC check nothing.
                if let Some(&parameter) = parameters.get(index)
                    && !matches!(
                        self.context.configuration.compiler_identity(),
                        crate::configuration::CompilerIdentity::Gcc
                            | crate::configuration::CompilerIdentity::Tcc
                    )
                {
                    _ = self.assignment_conversion(parameter, info);
                }
                let ty = self.converted(info);
                let ty = if matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Scalar(Scalar::Float | Scalar::Fp16)
                ) {
                    self.types.scalar(Scalar::Double)
                } else {
                    self.promote(info, ty)
                };
                self.convert(argument, ty, ConversionKind::DefaultArgument);
            }
            if !self.types.unanalyzed(info.ty)
                && matches!(
                    self.types.nodes[info.ty.index],
                    TypeKind::Scalar(Scalar::Void)
                )
            {
                failed = true;
                self.error(
                    SemanticErrorKind::InvalidArgumentType,
                    argument.source_vectors,
                    None,
                    None,
                );
            }
        }
        if failed {
            let ty = match unmodeled {
                | Some(reason) => self.types.unmodeled(reason),
                | None => self.types.unknown(),
            };
            return Self::expression_result(e, ty);
        }
        if !matches!(
            self.types.nodes[result.index],
            TypeKind::Scalar(Scalar::Void)
        ) && !self.types.unanalyzed(result)
            && !self.complete_object(result)
        {
            return self.invalid_expression(e, SemanticErrorKind::InvalidCall);
        }
        Self::expression_result(e, self.rvalue_type(result))
    }

    /// The type of a cast's or a call's value of type `ty`: its unqualified
    /// version. GCC also drops `_Atomic` there, in every revision, so
    /// `typeof ((_Atomic int) x)` and `typeof (f ())` for a function
    /// returning `_Atomic int` are `int`; Clang keeps it.
    /// C17: §6.5.4 paragraph 5, p. 66; PDF p. 79.
    /// C17: §6.7.6.3 paragraph 5, pp. 96-97; PDF pp. 109-110.
    fn rvalue_type(&self, ty: TypeId) -> TypeId {
        if self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Gcc
        {
            self.types.non_atomic(ty).unqualified()
        } else {
            ty.unqualified()
        }
    }

    /// The member of a transparent union parameter that a prototyped call's
    /// argument initializes instead of the union, as Clang selects it: the
    /// first member that is a pointer when the argument is a void pointer or
    /// a null pointer constant, or to which the argument is assignable
    /// without a diagnostic. `None` when the parameter is no transparent
    /// union or the argument already has its type.
    /// GNU extension: GCC manual, "Common Type Attributes".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    /// C99: §6.5.2.2p7, p. 72; PDF p. 84; §6.5.16.1p1, p. 92; PDF p. 104.
    pub(in crate::translation_phases::semantic_analysis) fn transparent_union_member(
        &mut self,
        parameter: TypeId,
        argument: ExpressionInfo<'tu>,
    ) -> Option<TypeId> {
        let TypeKind::Tag(id) = self.types.nodes[parameter.index] else {
            return None;
        };
        if !self.types.tags[id].transparent.get() || self.types.unanalyzed(argument.ty) {
            return None;
        }
        let (from, _) = self.value_conversion(argument);
        if self
            .types
            .composite(parameter.unqualified(), from.unqualified())
            .is_some()
        {
            return None;
        }
        let void_pointer = self.pointer_target(from).is_some_and(|target| {
            matches!(
                self.types.nodes[target.index],
                TypeKind::Scalar(Scalar::Void)
            )
        });
        for member in self.types.tags[id].members.get() {
            // A bit-field cannot hold the argument's whole value.
            if member.invalid || member.width.is_some() {
                continue;
            }
            let ty = member.ty.unqualified();
            if self.pointer_target(ty).is_some()
                && (void_pointer || self.null_pointer_constant(argument))
            {
                return Some(ty);
            }
            if self.assignable(ty, argument, from) {
                return Some(ty);
            }
        }
        None
    }

    /// C99: §6.5.2.3p1-4, pp. 72-73; PDF pp. 84-85.
    pub(super) fn type_member(
        &mut self,
        e: &'tu Expression<'tu>,
        base: ExpressionInfo<'tu>,
        member: Identifier,
        indirect: bool,
    ) -> ExpressionInfo<'tu> {
        if self.types.unanalyzed(base.ty) {
            let ty = self.types.recovery_type(&[base.ty]);
            return Self::expression_result(e, ty);
        }
        let mut ty = base.ty;
        if indirect {
            let converted = self.converted(base);
            let Some(target) = self.pointer_target(converted) else {
                return self.invalid_expression(e, SemanticErrorKind::InvalidMemberAccess);
            };
            // An unanalyzed pointee may be a record; its members are unknown.
            if self.types.unanalyzed(target) {
                let ty = self.types.recovery_type(&[target]);
                return Self::expression_result(e, ty);
            }
            ty = target;
        }
        // C99 §6.5.2.3p2: defer the record constraint for an unmodeled target.
        if self.types.unanalyzed(ty) {
            let ty = self.types.recovery_type(&[ty]);
            return Self::expression_result(e, ty);
        }
        let TypeKind::Tag(id) = self.types.nodes[ty.index] else {
            return self.invalid_expression(e, SemanticErrorKind::InvalidMemberAccess);
        };
        let Some(&index) = self.member_indices.get(&(id, member.name)) else {
            return self.missing_member(e, ty, id, member);
        };
        let Some(field) = self.types.tags[id].fields.get().get(index).copied() else {
            return Self::expression_result(e, self.types.unknown());
        };
        let mut field_ty = field.ty;
        // C99 §6.7.2.1p12, GNU packed: a member cannot promise more
        // alignment than its containing object and byte offset guarantee.
        let record_alignment = self
            .types
            .layout(ty)
            .map(|layout| layout.align)
            .or_else(|| self.types.alignment(ty))
            .unwrap_or(1);
        let base_alignment = if indirect {
            record_alignment
        } else {
            base.place_alignment().map_or(record_alignment, u64::from)
        };
        let offset_alignment = if field.offset == 0 {
            base_alignment
        } else {
            1_u64 << field.offset.trailing_zeros()
        };
        // GNU: a member after one of variable size is at a run-time base
        // known to be aligned only so far.
        let segment_alignment = self.types.tags[id]
            .variable
            .get()
            .map_or(u64::MAX, |record| {
                record.known_alignment(record.member_segments[field.path.index])
            });
        let alignment = self
            .types
            .layout(field_ty)
            .map(|layout| layout.align)
            .or_else(|| self.types.alignment(field_ty))
            .unwrap_or(1)
            .min(base_alignment)
            .min(offset_alignment)
            .min(segment_alignment);
        // C23 §6.7.3.6p4 (p. 118; PDF p. 131): storage alignment of
        // the member place does not change its intrinsic type. Follow the
        // resolved anonymous-member path to recover the declaring member.
        let mut declaring_tag = id;
        let mut path = field.path;
        while let Some(next) = path.next {
            let member = self.types.tags[declaring_tag].members.get()[path.index];
            if let TypeKind::Tag(tag) = self.types.nodes[member.ty.index] {
                declaring_tag = tag;
            }
            path = next;
        }
        if self.attributes.availability.marked {
            self.check_member_availability(declaring_tag, member);
        }
        if let Some(&alignment) = self.member_alignments.get(&(declaring_tag, member.name)) {
            field_ty = field_ty.with_alignment(alignment);
        }
        // Qualifiers still reach array elements (§6.5.2.3p3, §6.7.3p8).
        let mut arrays = ArenaVec::new_in(self.scratch);
        while let TypeKind::Array(element, bound) = self.types.nodes[field_ty.index] {
            arrays.push((bound, field_ty.alignment));
            field_ty = element;
        }
        field_ty = field_ty.qualified(ty.qualifiers | field.qualifiers);
        while let Some((bound, array_alignment)) = arrays.pop() {
            field_ty = self
                .types
                .intern(TypeKind::Array(field_ty, bound))
                .with_alignment(array_alignment);
        }
        let mut info = Self::expression_result(e, field_ty);
        if indirect
            || matches!(
                base.category,
                ValueCategory::Lvalue | ValueCategory::ModifiableLvalue
            )
        {
            info.category = self.object_category(field_ty);
        }
        info.reverse_storage = self.member_storage_order(e, declaring_tag, field_ty);
        info.place_alignment = u8::try_from(alignment.trailing_zeros() + 1)
            .ok()
            .and_then(NonZeroU8::new);
        _ = self.resolved.members.insert(
            self.expressions.len(),
            super::super::facts::resolved::MemberFacts {
                tag:         id,
                field:       index,
                access_type: field_ty,
                alignment:   u32::try_from(alignment).unwrap_or(1),
                bit_field:   field.width,
            },
        );
        info.bit_field = field.width;
        // TCC gives a bit-field of a type wider than `int` the type `int`
        // when its width fits, as GCC and Clang promote it, only in System
        // V's layout; in Microsoft's it keeps its declared type (TCC's
        // `struct_layout`, `tccgen.c`).
        let record = self.types.tags[declaring_tag];
        let declared_type = self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Tcc
            && record
                .microsoft_layout
                .get()
                .unwrap_or(self.types.target.ms_bitfields)
            && self
                .integer_type(field_ty)
                .is_some_and(|(bits, _)| bits > 32);
        info.promotion_width = field
            .width
            .filter(|_| !declared_type)
            .and_then(|width| u8::try_from(width).ok())
            .and_then(NonZeroU8::new);
        info.register = !indirect && base.register;
        info.static_address = if indirect {
            self.address_value(base)
        } else {
            base.static_address
        };
        info
    }

    /// C99: §6.5.4p2-4, p. 81; PDF p. 93.
    pub(super) fn type_cast(
        &mut self,
        e: &'tu Expression<'tu>,
        target: TypeId,
        operand: ExpressionInfo<'tu>,
    ) -> ExpressionInfo<'tu> {
        let operand = self.resolve_function_value(operand, Some(target));
        let from = self.converted(operand);
        if self.types.unanalyzed(target) || self.types.unanalyzed(from) {
            let ty = self.types.recovery_type(&[target, from]);
            return Self::expression_result(e, ty);
        }
        // GCC's cast to `_Bool` asks for a truth value, as a condition does.
        if self.converts_as_bool(target)
            && self.context.configuration.compiler_identity().rules()
                != crate::configuration::RuleSet::Clang
        {
            self.gcc_address_warning(operand.expression, None);
        }
        // GNU: a structure or union cast to its own type is its value, an
        // rvalue, as GCC accepts it ("ISO C forbids casting nonscalar to
        // the same type" under -pedantic); C99 §6.5.4p2 requires a scalar
        // type otherwise.
        if let TypeKind::Tag(id) = self.types.nodes[self.types.non_atomic(target).index]
            && self.types.tags[id].kind != TagKind::Enum
            && self
                .types
                .composite(
                    self.types.non_atomic(target).unqualified(),
                    self.types.non_atomic(from).unqualified(),
                )
                .is_some()
        {
            self.report_extension(
                crate::configuration::Feature::SameTypeCasts,
                "cast of a structure or union to its own type",
                e.source_vectors,
            );
            let ty = self.types.non_atomic(target).unqualified();
            self.convert(operand.expression, ty, ConversionKind::Assignment);
            return Self::expression_result(e, ty);
        }
        if let TypeKind::Tag(id) = self.types.nodes[target.index]
            && self.types.tags[id].kind == TagKind::Union
        {
            // GNU cast-to-union extension: the target type is a union, not
            // a pointer to one, and the operand has the type of a member,
            // which it initializes in a union rvalue. C99 §6.5.4p2, p. 81;
            // PDF p. 93 requires a scalar or void type, so GCC and Clang
            // report the cast only once a member matches. GCC gives a
            // bit-field narrower than its declared type a type of its own,
            // which no operand has; Clang matches the declared type.
            // <https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html>
            let gcc = self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc;
            let members = self.types.tags[id].members.get();
            let index = members.iter().position(|member| {
                !(gcc
                    && member.width.is_some_and(|width| {
                        self.integer_type(member.ty)
                            .is_some_and(|(bits, _)| width < bits)
                    }))
                    && self
                        .types
                        .composite(member.ty.unqualified(), from.unqualified())
                        .is_some()
            });
            let Some((index, member)) =
                index.and_then(|index| Some((u32::try_from(index).ok()?, members[index])))
            else {
                return self.invalid_expression(e, SemanticErrorKind::InvalidCast);
            };
            // Lowering replays the member a static copy of the union
            // selects; another of the same type may precede it.
            _ = self
                .union_cast_members
                .insert(std::ptr::from_ref(e).addr(), index);
            self.report_extension(
                crate::configuration::Feature::UnionCasts,
                "cast to union",
                e.source_vectors,
            );
            let member_ty = member.ty.unqualified();
            self.convert(operand.expression, member_ty, ConversionKind::Assignment);
            let mut info = Self::expression_result(e, target.unqualified());
            info.operation_type = Some(member_ty);
            return info;
        }
        if self.vector(target).is_some() || self.vector(from).is_some() {
            // C99 §6.5.4p2: a void target also permits discarding a GNU vector.
            if matches!(
                self.types.nodes[target.index],
                TypeKind::Scalar(Scalar::Void)
            ) {
                self.convert(operand.expression, target, ConversionKind::Assignment);
                return Self::expression_result(e, target.unqualified());
            }
            let permitted = |ty| self.vector(ty).is_some() || self.integer_type(ty).is_some();
            if permitted(target)
                && permitted(from)
                && self.vector_width(target) == self.vector_width(from)
            {
                return Self::expression_result(e, target.unqualified());
            }
            return self.vector_error(e);
        }
        let void = matches!(
            self.types.nodes[target.index],
            TypeKind::Scalar(Scalar::Void)
        );
        if !void
            && (!self.scalar_type(target)
                || !self.scalar_type(from)
                || (self.pointer_target(target).is_some()
                    && self.arithmetic(from)
                    && self.integer_type(from).is_none())
                || (self.pointer_target(from).is_some()
                    && self.arithmetic(target)
                    && self.integer_type(target).is_none()))
        {
            if self.void_value(from) {
                return self.void_value_used(e, VoidUse::Cast, target);
            }
            return self.invalid_expression(e, SemanticErrorKind::InvalidCast);
        }
        let nullptr_cast = if self.nullptr_type(target) {
            self.null_pointer_constant(operand)
        } else if self.nullptr_type(from) {
            void || self.pointer_target(target).is_some()
                || self.truth_type(target)
                || self.takes_pointer_truth(target)
        } else {
            true
        };
        if !nullptr_cast {
            return self.invalid_expression(e, SemanticErrorKind::InvalidCast);
        }
        self.pointer_integer_cast_warning(target, from, operand, e.source_vectors);
        self.cast_qual_warning(target, from, e, operand.expression);
        self.function_object_cast(e, target, from, operand);
        self.cast_calling_convention(e, target, from, operand.expression);
        self.convert(operand.expression, target, ConversionKind::Assignment);
        let mut info = Self::expression_result(e, self.rvalue_type(target));
        self.fold_conversion(&mut info, target, operand);
        // Known pointer truth is an accepted arithmetic constant form, but
        // not an integer constant expression. C99 §6.3.1.2p1, p. 43;
        // PDF p. 55; implementation latitude §6.6p10, p. 96; PDF p. 108.
        if (self.truth_type(target) || self.takes_pointer_truth(target))
            && (self.pointer_target(from).is_some() || self.nullptr_type(from))
            && self.address_value(operand)
        {
            let truth = Self::constant_truth(operand).unwrap_or(true);
            info.integer = Some(Integer::int(i128::from(truth)).cast(1, false));
            info.constant = ConstantClass::Arithmetic;
            info.ice = false;
        }
        // GCC folds `__builtin_assoc_barrier` of a constant first.
        if (self.pointer_target(target).is_some() || self.nullptr_type(target))
            && (self.address_value(operand)
                || ((operand.ice || operand.assoc_barrier || operand.folding.exceptional())
                    && operand.integer.is_some()))
        {
            info.constant = ConstantClass::Address;
            info.integer = operand.integer.map(|v| v.cast(64, false));
        }
        // An address cast to an integer type that holds it unchanged stays
        // an address constant, as in GCC and Clang; narrower types would
        // need a truncated relocation. Implementation latitude of C99
        // §6.6p10, p. 96; PDF p. 108.
        if self.pointer_width_integer(target)
            && self.address_value(operand)
            && Self::pointer_value(operand).is_none()
        {
            info.constant = ConstantClass::Address;
        }
        // Clang folds integer-valued pointer casts as an additional constant
        // form, including in ISO modes (§6.6p10). Preserve their non-ICE
        // status so array and integer-constant contexts apply their own policy.
        if self.integer_type(target).is_some() && Self::pointer_value(operand).is_some() {
            info.constant = ConstantClass::Arithmetic;
            info.folding = ConstantFolding::Address;
            info.ice = false;
        }
        // GNU extension: GCC "Labels as Values". A label difference
        // converted to an integer of 32 to 64 bits, no wider than the value
        // it converts, stays a link-time constant, as in Clang.
        if operand.constant == ConstantClass::LabelDifference
            && self.label_difference_fits(target, from)
            && let Some(labels) = self.control.difference_labels(operand.expression)
        {
            info.constant = ConstantClass::LabelDifference;
            self.control.record_difference(e, labels);
        }
        info
    }

    /// Gives `info`, a value of type `target`, the folded value of
    /// `operand` converted to it: an integer truncated or truth-converted,
    /// a floating value rounded to the target's format, and the arithmetic
    /// constant class when the operand has it. A cast and the value a
    /// scalar compound literal stores share it.
    /// C99: §6.3.1.2-§6.3.1.5, pp. 43-44; PDF pp. 55-56.
    pub(in crate::translation_phases::semantic_analysis) fn fold_conversion(
        &mut self,
        info: &mut ExpressionInfo<'tu>,
        target: TypeId,
        operand: ExpressionInfo<'tu>,
    ) {
        info.unfolded_binary128 = operand.unfolded_binary128;
        let mut immediate = operand.expression;
        while let ExpressionType::Parenthesized { expression } = immediate.kind {
            immediate = expression;
        }
        // A decimal value, or a constant converted to a decimal type, folds
        // with libgcc's conversions. C23 §6.6p8: a decimal floating
        // constant is a floating constant, which an integer constant
        // expression may cast to an integer type.
        if operand.decimal().is_some()
            || (self.decimal_format(target).is_some()
                && operand.constant == ConstantClass::Arithmetic)
        {
            info.constant = ConstantClass::Arithmetic;
            self.convert_decimal(operand, target, info);
            info.ice = info.integer.is_some()
                && info.folding != ConstantFolding::Overflow
                && (operand.ice
                    || matches!(immediate.kind, ExpressionType::Constant(Constant::Float(_))));
            return;
        }
        // A floating value out of the integer's range folds to the value GCC
        // and Clang store for it, which is no integer constant expression.
        let mut overflow = false;
        if let Some((bits, signed)) = self.integer_type(target) {
            info.integer = if let ExpressionType::Constant(Constant::Float(value)) = immediate.kind
            {
                self.saturated_float_cast(target, value, None)
                    .map(|(value, out_of_range)| {
                        overflow = out_of_range;
                        value
                    })
            } else {
                operand.integer.map(|v| {
                    if self.converts_by_truth(target) {
                        Integer::int(i128::from(!v.is_zero())).cast(1, false)
                    } else {
                        self.wide.convert(v, bits, signed)
                    }
                })
            };
            // C23 §6.6p8: a named constant of arithmetic type may be the
            // immediate operand of a cast too.
            info.ice = operand.ice
                || matches!(immediate.kind, ExpressionType::Constant(Constant::Float(_)))
                || (self.named_cast_operand(immediate) && operand.floating().is_some());
            if !info.ice && operand.floating().is_some() && self.constant_place(immediate).is_some()
            {
                info.folding = ConstantFolding::NamedCast;
            }
        }
        if operand.floating().is_some()
            && let Some(value) = self.floating_value(operand)
            && self.integer_type(target).is_some()
        {
            info.integer = if self.converts_by_truth(target) {
                Some(Integer::int(i128::from(value.truth())).cast(1, false))
            } else {
                self.saturated_float_cast(target, FloatTokenType::LongDouble(value.real), None)
                    .map(|(value, out_of_range)| {
                        overflow = out_of_range;
                        value
                    })
            };
        }
        if overflow {
            info.ice = false;
            info.folding = ConstantFolding::Overflow;
        }
        if self.arithmetic(target) && self.integer_type(target).is_none() {
            info.set_floating(if self.unrounded_half_cast(operand, target) {
                // A complex operand gives its real part.
                operand
                    .floating()
                    .map(|value| super::super::Floating::real(value.real))
            } else {
                self.converted_floating(operand, target)
            });
        }
        if self.arithmetic(target) && operand.constant == ConstantClass::Arithmetic {
            info.constant = ConstantClass::Arithmetic;
            self.convert_binary128(operand, target, info);
        }
        if info.unfolded_binary128 {
            info.integer = None;
            info.set_floating(None);
            info.ice = false;
        }
    }

    /// C99: §6.5.3.4p1-5, p. 80; PDF p. 92.
    /// Alignment: C11 §6.5.3.4p3, p. 90; PDF p. 108 (extension in C99).
    pub(super) fn type_sizeof(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        bit_field: Option<u32>,
        align: bool,
    ) -> ExpressionInfo<'tu> {
        if self.types.unanalyzed(ty) {
            let ty = self.types.recovery_type(&[ty]);
            return Self::expression_result(e, ty);
        }
        let gnu = (self.context.configuration.gnu_extensions()
            || self.context.configuration.compiler_extensions())
            && matches!(
                self.types.nodes[ty.index],
                TypeKind::Scalar(Scalar::Void) | TypeKind::Function { .. }
            );
        if gnu && !align && bit_field.is_none() && self.context.configuration.compiler_extensions()
        {
            self.report_extension(
                crate::configuration::Feature::VoidPointerArithmetic,
                "sizeof of void or a function",
                e.source_vectors,
            );
        }
        // `void` has size 1 for GNU pointer arithmetic, also in ISO modes,
        // as Clang accepts it with `-Wpointer-arith` off. GNU extension: GCC
        // "Pointer Arith".
        let gnu = gnu
            || (bit_field.is_none() && !align && self.void_type(ty) && {
                self.report_extension(
                    crate::configuration::Feature::VoidPointerArithmetic,
                    "sizeof of void",
                    e.source_vectors,
                );
                self.context
                    .configuration
                    .accepts(crate::configuration::Feature::VoidPointerArithmetic)
            });
        if bit_field.is_some() || (!gnu && !self.complete_object(ty)) {
            return self.invalid_expression(e, SemanticErrorKind::InvalidSizeof);
        }
        let result = self.types.scalar(self.types.target.size_t);
        let mut info = Self::expression_result(e, result);
        let value = if align && matches!(self.types.nodes[ty.index], TypeKind::Function { .. }) {
            // GNU extension: GCC gives a function type the alignment 1 of
            // its GNU size, and Clang 4.
            Some(
                match self.context.configuration.function_alignment_rules() {
                    | crate::configuration::RuleSet::Gcc => 1,
                    | crate::configuration::RuleSet::Clang => 4,
                },
            )
        } else if align {
            self.types.alignment(ty)
        } else {
            self.types.layout(ty).map(|layout| layout.size)
        };
        if let Some(value) = value.or_else(|| gnu.then_some(1)) {
            // A value of `size_t`, 32 bits wide on wasm32.
            // C99: §6.5.3.4 paragraph 4, p. 80; PDF p. 92.
            info.integer = Some(Integer {
                value:  i128::from(value),
                bits:   self.integer_type(result).map_or(64, |(bits, _)| bits),
                signed: false,
                wide:   None,
            });
            info.ice = true;
            info.constant = ConstantClass::Arithmetic;
        }
        info
    }

    pub(super) fn retain_expression(&mut self, mut info: ExpressionInfo<'tu>) {
        let key = std::ptr::from_ref(info.expression).addr();
        if self.expression_indices.contains_key(&key) {
            return;
        }
        self.constrain_constant(&mut info);
        _ = self.expression_indices.insert(key, self.expressions.len());
        self.implicit_conversions
            .remember(key, self.expressions.len());
        // Call and builtin-instance facts precede their effect summaries.
        self.retain_designation(info);
        let effects = self.summarize_effects(info);
        if self
            .expression_actions
            .get(&key)
            .is_some_and(|site| !site.operand_evaluations.is_empty() || !site.bounds.is_empty())
            && !effects[0].is_empty()
        {
            // Written type-site effects prohibit folding the enclosing value;
            // an empty action list preserves its existing constant eligibility.
            info.ice = false;
            info.integer = None;
            info.set_floating(None);
            info.set_binary128(None);
            info.constant = ConstantClass::None;
        }
        _ = self.retain_effect_recipes(info, effects);
        info.elided = self.functions.elided;
        // A runtime query value reaches the operators evaluated around it,
        // but not a `sizeof` or `_Alignof`, whose value is a constant.
        if !matches!(
            info.expression.kind,
            ExpressionType::SizeofExpr(_)
                | ExpressionType::SizeofType(_)
                | ExpressionType::AlignofExpr(_)
                | ExpressionType::AlignofType(_)
        ) {
            let record = |child: &Expression<'tu>| {
                self.expression_indices
                    .get(&std::ptr::from_ref(child).addr())
                    .map(|&index| self.expressions[index])
            };
            // A `__builtin_constant_p` evaluates nothing of its operand, so
            // its own mark says whether it is answered late; a late query
            // in its operand is computed only for an outer query that is.
            // Whether this is such a call is asked only of a parent of one.
            let expression = info.expression;
            let mut query = None;
            let mut take = |child: &'tu Expression<'tu>| {
                let child = record(child);
                info.runtime_query |= child.is_some_and(|child| child.runtime_query);
                info.late_query |= child.is_some_and(|child| child.late_query)
                    && !*query.get_or_insert_with(|| self.constant_query_call(expression));
                info.assoc_barrier |= child.is_some_and(|child| child.assoc_barrier);
            };
            // A folded `__builtin_expect` never evaluates its expected
            // value, so only its value operand can be answered late.
            match info.expression.kind {
                | ExpressionType::Call { arguments, .. }
                    if self.resolved.folded_expectation(info.expression) =>
                    take(arguments.as_slice()[0]),
                | _ =>
                    super::super::emission::expression_children(self.scratch, info.expression, take),
            }
            // A constant condition evaluates only its selected arm (C99
            // §6.5.15p4), as GCC folds `1 ? 2 : __builtin_assoc_barrier (3)`.
            if let ExpressionType::Conditional(conditional) = info.expression.kind
                && let Some(condition) = record(conditional.condition_expression)
                && let Some(truth) = Self::constant_truth(condition)
            {
                let selected = if truth {
                    conditional.then_expression
                } else {
                    conditional.else_expression
                };
                info.assoc_barrier = condition.assoc_barrier
                    || record(selected).is_some_and(|selected| selected.assoc_barrier);
            }
        }
        self.expressions.push(info);
    }

    pub(in crate::translation_phases::semantic_analysis) fn expression_info(
        &self,
        e: &'tu Expression<'tu>,
    ) -> ExpressionInfo<'tu> {
        self.expression_indices
            .get(&std::ptr::from_ref(e).addr())
            .map_or_else(
                || Self::expression_result(e, self.types.unknown()),
                |&i| self.expressions[i],
            )
    }

    /// Groups the conversion records by expression with a stable counting
    /// sort into the translation-unit arena, so each expression owns one
    /// contiguous run in the order its conversions were applied, and
    /// releases the unsorted records. Records whose operand has no
    /// retained result, which only recovered syntax produces, follow every
    /// run. The identity map is built in the translation-unit arena and
    /// retained as it is.
    /// C99: §6.3, pp. 42-48; PDF pp. 54-60 (conversions applied in order).
    pub(in crate::translation_phases::semantic_analysis) fn retain_expression_index(
        &mut self,
    ) -> ExpressionIndex<'tu> {
        let tu = self.context.tu_arena();
        let count = self.expressions.len();
        let owner = |conversion: &Conversion<'tu>| {
            self.expression_indices
                .get(&std::ptr::from_ref(conversion.expression).addr())
                .copied()
                .unwrap_or(count)
        };
        // Bucket `count` holds the records without a retained owner.
        let mut next = ArenaVec::new_in(self.scratch);
        next.resize(count + 2, 0_usize);
        for conversion in &self.conversions {
            next[owner(conversion) + 1] += 1;
        }
        for bucket in 1..next.len() {
            next[bucket] += next[bucket - 1];
        }
        let conversion_starts = tu.alloc_slice_copy(&next[..=count]);
        let mut order = ArenaVec::new_in(self.scratch);
        order.resize(self.conversions.len(), 0_usize);
        for (record, conversion) in self.conversions.iter().enumerate() {
            let slot = &mut next[owner(conversion)];
            order[*slot] = record;
            *slot += 1;
        }
        let conversions =
            tu.alloc_slice_fill_iter(order.iter().map(|&record| self.conversions[record]));
        // Nothing reads the records after this; a table of a mebibyte or
        // more returns its memory as it is dropped.
        self.conversions = ArenaVec::new_in(self.scratch);
        ExpressionIndex {
            conversions,
            conversion_starts,
        }
    }

    pub(in crate::translation_phases::semantic_analysis) fn expression_result(
        e: &'tu Expression<'tu>,
        ty: TypeId,
    ) -> ExpressionInfo<'tu> {
        ExpressionInfo {
            expression: e,
            selected_expression: None,
            elided: false,
            runtime_query: false,
            late_query: false,
            assoc_barrier: false,
            place_alignment: None,
            ty,
            operation_type: None,
            category: ValueCategory::Rvalue,
            binding: None,
            bit_field: None,
            promotion_width: None,
            register: false,
            vector_role: super::VectorRole::None,
            reverse_storage: super::ReverseStorage::NONE,
            static_address: false,
            unfolded_binary128: false,
            folded: None,
            integer: None,
            ice: false,
            constant: ConstantClass::None,
            folding: ConstantFolding::Permitted,
        }
    }

    /// C99: §6.3.2.1p1, p. 46; PDF p. 58. A structure/union containing
    /// const members is not modifiable; arrays and incomplete types are
    /// excluded.
    pub(in crate::translation_phases::semantic_analysis) fn object_category(
        &mut self,
        ty: TypeId,
    ) -> ValueCategory {
        if self.complete_object(ty)
            && !matches!(self.types.nodes[ty.index], TypeKind::Array(..))
            && !self.contains_const(ty)
        {
            ValueCategory::ModifiableLvalue
        } else {
            ValueCategory::Lvalue
        }
    }

    /// Whether the TCC identity writes through `target`, an lvalue C does
    /// not let the operator `e` modify, as TCC does rather than refusing
    /// it: TCC stores to any complete object that is not an array, with
    /// its warning "assignment of read-only location" when the object's
    /// type is const-qualified and silently when only a member is (a
    /// structure with a const member assigned whole). An array, a
    /// function or an incomplete object stays an error.
    fn tcc_writes_read_only(
        &mut self,
        e: &'tu Expression<'tu>,
        target: &ExpressionInfo<'tu>,
    ) -> bool {
        if self.context.configuration.compiler_identity()
            != crate::configuration::CompilerIdentity::Tcc
            || target.category != ValueCategory::Lvalue
            || !self.complete_object(target.ty)
            || matches!(self.types.nodes[target.ty.index], TypeKind::Array(..))
        {
            return false;
        }
        if target.ty.qualifiers.contains(TypeQualifiers::CONST) {
            self.error(
                SemanticErrorKind::ReadOnlyLocation,
                e.operator_source_vectors.unwrap_or(e.source_vectors),
                None,
                None,
            );
        }
        true
    }

    /// Checks recursive const membership when classifying modifiable lvalues.
    /// C99: §6.3.2.1 paragraph 1, p. 46; PDF p. 58.
    pub(in crate::translation_phases::semantic_analysis) fn contains_const(
        &mut self,
        ty: TypeId,
    ) -> bool {
        let mut pending = ArenaVec::new_in(self.scratch);
        pending.push((ty, false));
        while let Some((current, ready)) = pending.pop() {
            if !ready && self.const_members.contains_key(&current.index) {
                continue;
            }
            if ready {
                let value = match self.types.nodes[current.index] {
                    | TypeKind::Array(element, _) =>
                        element.qualifiers.contains(TypeQualifiers::CONST)
                            || self
                                .const_members
                                .get(&element.index)
                                .copied()
                                .unwrap_or(false),
                    | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum =>
                        self.types.tags[id].members.get().iter().any(|m| {
                            m.ty.qualifiers.contains(TypeQualifiers::CONST)
                                || self
                                    .const_members
                                    .get(&m.ty.index)
                                    .copied()
                                    .unwrap_or(false)
                        }),
                    | _ => false,
                };
                _ = self.const_members.insert(current.index, value);
            } else {
                // A provisional answer ends a cycle through an invalid
                // self-containing record.
                _ = self.const_members.insert(current.index, false);
                pending.push((current, true));
                match self.types.nodes[current.index] {
                    | TypeKind::Array(element, _) => pending.push((element, false)),
                    | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum => {
                        for member in self.types.tags[id].members.get() {
                            pending.push((member.ty, false));
                        }
                    },
                    | _ => {},
                }
            }
        }
        ty.qualifiers.contains(TypeQualifiers::CONST)
            || self.const_members.get(&ty.index).copied().unwrap_or(false)
    }

    /// C99: §6.2.5p22, p. 36; PDF p. 48; §6.7.5.2p1, p. 116; PDF p. 128.
    pub(in crate::translation_phases::semantic_analysis) fn complete_object(
        &self,
        ty: TypeId,
    ) -> bool {
        self.types.complete_object(ty)
    }

    /// Classifies integer and floating types as arithmetic types; the
    /// decimal floating types are real floating types.
    /// C99: §6.2.5 paragraph 18, p. 35; PDF p. 47. C23: §6.2.5 paragraph
    /// 14, p. 40; PDF p. 53.
    pub(in crate::translation_phases::semantic_analysis) fn arithmetic(&self, ty: TypeId) -> bool {
        let ty = self.types.non_atomic(ty);
        self.integer_type(ty).is_some()
            || matches!(self.types.nodes[ty.index], TypeKind::Decimal(_))
            || matches!(self.types.nodes[ty.index], TypeKind::Scalar(s) if s != Scalar::Void)
    }

    /// Classifies integer and real floating types for relational operators.
    /// C99: §6.2.5 paragraph 17, p. 35; PDF p. 47.
    pub(in crate::translation_phases::semantic_analysis) fn real(&self, ty: TypeId) -> bool {
        self.integer_type(ty).is_some()
            || matches!(
                self.types.nodes[ty.index],
                TypeKind::Scalar(s) if s.floating() && !s.complex()
            )
            || self.decimal_format(ty).is_some()
    }

    /// Classifies arithmetic and pointer types as scalar types.
    /// C99: §6.2.5 paragraph 21, p. 36; PDF p. 48.
    pub(in crate::translation_phases::semantic_analysis) fn scalar_type(&self, ty: TypeId) -> bool {
        self.arithmetic(ty) || self.pointer_target(ty).is_some() || self.nullptr_type(ty)
    }

    /// Pointer arithmetic needs a complete object type (§6.5.6p2); an
    /// unanalyzed target, such as a GNU vector, is not checked.
    /// C99: §6.5.6 paragraphs 2-3, pp. 82-83; PDF pp. 94-95.
    /// Whether a label difference of type `from` can convert to `target` and
    /// remain a link-time constant. Clang accepts an integer of 32 to 64
    /// bits (the x86-64 pointer width) that is no wider than `from`, so a
    /// difference that was narrowed cannot widen again; `_Bool`, 128-bit
    /// integers and narrower types are refused. GNU extension: GCC "Labels as
    /// Values".
    pub(in crate::translation_phases::semantic_analysis) fn label_difference_fits(
        &self,
        target: TypeId,
        from: TypeId,
    ) -> bool {
        let bits = |ty| {
            self.integer_type(ty).filter(|_| {
                !matches!(
                    self.types.nodes[self.types.non_atomic(ty).index],
                    TypeKind::Scalar(Scalar::Bool)
                )
            })
        };
        match (bits(target), bits(from)) {
            | (Some((target, _)), Some((from, _))) => (32..=64).contains(&target) && target <= from,
            | _ => false,
        }
    }

    /// Whether a pointer to `target` supports addition, subtraction and
    /// increments: a complete object type, or `void` as a GNU extension.
    /// C99: §6.5.6p2-3, p. 82; PDF p. 94; GNU extension: GCC "Pointer Arith".
    fn pointer_arithmetic_target(&self, target: TypeId) -> bool {
        self.complete_object(target)
            || self.types.unanalyzed(target)
            || ((self.void_type(target)
                || matches!(self.types.nodes[target.index], TypeKind::Function { .. }))
                && self
                    .context
                    .configuration
                    .accepts(crate::configuration::Feature::VoidPointerArithmetic))
    }

    /// Reports arithmetic on void or function pointers under the extension
    /// policy; their element size is 1. GNU extension: GCC "Pointer Arith",
    /// <https://gcc.gnu.org/onlinedocs/gcc/Pointer-Arith.html>.
    fn report_void_arithmetic(&mut self, e: &'tu Expression<'tu>, target: TypeId) {
        if self.void_type(target)
            || matches!(self.types.nodes[target.index], TypeKind::Function { .. })
        {
            self.report_extension(
                crate::configuration::Feature::VoidPointerArithmetic,
                if self.void_type(target) {
                    "arithmetic on a pointer to void"
                } else {
                    "arithmetic on a pointer to function"
                },
                e.source_vectors,
            );
        }
    }

    /// The size pointer arithmetic on a pointer to `target` steps by: the
    /// layout's size, or 1 for `void` under the GNU extension.
    /// GNU extension: GCC "Pointer Arith".
    pub(in crate::translation_phases::semantic_analysis) fn arithmetic_size(
        &self,
        target: TypeId,
    ) -> Option<u64> {
        if self.void_type(target)
            || matches!(self.types.nodes[target.index], TypeKind::Function { .. })
        {
            return self
                .context
                .configuration
                .accepts(crate::configuration::Feature::VoidPointerArithmetic)
                .then_some(1);
        }
        self.types.layout(target).map(|layout| layout.size)
    }

    /// C23: §7.21.2p2, p. 316; PDF p. 329: the null pointer type is
    /// distinct from ordinary pointer and arithmetic types.
    pub(in crate::translation_phases::semantic_analysis) fn nullptr_type(
        &self,
        ty: TypeId,
    ) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(ty).index],
            TypeKind::Nullptr
        )
    }

    /// An immediately enclosing address operator cancels indirection, even
    /// through parentheses. Pending expression completions are its ancestors.
    /// C99: §6.5.3.2p3, pp. 78-79; PDF pp. 90-91.
    fn indirection_cancelled(&self, mut expression: &'tu Expression<'tu>) -> bool {
        for work in self.work.iter().rev() {
            let Work::ExpressionDone(parent) = work else {
                continue;
            };
            match parent.kind {
                | ExpressionType::Parenthesized { expression: child }
                    if std::ptr::eq(child, expression) =>
                    expression = parent,
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } => return std::ptr::eq(operand_expression, expression),
                | _ => return false,
            }
        }
        false
    }

    fn void_type(&self, ty: TypeId) -> bool {
        matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void))
    }

    /// Whether `ty` is an integer type exactly as wide as a pointer, which
    /// can hold an address constant as a relocation (GCC and Clang accept
    /// one there in a static initializer).
    /// C99: §6.3.2.3 paragraph 6, p. 47; PDF p. 59; §6.6 paragraph 10,
    /// p. 96; PDF p. 108.
    pub(in crate::translation_phases::semantic_analysis) fn pointer_width_integer(
        &self,
        ty: TypeId,
    ) -> bool {
        self.integer_type(ty)
            .is_some_and(|(bits, _)| u64::from(bits) == self.types.target.pointer.size * 8)
    }

    pub(in crate::translation_phases::semantic_analysis) fn pointer_target(
        &self,
        ty: TypeId,
    ) -> Option<TypeId> {
        let ty = self.types.non_atomic(ty);
        if let TypeKind::Pointer(target) = self.types.nodes[ty.index] {
            Some(target)
        } else {
            None
        }
    }

    pub(in crate::translation_phases::semantic_analysis) fn convert(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        kind: ConversionKind,
    ) {
        self.resolved.conversion(e, ty, kind);
        self.conversions.push(Conversion {
            expression: e,
            ty,
            kind,
        });
    }

    /// C99: §6.3.2.1p2-4, p. 46; PDF p. 58.
    pub(in crate::translation_phases::semantic_analysis) fn converted(
        &mut self,
        info: ExpressionInfo<'tu>,
    ) -> TypeId {
        let info = if matches!(self.types.nodes[info.ty.index], TypeKind::Function { .. })
            && self.function_extensions.value(info.expression).is_none()
        {
            let resolved = self.resolve_function_value(info, None);
            if resolved
                .binding
                .is_some_and(|binding| self.overload_previous.contains_key(&binding))
                && self
                    .function_extensions
                    .value(resolved.expression)
                    .is_none()
                && !self.types.unanalyzed(resolved.ty)
            {
                self.error(
                    SemanticErrorKind::AmbiguousOverload,
                    resolved.expression.source_vectors,
                    resolved
                        .binding
                        .map(|binding| self.bindings[binding].name.name),
                    None,
                );
                return self.types.unknown();
            }
            resolved
        } else {
            info
        };
        let (ty, kind) = self.value_conversion(info);
        // C99 §6.3.2.1p2, p. 46; PDF p. 58: an incomplete structure, union
        // or enumeration lvalue has no value to load.
        if matches!(kind, Some(ConversionKind::Lvalue))
            && let TypeKind::Tag(id) = self.types.nodes[ty.index]
            && !self.types.tags[id].complete.get()
        {
            self.error(
                SemanticErrorKind::IncompleteValue,
                info.expression.source_vectors,
                None,
                None,
            );
            return self.types.unknown();
        }
        // C99 §6.3.2.1p3, p. 46; PDF p. 58: converting an array of
        // register storage to a pointer is undefined; GCC and Clang reject
        // it as taking the register object's address. Clang checks only a
        // register array named directly, so an array member of a register
        // structure, or a parenthesized name, decays there; GCC rejects
        // those too. The pointer still types what uses it.
        if matches!(kind, Some(ConversionKind::ArrayDecay)) {
            self.reverse_array_decay(info);
            self.retain_subobject_extent(
                info.expression,
                info.expression,
                crate::translation_phases::semantic_analysis::object_sizes::Formation::Decay,
            );
        }
        if matches!(kind, Some(ConversionKind::ArrayDecay))
            && info.register
            && (self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc
                || matches!(info.expression.kind, ExpressionType::Identifier(_)))
        {
            self.error(
                SemanticErrorKind::RegisterArrayAddress,
                info.expression.source_vectors,
                None,
                None,
            );
        }
        if let Some(kind) = kind {
            self.convert(info.expression, ty, kind);
        }
        ty
    }

    /// Determines the value type without recording a second conversion for
    /// an already-converted expression statement's tail.
    /// C99: §6.3.2.1p2-4, p. 46; PDF p. 58.
    pub(in crate::translation_phases::semantic_analysis) fn value_conversion(
        &mut self,
        info: ExpressionInfo<'tu>,
    ) -> (TypeId, Option<ConversionKind>) {
        match self.types.nodes[info.ty.index] {
            | TypeKind::Array(element, _) => (
                self.types.intern(TypeKind::Pointer(element)),
                Some(ConversionKind::ArrayDecay),
            ),
            | TypeKind::Function { .. } => (
                self.types.intern(TypeKind::Pointer(info.ty)),
                Some(ConversionKind::FunctionDecay),
            ),
            // GNU: the value of a `hardbool` type is that of `_Bool`, checked
            // to be one of the type's two patterns (`hardbool.rs`).
            | _ if self.types.hardbool(info.ty).is_some() => (
                self.types.scalar(Scalar::Bool),
                Some(
                    if matches!(
                        info.category,
                        ValueCategory::Lvalue | ValueCategory::ModifiableLvalue
                    ) {
                        ConversionKind::Lvalue
                    } else {
                        ConversionKind::Arithmetic
                    },
                ),
            ),
            | _ if matches!(
                info.category,
                ValueCategory::Lvalue | ValueCategory::ModifiableLvalue
            ) =>
                (
                    self.types.non_atomic(info.ty).unqualified(),
                    Some(ConversionKind::Lvalue),
                ),
            | _ => (info.ty.unqualified(), None),
        }
    }

    /// C99: §6.3.1.1p2, pp. 42-43; PDF pp. 54-55. Bit-field width can promote
    /// an unsigned int field to int when all its values fit. Clang's
    /// storage-only `__fp16` promotes to `float` the same way. A bit-precise
    /// type, even a bit-field's, keeps its type.
    /// C23: §6.3.1.1 paragraph 2, pp. 46-47; PDF pp. 59-60.
    pub(in crate::translation_phases::semantic_analysis) fn promote(
        &mut self,
        info: ExpressionInfo<'tu>,
        ty: TypeId,
    ) -> TypeId {
        self.promote_width(info.promotion_width, ty)
    }

    /// [`Self::promote`] of a value of type `ty` that is a bit-field of
    /// `promotion_width` bits, or no bit-field.
    pub(in crate::translation_phases::semantic_analysis) fn promote_width(
        &mut self,
        promotion_width: Option<NonZeroU8>,
        ty: TypeId,
    ) -> TypeId {
        if self.storage_half(ty) {
            return self.types.scalar(Scalar::Float);
        }
        // GNU: a hardbool value is a `_Bool` (`attributes/hardbool.rs`).
        if self.types.hardbool(ty).is_some() {
            return self.types.scalar(Scalar::Int);
        }
        if matches!(self.types.nodes[ty.index], TypeKind::BitInt { .. }) {
            return ty.unqualified();
        }
        // An enumeration promotes as its compatible type does, a bit-field
        // as one of that type and width does (§6.3.1.1p1-2; C23
        // §6.7.3.3p16): to int when narrow or of a type below int (packed,
        // or a C23 fixed underlying type), and under GCC's identity to a
        // type of its own width when wider than int.
        if let TypeKind::Tag(id) = self.types.nodes[ty.index]
            && self.types.tags[id].kind == TagKind::Enum
        {
            let compatible = self.types.scalar(self.types.tags[id].compatible.get());
            return self.promote_width(promotion_width, compatible);
        }
        // GCC gives a bit-field wider than int but narrower than its declared
        // type a type of its own width, which converts as `_BitInt(N)` does:
        // `u40 + 1` wraps at 40 bits, and `u40 + 1ull` is 64-bit. Clang,
        // TCC and MSVC promote it to the declared type, so this follows the
        // GCC identity itself, not GCC's rule set.
        // C99: §6.7.2.1p4, p. 101; PDF p. 113 (implementation-defined
        // bit-field types). C23: §6.3.1.8p1 (bit-precise conversions).
        if let Some(width) = promotion_width.map(|width| u32::from(width.get()))
            && width > 32
            && self.context.configuration.compiler_identity()
                == crate::configuration::CompilerIdentity::Gcc
            && let Some((bits, signed)) = self.integer_type(ty)
            && width < bits
            && !matches!(self.types.nodes[ty.index], TypeKind::BitInt { .. })
        {
            return self.types.intern(TypeKind::BitInt { width, signed });
        }
        // Clang's implementation-defined extended bit-field promotions.
        // C99: §6.3.1.1p2, p. 42; PDF p. 54; §6.7.2.1p4, p. 101; PDF p. 113.
        if let Some(width) = promotion_width.map(NonZeroU8::get)
            && width <= 32
            && matches!(
                self.types.nodes[ty.index],
                TypeKind::Scalar(
                    Scalar::Long
                        | Scalar::UnsignedLong
                        | Scalar::LongLong
                        | Scalar::UnsignedLongLong
                        | Scalar::Int128
                        | Scalar::UnsignedInt128
                )
            )
        {
            let unsigned = width == 32 && self.integer_type(ty).is_some_and(|(_, signed)| !signed);
            return self.types.scalar(if unsigned {
                Scalar::UnsignedInt
            } else {
                Scalar::Int
            });
        }
        if self.integer_type(ty).is_some_and(|(bits, _)| bits < 32)
            || (promotion_width.is_some_and(|width| width.get() < 32)
                && matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Scalar(Scalar::Int | Scalar::UnsignedInt | Scalar::Bool)
                ))
        {
            self.types.scalar(Scalar::Int)
        } else {
            ty.unqualified()
        }
    }

    /// Folds `+`, `-`, `*` and `/` of two GNU complex integer constants of
    /// type `ty`, whose exact parts the floating carrier holds, wrapping
    /// each step to the parts' width as the run-time operation does; a
    /// quotient uses the identity's formula (GCC dividing each part by a
    /// real divisor, Clang taking it as `c + 0i`), and a zero divisor does
    /// not fold.
    /// GNU extension: GCC manual, "Complex Numbers".
    fn complex_integer_binary(
        &self,
        op: BinaryOperator,
        left: super::super::Floating,
        right: super::super::Floating,
        ty: TypeId,
        real_divisor: bool,
    ) -> Option<super::super::Floating> {
        use BinaryOperator as B;
        let TypeKind::Scalar(scalar) = self.types.nodes[self.types.non_atomic(ty).index] else {
            return None;
        };
        let (bits, signed) = self.types.target.integer(scalar.real_type())?;
        let wrap = |value: i128| Integer::int(value).cast(bits, signed).value;
        let part = |value: crate::float_parsing::LongDouble| {
            crate::float_parsing::bits::to_integer(&value, 128, true).map(u128::cast_signed)
        };
        let [a, b, c, d] = [
            part(left.real)?,
            part(left.imag)?,
            part(right.real)?,
            part(right.imag)?,
        ];
        let mul = |x: i128, y: i128| wrap(x.wrapping_mul(y));
        let add = |x: i128, y: i128| wrap(x.wrapping_add(y));
        let sub = |x: i128, y: i128| wrap(x.wrapping_sub(y));
        let div = |x: i128, y: i128| (y != 0).then(|| wrap(x.wrapping_div(y)));
        let gcc = self.context.configuration.complex_integer_rules()
            == crate::configuration::RuleSet::Gcc;
        let [real, imaginary] = match op {
            | B::Addition => [add(a, c), add(b, d)],
            | B::Subtraction => [sub(a, c), sub(b, d)],
            | B::Multiplication => [sub(mul(a, c), mul(b, d)), add(mul(a, d), mul(b, c))],
            // GCC divides each part by a real divisor; Clang's formula
            // takes it as `c + 0i` below.
            | B::Division if real_divisor && gcc => [div(a, c)?, div(b, c)?],
            | B::Division if gcc => {
                // GCC's `expand_complex_div_wide`; see lowering's
                // `gcc_integer_quotient`.
                if wrap(c.abs()) < wrap(d.abs()) {
                    let ratio = div(c, d)?;
                    let total = add(mul(c, ratio), d);
                    [
                        div(add(mul(a, ratio), b), total)?,
                        div(sub(mul(b, ratio), a), total)?,
                    ]
                } else {
                    let ratio = div(d, c)?;
                    let total = add(mul(d, ratio), c);
                    [
                        div(add(mul(b, ratio), a), total)?,
                        div(sub(b, mul(a, ratio)), total)?,
                    ]
                }
            },
            | B::Division => {
                let total = add(mul(c, c), mul(d, d));
                [
                    div(add(mul(a, c), mul(b, d)), total)?,
                    div(sub(mul(b, c), mul(a, d)), total)?,
                ]
            },
            | _ => return None,
        };
        Some(super::super::Floating {
            real: self.integer_value(Integer::int(real), crate::ir::Type::F80)?,
            imag: self.integer_value(Integer::int(imaginary), crate::ir::Type::F80)?,
        })
    }

    /// C99: §6.3.1.8p1, pp. 44-45; PDF pp. 56-57. Preserve ranks even
    /// when long and long long have the same LP64 width.
    pub(in crate::translation_phases::semantic_analysis) fn common_arithmetic(
        &mut self,
        left: ExpressionInfo<'tu>,
        right: ExpressionInfo<'tu>,
        lt: TypeId,
        rt: TypeId,
    ) -> TypeId {
        let lt = self.promote(left, lt);
        let rt = self.promote(right, rt);
        // C23 §6.3.1.8p1: a decimal operand takes the wider decimal type,
        // to which an integer operand converts.
        match self.decimal_common(lt, rt) {
            | Some(Ok(ty)) => {
                self.convert(left.expression, ty, ConversionKind::Arithmetic);
                self.convert(right.expression, ty, ConversionKind::Arithmetic);
                return ty;
            },
            | Some(Err(other)) => {
                self.error(
                    SemanticErrorKind::MixedDecimalOperands(other),
                    left.expression.source_vectors,
                    None,
                    None,
                );
                return self.types.unknown();
            },
            | None => {},
        }
        // A bit-precise type takes part as an integer type, which `int`
        // stands for in choosing a floating type.
        let bit_int = |ty: TypeId| matches!(self.types.nodes[ty.index], TypeKind::BitInt { .. });
        let (lb, rb) = (bit_int(lt), bit_int(rt));
        let ls = self.scalar_representation(lt).or(lb.then_some(Scalar::Int));
        let rs = self.scalar_representation(rt).or(rb.then_some(Scalar::Int));
        let (Some(ls), Some(rs)) = (ls, rs) else {
            return self.types.unknown();
        };
        // C23 §H.4.3p1: within one precision, an interchange type is
        // chosen over a standard type, and that over an extended type.
        let long_double_class = self.types.target.long_double_class();
        let float_rank = |s: Scalar| s.floating_rank(long_double_class);
        let rank = float_rank(ls).max(float_rank(rs));
        let complex = ls.complex() || rs.complex();
        if rank == 0 && (lb || rb) {
            let ty = self.bit_int_common(lt, rt);
            self.convert(left.expression, ty, ConversionKind::Arithmetic);
            self.convert(right.expression, ty, ConversionKind::Arithmetic);
            return ty;
        }
        let scalar = if rank != 0 {
            let real = if float_rank(ls) >= float_rank(rs) {
                ls
            } else {
                rs
            }
            .real_type();
            if complex { real.complex_type() } else { real }
        } else {
            // A complex integer operand takes part through its real type,
            // which is not promoted: `_Complex char + _Complex char` has
            // type `_Complex char`, as in GCC and Clang (GNU extension: GCC
            // manual, "Complex Numbers").
            let (ls, rs) = (ls.real_type(), rs.real_type());
            let rank = |s| match s {
                | Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar => -1,
                | Scalar::Short | Scalar::UnsignedShort => 0,
                | Scalar::Long | Scalar::UnsignedLong => 2,
                | Scalar::LongLong | Scalar::UnsignedLongLong => 3,
                | Scalar::Int128 | Scalar::UnsignedInt128 => 4,
                | _ => 1,
            };
            let unsigned = |s| {
                self.types
                    .target
                    .integer(s)
                    .is_some_and(|(_, signed)| !signed)
            };
            // Of two operands of equal rank, the unsigned one's type is
            // the common type (§6.3.1.8p1): plain `char` where it is
            // unsigned. Two complex integer parts of equal rank and
            // signedness (`_Complex signed char` and `_Complex char`) give
            // Clang the left operand's, and GCC the left's only if it is
            // unsigned (its `c_common_type`), else the right's.
            let right_first = rank(ls) == rank(rs)
                && if self.context.configuration.complex_integer_rules()
                    == crate::configuration::RuleSet::Gcc
                {
                    !unsigned(ls)
                } else {
                    unsigned(rs) && !unsigned(ls)
                };
            let (high, low) = if rank(ls) >= rank(rs) && !right_first {
                (ls, rs)
            } else {
                (rs, ls)
            };
            let real = if unsigned(high) == unsigned(low)
                || unsigned(high)
                || self.types.target.integer(high).map(|m| m.0)
                    > self.types.target.integer(low).map(|m| m.0)
            {
                high
            } else {
                match high {
                    | Scalar::Char | Scalar::SignedChar => Scalar::UnsignedChar,
                    | Scalar::Short => Scalar::UnsignedShort,
                    | Scalar::Long => Scalar::UnsignedLong,
                    | Scalar::LongLong => Scalar::UnsignedLongLong,
                    | Scalar::Int128 => Scalar::UnsignedInt128,
                    | _ => Scalar::UnsignedInt,
                }
            };
            if complex { real.complex_type() } else { real }
        };
        // GNU aligned typedef identity survives when no common-type
        // reconstruction is needed. Different precision/rank selects the
        // dominant operand; equal real/complex precision follows the left
        // operand's domain conversion, as in Clang.
        let alignment = if lt == rt {
            lt.alignment
        } else if rank != 0 && float_rank(ls) != float_rank(rs) {
            if float_rank(ls) > float_rank(rs) {
                lt.alignment
            } else {
                rt.alignment
            }
        } else if rank != 0 && complex && ls != rs {
            lt.alignment
        } else if rank == 0 && ls != rs {
            if scalar == ls {
                lt.alignment
            } else if scalar == rs {
                rt.alignment
            } else {
                0
            }
        } else {
            0
        };
        let ty = self.types.scalar(scalar).with_alignment(alignment);
        // C99 §6.3.1.8p1: common real precision does not change type domain.
        let real = if complex {
            self.types.scalar(scalar.real_type())
        } else {
            ty
        };
        self.convert(
            left.expression,
            if complex && !ls.complex() { real } else { ty },
            ConversionKind::Arithmetic,
        );
        self.convert(
            right.expression,
            if complex && !rs.complex() { real } else { ty },
            ConversionKind::Arithmetic,
        );
        ty
    }

    /// The folded result `value` of an operator whose result has type `ty`:
    /// the integer constant arithmetic computes a narrow operand in `int`,
    /// where a bit-precise type is not promoted, so a signed bit-precise
    /// result outside its type's range overflowed, which is undefined and
    /// no constant, and an unsigned one wraps, converted to its type.
    /// C99: §6.5 paragraph 5, p. 67; PDF p. 79.
    /// C23: §6.3.1.1 paragraph 2, pp. 46-47; PDF pp. 59-60.
    pub(in crate::translation_phases::semantic_analysis) fn bit_int_result(
        &self,
        value: Integer,
        ty: TypeId,
    ) -> Option<Integer> {
        let TypeKind::BitInt { width, signed } = self.types.nodes[ty.index] else {
            return Some(value);
        };
        if signed && width < 128 && !value.wide() {
            let low = i128::MIN >> (128 - width);
            let high = i128::MAX >> (128 - width);
            if !value.to_i128().is_some_and(|v| v >= low && v <= high) {
                return None;
            }
        }
        Some(self.wide.convert(value, width, signed))
    }

    /// The common type of the operands of `op`, of types `left` and
    /// `right`, as its width and signedness, where it is a bit-precise type
    /// narrower than `int`: both operands are bit-precise (a standard one is
    /// promoted to at least `int`, which outranks such a type) and the
    /// operator converts them to a common type (a shift does not). The
    /// integer constant arithmetic promotes a narrow operand to `int`, but a
    /// bit-precise type is not promoted, so a comparison, division or
    /// remainder must see the operands converted to this type
    /// ([`Self::hold_bit_int_operands`]): in
    /// `(unsigned _BitInt(31))5 >= (_BitInt(31))-1`, -1 is 2^31 - 1, and the
    /// result 0. The result of the other operators is converted to the
    /// result type afterwards ([`Self::bit_int_result`]).
    /// C23: §6.3.1.1 paragraph 2, pp. 46-47; PDF pp. 59-60; §6.3.1.8
    /// paragraph 1, pp. 48-49; PDF pp. 61-62.
    pub(in crate::translation_phases::semantic_analysis) fn narrow_bit_int_common(
        &self,
        op: BinaryOperator,
        left: TypeId,
        right: TypeId,
    ) -> Option<(u32, bool)> {
        if matches!(op, BinaryOperator::LeftShift | BinaryOperator::RightShift) {
            return None;
        }
        let (
            TypeKind::BitInt {
                width: lw,
                signed: ls,
            },
            TypeKind::BitInt {
                width: rw,
                signed: rs,
            },
        ) = (self.types.nodes[left.index], self.types.nodes[right.index])
        else {
            return None;
        };
        // Bit-precise types rank by width (C23 §6.3.1.1p1).
        let common = if ls == rs {
            (lw.max(rw), ls)
        } else {
            // The widths of the signed and of the unsigned operand.
            let (signed, unsigned) = if ls { (lw, rw) } else { (rw, lw) };
            if unsigned >= signed {
                (unsigned, false)
            } else {
                (signed, true)
            }
        };
        (common.0 < 32).then_some(common)
    }

    /// `left op right` folded by [`super::WideIntegers::binary`], for
    /// operands of types `lt` and `rt`, held first at a narrow bit-precise
    /// common type ([`Self::hold_bit_int_operands`]).
    fn integer_binary(
        &self,
        op: BinaryOperator,
        left: Integer,
        right: Integer,
        [lt, rt]: [TypeId; 2],
    ) -> Option<Integer> {
        let common = self.narrow_bit_int_common(op, lt, rt);
        let (left, right) = self.hold_bit_int_operands(common, left, right);
        self.wide.binary(left, op, right)
    }

    /// `left` and `right` converted to the narrow bit-precise common type
    /// `common` ([`Self::narrow_bit_int_common`]) and held at 32 bits with
    /// its signedness, so that the constant arithmetic does not promote
    /// them to `int`; unchanged without one.
    pub(in crate::translation_phases::semantic_analysis) fn hold_bit_int_operands(
        &self,
        common: Option<(u32, bool)>,
        left: Integer,
        right: Integer,
    ) -> (Integer, Integer) {
        let Some((width, signed)) = common else {
            return (left, right);
        };
        let hold = |value: Integer| Integer {
            value: self.wide.convert(value, width, signed).value,
            bits: 32,
            signed,
            wide: None,
        };
        (hold(left), hold(right))
    }

    /// A shift whose left operand, and so its result, has the bit-precise
    /// type `ty`, folded at that type's width N rather than at the `int` the
    /// constant arithmetic promotes a narrow operand to: a count of N or
    /// more, a negative value shifted left or a signed result past the sign
    /// bit is undefined and no constant. A nonnegative value shifted into
    /// (not past) the sign bit folds to its two's-complement result, as for
    /// `int` ([`Integer::sign_bit_shift`]), which the second result reports.
    /// Above 128 bits the shift folds exactly ([`super::WideIntegers::shift`]).
    /// `None` for any other shift.
    /// C99: §6.5.7 paragraphs 3-5, p. 85; PDF p. 97. GNU extension: GCC
    /// manual, "Integers".
    pub(in crate::translation_phases::semantic_analysis) fn bit_int_shift(
        &self,
        op: BinaryOperator,
        left: Integer,
        right: Integer,
        ty: TypeId,
    ) -> Option<(Option<Integer>, bool)> {
        if !matches!(op, BinaryOperator::LeftShift | BinaryOperator::RightShift) {
            return None;
        }
        let TypeKind::BitInt { width, signed } = self.types.nodes[ty.index] else {
            return None;
        };
        let mut sign_bit = false;
        let mut fold = || {
            let count = u32::try_from(right.to_i128()?)
                .ok()
                .filter(|&count| count < width)?;
            let value = self.wide.convert(left, width, signed);
            if value.wide() {
                let (shifted, into_sign_bit) = self.wide.shift(op, value, count)?;
                sign_bit = into_sign_bit;
                return Some(shifted);
            }
            let raw = value.value.cast_unsigned() & (u128::MAX >> (128 - width));
            let shifted = if op == BinaryOperator::RightShift {
                if signed {
                    (value.value >> count).cast_unsigned()
                } else {
                    raw >> count
                }
            } else {
                if signed && (value.value < 0 || raw > (u128::MAX >> (128 - width)) >> count) {
                    return None;
                }
                sign_bit = signed && (raw << count) >> (width - 1) & 1 == 1;
                raw << count
            };
            Some(Integer::int(shifted.cast_signed()).cast(width, signed))
        };
        let result = fold();
        Some((result, sign_bit))
    }

    /// The common type of two promoted integer types, at least one of them
    /// bit-precise. Ranks follow widths, and of a standard and a bit-precise
    /// type of one width the standard type's is greater, so a wider type or
    /// the standard one wins; a signed type wins over an unsigned one of
    /// lower rank only if it is wider, and otherwise the unsigned type
    /// corresponding to it is the common type.
    /// C23: §6.3.1.1 paragraph 1, p. 46; PDF p. 59; §6.3.1.8 paragraph 1,
    /// pp. 48-49; PDF pp. 61-62.
    fn bit_int_common(&mut self, left: TypeId, right: TypeId) -> TypeId {
        let facts = |this: &Self, ty: TypeId| {
            let (width, signed) = this.integer_type(ty).unwrap_or((32, true));
            let standard = !matches!(this.types.nodes[ty.index], TypeKind::BitInt { .. });
            ((width, standard), signed)
        };
        let ((left_rank, left_signed), (right_rank, right_signed)) =
            (facts(self, left), facts(self, right));
        let (high, high_signed, low, low_signed) = if left_rank >= right_rank {
            (left, left_signed, right, right_signed)
        } else {
            (right, right_signed, left, left_signed)
        };
        let width = |this: &Self, ty| this.integer_type(ty).map_or(0, |(width, _)| width);
        let ty =
            if high_signed == low_signed || !high_signed || width(self, high) > width(self, low) {
                high
            } else {
                // A signed type of greater rank but no greater width than the
                // unsigned one: only a standard type outranks a bit-precise
                // type of its own width.
                match self.scalar_representation(high) {
                    | Some(Scalar::Long) => self.types.scalar(Scalar::UnsignedLong),
                    | Some(Scalar::LongLong) => self.types.scalar(Scalar::UnsignedLongLong),
                    | Some(Scalar::Int128) => self.types.scalar(Scalar::UnsignedInt128),
                    | Some(_) => self.types.scalar(Scalar::UnsignedInt),
                    | None => {
                        let width = width(self, high);
                        self.types.intern(TypeKind::BitInt {
                            width,
                            signed: false,
                        })
                    },
                }
            };
        // An enumeration converts to its compatible type.
        match self.scalar_representation(ty) {
            | Some(scalar) if !matches!(self.types.nodes[ty.index], TypeKind::Scalar(_)) =>
                self.types.scalar(scalar),
            | _ => ty.unqualified(),
        }
    }

    fn scalar_representation(&self, ty: TypeId) -> Option<Scalar> {
        let ty = self.types.non_atomic(ty);
        match self.types.nodes[ty.index] {
            | TypeKind::Scalar(s) => Some(s),
            | TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Enum =>
                Some(self.types.tags[id].compatible.get()),
            | _ => None,
        }
    }

    /// Only a cast to `void *` itself makes one: `(const void *)0` is a null
    /// pointer of a qualified type, as GCC, Clang and TCC read it.
    /// C99: §6.3.2.3p3, p. 47; PDF p. 59.
    /// C23: §6.3.2.4p1-2, p. 51; PDF p. 64 includes null pointer values.
    pub(in crate::translation_phases::semantic_analysis) fn null_pointer_constant(
        &self,
        info: ExpressionInfo<'tu>,
    ) -> bool {
        self.nullptr_type(info.ty)
            || (info.ice && info.integer.is_some_and(Integer::is_zero))
            || (matches!(self.types.nodes[info.ty.index], TypeKind::Pointer(target) if target.qualifiers.is_empty() && matches!(self.types.nodes[target.index], TypeKind::Scalar(Scalar::Void)))
                && info.constant == ConstantClass::Address
                && info.integer.is_some_and(Integer::is_zero))
    }

    /// C99: §6.5.16.1p1, p. 92; PDF p. 104. Qualifier inclusion applies
    /// only to the immediate targets, never recursively to int **.
    pub(in crate::translation_phases::semantic_analysis) fn assignment_compatible(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
    ) -> bool {
        let from = self.converted(source);
        self.assignable(target, source, from)
    }

    /// Whether `source`, whose value conversion has type `from`, may be
    /// assigned to `target` without a diagnostic. Records no conversion.
    /// C99: §6.5.16.1p1, p. 92; PDF p. 104.
    pub(in crate::translation_phases::semantic_analysis) fn assignable(
        &mut self,
        target: TypeId,
        source: ExpressionInfo<'tu>,
        from: TypeId,
    ) -> bool {
        let target = self.types.non_atomic(target);
        if self.types.unanalyzed(target) || self.types.unanalyzed(from) {
            return true;
        }
        if self.nullptr_type(target) {
            return self.null_pointer_constant(source);
        }
        if self.nullptr_type(from) {
            return self.pointer_target(target).is_some() || self.takes_pointer_truth(target);
        }
        if self.vector_value_assignment(target, source, from) {
            return true;
        }
        if self.arithmetic(target) && self.arithmetic(from) {
            return true;
        }
        if self.takes_pointer_truth(target) && self.pointer_target(from).is_some() {
            return true;
        }
        if let Some(to) = self.pointer_target(target) {
            if self.null_pointer_constant(source) {
                return true;
            }
            if let Some(from) = self.pointer_target(from) {
                if !self
                    .types
                    .object_qualifiers(to)
                    .contains(self.types.object_qualifiers(from))
                {
                    return false;
                }
                return self.pointer_compatible(to, from, true);
            }
            return false;
        }
        matches!(self.types.nodes[target.index], TypeKind::Tag(_))
            && self
                .types
                .composite(target.unqualified(), from.unqualified())
                .is_some()
    }

    /// Checks compatible pointer targets, allowing object/void pairs where
    /// required. Qualifiers are ignored, including an array target's element
    /// qualifiers, which belong to the array as in C23 and as Clang treats
    /// them in every mode; the conditional operator does not use this.
    /// C99: §6.5.16.1 paragraph 1, p. 92; PDF p. 104.
    /// C99: §6.5.9 paragraph 2, p. 86; PDF p. 98.
    /// C23: §6.7.4.1 paragraph 10, p. 121; PDF p. 134.
    pub(in crate::translation_phases::semantic_analysis) fn pointer_compatible(
        &mut self,
        left: TypeId,
        right: TypeId,
        void: bool,
    ) -> bool {
        if self.types.unanalyzed(left) || self.types.unanalyzed(right) {
            return true;
        }
        if void {
            let is_void =
                |ty: TypeId| matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Void));
            let is_function =
                |ty: TypeId| matches!(self.types.nodes[ty.index], TypeKind::Function { .. });
            if (is_void(left) && !is_function(right)) || (is_void(right) && !is_function(left)) {
                return true;
            }
        }
        let (left, right) = (
            self.types.unqualified_array(left),
            self.types.unqualified_array(right),
        );
        self.types.composite(left, right).is_some()
    }

    /// C89 implicit function declarations are retained, under
    /// `-Wimplicit-function-declaration`, whose severity follows the
    /// identity and the revision (an error in C99 and later for GCC 14 and
    /// Clang). Clang no longer declares one in C23, where the identifier is
    /// undeclared; GCC, TCC and `cl` still do. Known library names use
    /// their real prototypes, as Clang does, rather than C89 implicit int.
    /// C99: §6.5.2.2 paragraphs 6 and 9, pp. 71-72; PDF pp. 83-84;
    /// §7.1.4 paragraph 2, p. 167; PDF p. 179.
    /// C89: §3.3.2.2, p. 41; PDF p. 55.
    /// C99: §6.5.1 paragraph 2, p. 69; PDF p. 81.
    pub(in crate::translation_phases::semantic_analysis) fn implicit_function(
        &mut self,
        e: &'tu Expression<'tu>,
    ) {
        if self.tainted {
            return;
        }
        let e = self.selected_designator(e);
        // Clang: an alias pragma earlier in the same external declaration
        // may declare the name.
        if let ExpressionType::Identifier(name) = e.kind
            && self.weak_alias_on_demand(name)
        {
            return;
        }
        if let ExpressionType::Identifier(name) = e.kind
            && self.lookup(Namespace::Ordinary, name.name).is_none()
            && self.builtin_name(name)
        {
            // Unmodeled GNU compiler intrinsics do not have the C89 implicit
            // int signature. Preserve an opaque result rather than rejecting
            // valid pointer/aggregate returns based on an invented int type.
            // A keyword form's spelling is an identifier only where its
            // keyword is disabled; it stays an opaque reserved name there.
            let known = crate::builtins::lookup(self.context.string_cache.at(name.name));
            // A builtin only GCC has is unknown to the other identities'
            // compilers, which reject the call ("use of unknown builtin").
            // GCC's identity refuses `__builtin_has_attribute` as it parses
            // it, and the others reject it as Clang 23 does.
            if known.is_some_and(|descriptor| {
                descriptor.availability.feature
                    == Some(crate::configuration::Feature::GccOnlyBuiltins)
                    && !descriptor.accepted(self.context.configuration)
            }) || self.context.string_cache.at(name.name) == "__builtin_has_attribute"
            {
                self.error(
                    SemanticErrorKind::UndeclaredIdentifier,
                    name.source_vectors,
                    Some(name.name),
                    None,
                );
            }
            let descriptor = known
                .filter(|descriptor| descriptor.syntax == crate::builtins::SyntaxForm::OrdinaryCall)
                .filter(|descriptor| descriptor.accepted(self.context.configuration))
                .filter(|descriptor| self.builtin_prototype_available(descriptor, name));
            let ty = if let Some(descriptor) = descriptor {
                self.descriptor_type(descriptor)
            } else {
                let result = self.types.unknown();
                self.types.intern(TypeKind::Function {
                    result,
                    parameters: &[],
                    prototype: false,
                    variadic: false,
                    abi: crate::translation_phases::semantic_analysis::types::FunctionAbi::DEFAULT,
                })
            };
            let index = self.bindings.len();
            self.bind(
                name,
                ty,
                BindingKind::Function,
                Linkage::External,
                Duration::None,
                None,
            );
            self.bindings[index].origin = descriptor
                .map_or(super::super::BindingOrigin::OpaqueIntrinsic, |descriptor| {
                    super::super::BindingOrigin::Intrinsic(descriptor.id)
                });
            return;
        }
        // Clang 23 declares an undeclared library function implicitly in
        // C23 too, under its default-error `-Wimplicit-function-declaration`
        // ("call to undeclared library function"); any other name is
        // undeclared there.
        if let ExpressionType::Identifier(name) = e.kind
            && self.lookup(Namespace::Ordinary, name.name).is_none()
        {
            let pre_c23 = self.context.configuration.standard() < CStandard::C23
                || self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Gcc;
            let library = self.implicit_library_type(name);
            if !pre_c23 && library.is_none() {
                return;
            }
            // GCC's implicit declaration of a library builtin whose type is
            // compatible with `int ()` has that type (`implicitly_declare`),
            // so a call passes its promoted arguments, of any number, and
            // GCC only warns where they miss the builtin's
            // (`-Wbuiltin-declaration-mismatch`); an incompatible builtin,
            // such as the variadic `fprintf`, keeps its prototype.
            // C99: §6.5.2.2p6, p. 72; PDF p. 84.
            let ty = match library {
                | Some((ty, _))
                    if !(self.context.configuration.compiler_identity()
                        == crate::configuration::CompilerIdentity::Gcc
                        && crate::builtins::ordinary(self.context.string_cache.at(name.name))
                            .is_some()
                        && self.matches_implicit_int_function(ty)) =>
                    ty,
                | _ => {
                    let result = self.types.scalar(Scalar::Int);
                    self.types.intern(TypeKind::Function {
                        result,
                        parameters: &[],
                        prototype: false,
                        variadic: false,
                        abi: crate::translation_phases::semantic_analysis::types::FunctionAbi::DEFAULT,
                    })
                },
            };
            // GCC reports a name's implicit declaration once in a unit: the
            // declaration it made the first time stays in the external
            // scope marked implicit (`C_DECL_IMPLICIT`), and a later call
            // out of that declaration's scope reuses it silently
            // (`implicitly_declare`). Clang declares a library function at
            // file scope (`LazilyCreateBuiltin`), so it too reports only
            // the first call, and diagnoses every call of another name,
            // whose declaration lasts to the end of its block
            // (`ImplicitlyDefineFunction`).
            let gcc = self.context.configuration.compiler_identity()
                == crate::configuration::CompilerIdentity::Gcc;
            // GCC also warns, each time it declares one implicitly, that a
            // library builtin's type is not `int ()` (`implicitly_declare`).
            let mismatch = gcc
                && library.is_some_and(|(ty, _)| !self.matches_implicit_int_function(ty))
                && crate::builtins::ordinary(self.context.string_cache.at(name.name)).is_some();
            let reported = (gcc || library.is_some())
                && self.external.get(&name.name).is_some_and(|&index| {
                    match self.bindings[index].origin {
                        | super::super::BindingOrigin::ImplicitLibrary => true,
                        | super::super::BindingOrigin::ImplicitOrdinary => gcc,
                        | _ => false,
                    }
                });
            self.bind(
                name,
                ty,
                BindingKind::Function,
                Linkage::External,
                Duration::None,
                None,
            );
            let spelling = self.context.string_cache.at(name.name);
            self.bindings.last_mut().expect("implicit binding").origin =
                if library.is_some() || self.library_builtin_name(spelling) {
                    // Also a stream function Clang could not type for want
                    // of `FILE`: its `int ()` is still the builtin's.
                    super::super::BindingOrigin::ImplicitLibrary
                } else {
                    super::super::BindingOrigin::ImplicitOrdinary
                };
            // GCC's sized atomic routines (`__atomic_load_4` and the like)
            // are built-ins GCC declares itself, so a call to one is no
            // implicit declaration.
            if reported
                || library.is_some()
                    && crate::builtins::ordinary(self.context.string_cache.at(name.name)).is_none()
            {
                if reported && mismatch {
                    self.incompatible_implicit_builtin(name);
                }
                return;
            }
            // GCC warns in C89 of a library function's implicit declaration
            // only where an option (`-Wall`, `-Wimplicit`, `-Werror=`)
            // enables `-Wimplicit-function-declaration`, as of any other
            // name, and then, under `-Wbuiltin-declaration-mismatch`, of
            // one whose type `int ()` does not match ("incompatible implicit
            // declaration of built-in function"), so `abs` passes silently
            // (`implicit_decl_permerror` and `implicitly_declare`).
            if library.is_some()
                && self.context.configuration.compiler_identity()
                    == crate::configuration::CompilerIdentity::Gcc
                && self.context.configuration.standard() < CStandard::C99
            {
                let group = crate::configuration::DiagnosticGroup::ImplicitFunctionDeclaration;
                if self
                    .context
                    .configuration_at(name.source_vectors)
                    .diagnostic_severity(group)
                    .is_some()
                {
                    self.group_diagnostic(
                        group,
                        SemanticErrorKind::ImplicitFunctionDeclaration,
                        name.source_vectors,
                        Some(name.name),
                        None,
                    );
                }
                if mismatch {
                    self.incompatible_implicit_builtin(name);
                }
                return;
            }
            let (group, kind) = match library {
                | Some((_, spelling)) => (
                    crate::configuration::DiagnosticGroup::ImplicitLibraryFunction,
                    SemanticErrorKind::ImplicitLibraryFunction(spelling),
                ),
                | None => (
                    crate::configuration::DiagnosticGroup::ImplicitFunctionDeclaration,
                    SemanticErrorKind::ImplicitFunctionDeclaration,
                ),
            };
            self.group_diagnostic(group, kind, name.source_vectors, Some(name.name), None);
            if mismatch {
                self.incompatible_implicit_builtin(name);
            }
        }
    }

    /// GCC's `-Wbuiltin-declaration-mismatch` for the implicit declaration
    /// of the library builtin `name`, whose type is not `int ()`.
    /// C99: §6.7.5.3p15, pp. 119-120; PDF pp. 131-132 (compatible function
    /// types).
    fn incompatible_implicit_builtin(&mut self, name: Identifier) {
        self.group_diagnostic(
            crate::configuration::DiagnosticGroup::BuiltinDeclarationMismatch,
            SemanticErrorKind::IncompatibleImplicitBuiltin,
            name.source_vectors,
            Some(name.name),
            None,
        );
    }

    /// Whether the function type `ty` is compatible with `int ()`: it
    /// returns `int`, has no ellipsis, and each parameter has a type the
    /// default argument promotions leave alone.
    /// C99: §6.7.5.3p15, pp. 119-120; PDF pp. 131-132.
    fn matches_implicit_int_function(&self, ty: TypeId) -> bool {
        let TypeKind::Function {
            result,
            parameters,
            variadic: false,
            ..
        } = self.types.nodes[ty.index]
        else {
            return false;
        };
        matches!(
            self.types.nodes[result.index],
            TypeKind::Scalar(Scalar::Int)
        ) && parameters.iter().all(|parameter| {
            !matches!(
                self.types.nodes[parameter.index],
                TypeKind::Scalar(
                    Scalar::Bool
                        | Scalar::Char
                        | Scalar::SignedChar
                        | Scalar::UnsignedChar
                        | Scalar::Short
                        | Scalar::UnsignedShort
                        | Scalar::Float
                )
            )
        })
    }

    /// Whether GCC has declared the x86 builtin `spelling` where the root
    /// being analyzed uses it: before the root began (the command line, the
    /// target pragmas and the `target` attributes of earlier declarations,
    /// as the preprocessor recorded them), or by the `target` of the
    /// function whose body uses it, read before the body. A `target`
    /// attribute on another declaration earlier in the same root (a nested
    /// function's) is not counted, which GCC counts.
    /// GNU extension: GCC manual, "x86 Built-in Functions".
    fn gcc_declared_builtin(&self, spelling: &str) -> bool {
        if self
            .context
            .gcc_declares_builtin(spelling, self.functions.emission.root_start)
        {
            return true;
        }
        let Some(binding) = self
            .functions
            .current
            .as_ref()
            .and_then(|function| function.binding)
        else {
            return false;
        };
        self.own_target(binding)
            .is_some_and(|target| crate::target::DeclaredIsa::of_target(target).declares(spelling))
    }

    /// GCC builtins use reserved identifiers declared by the implementation;
    /// an undeclared builtin retains an unmodeled result rather than implicit
    /// int. TCC knows only its own few: any other `__builtin_` name outside
    /// a system header is an ordinary identifier there, which a call
    /// declares implicitly and a program may define. GCC declares an x86
    /// builtin of an ISA extension only once something before has enabled
    /// that extension ([`crate::target::DeclaredIsa`]): before, it is an
    /// ordinary identifier too, which GCC 14 refuses to declare implicitly
    /// ([`Self::gcc_declared_builtin`]).
    /// C99: §7.1.3 paragraph 1, p. 166; PDF p. 178.
    pub(in crate::translation_phases::semantic_analysis) fn builtin_name(
        &self,
        name: Identifier,
    ) -> bool {
        let spelling = self.context.string_cache.at(name.name);
        if crate::target::DeclaredIsa::gated(spelling) && !self.gcc_declared_builtin(spelling) {
            return false;
        }
        if self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Tcc
            && spelling.starts_with("__builtin_")
            && !tcc_builtin(spelling, self.context.configuration.target())
            && !self
                .context
                .in_system_header(self.context.first_source_vector(name.source_vectors))
        {
            return false;
        }
        crate::builtins::lookup(spelling).is_some_and(|descriptor| {
            match descriptor.availability.naming {
                | crate::builtins::NamingPolicy::GnuOrdinary =>
                    self.context.configuration.gnu_extensions(),
                // Reserved intrinsics outside `__builtin_`, such as x86
                // `__rdtsc`, are declared in every mode, as in Clang, and so
                // are the spellings only bcc's headers call.
                | crate::builtins::NamingPolicy::Reserved
                | crate::builtins::NamingPolicy::Internal => true,
                | crate::builtins::NamingPolicy::Microsoft =>
                    self.context.configuration.msvc_compatibility(),
            }
        }) || self
            .context
            .string_cache
            .at(name.name)
            .starts_with("__builtin_")
    }

    /// Checks integer switch expressions and scalar selection/iteration
    /// conditions.
    /// C99: §6.8.4.1 paragraph 1, p. 133; PDF p. 145.
    /// C99: §6.8.4.2 paragraph 1, p. 134; PDF p. 146.
    /// C99: §6.8.5 paragraph 2, p. 135; PDF p. 147.
    pub(in crate::translation_phases::semantic_analysis) fn check_condition(
        &mut self,
        mut slot: ExpressionSlot<'tu>,
        integer: bool,
        statement: crate::translation_phases::SourceVectors,
    ) {
        while let ExpressionSlot::Selection(header) = slot {
            let Some(e) = header.expression else {
                self.check_declared_condition(header, integer);
                return;
            };
            slot = e;
        }
        if let ExpressionSlot::Parsed(e) = slot {
            let info = self.expression_info(e);
            let ty = self.converted(info);
            if !integer {
                // GCC locates the conversion at the condition, and Clang at
                // the keyword.
                let site = if self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Clang
                {
                    statement
                } else {
                    e.source_vectors
                };
                self.truth_value_warning(info, site, false);
                self.note_statement_condition(e, statement);
            }
            if !self.types.unanalyzed(ty)
                && if integer {
                    self.integer_type(ty).is_none()
                } else {
                    !self.scalar_type(ty)
                }
            {
                self.error(
                    if integer {
                        SemanticErrorKind::InvalidSwitchExpression
                    } else {
                        SemanticErrorKind::InvalidCondition
                    },
                    e.source_vectors,
                    None,
                    None,
                );
            }
        }
    }

    /// Checks the object a selection header declares without an
    /// expression, whose value is the condition (`if (int i = f ())`): a
    /// scalar for `if`, an integer for `switch`.
    /// C2y (N3356): the selection-statement header.
    fn check_declared_condition(&mut self, header: &'tu SelectionHeader<'tu>, integer: bool) {
        let Some((binding, ty)) = self.declared_condition(header) else {
            return;
        };
        // The condition reads the object, as its name would.
        self.record_binding_use(binding, self.bindings[binding].name);
        self.note_reference(binding, false, false);
        if self.types.unanalyzed(ty)
            || if integer {
                self.integer_type(ty).is_some()
            } else {
                self.scalar_type(ty)
            }
        {
            return;
        }
        self.error(
            if integer {
                SemanticErrorKind::InvalidSwitchExpression
            } else {
                SemanticErrorKind::InvalidCondition
            },
            header.declaration.source_vectors,
            None,
            None,
        );
    }

    /// The object a selection header without an expression declares, and
    /// the type of its value after lvalue conversion: an array's decays to
    /// a pointer. `None` when the header has an expression, or its single
    /// declarator was not accepted.
    /// C2y (N3356): the selection-statement header.
    /// C99: §6.3.2.1 paragraphs 2-3, p. 46; PDF p. 58.
    pub(in crate::translation_phases::semantic_analysis) fn declared_condition(
        &mut self,
        header: &'tu SelectionHeader<'tu>,
    ) -> Option<(usize, TypeId)> {
        if header.expression.is_some() {
            return None;
        }
        let [init] = header.declaration.init_declarators.as_slice() else {
            return None;
        };
        let binding = self.correspondence.binding_of(init.declarator)?;
        let ty = self.bindings[binding].ty;
        Some((
            binding,
            match self.types.nodes[ty.index] {
                | TypeKind::Array(element, _) => self.types.intern(TypeKind::Pointer(element)),
                | _ => self.types.non_atomic(ty).unqualified(),
            },
        ))
    }

    /// Gives the element `info` of a string literal `pointer`, subscripted
    /// by `index`, an integer constant within it, its
    /// terminating null included, the value that element holds: an arithmetic
    /// constant, which GCC and Clang both fold in a static initializer (`char c
    /// = "ab"[1];`), and no integer constant expression (§6.6p6), so an
    /// integer-constant context reports it as Clang's `-Wgnu-folding-constant`
    /// does or refuses it as GCC does. An index past the end folds nothing, as
    /// in both compilers. C99: §6.4.5 paragraph 5, p. 62; PDF p. 74 (the
    /// elements); implementation latitude of §6.6 paragraph 10, p. 96; PDF p.
    /// 108.
    fn fold_string_element(
        &mut self,
        info: &mut ExpressionInfo<'tu>,
        pointer: ExpressionInfo<'tu>,
        index: ExpressionInfo<'tu>,
    ) {
        let mut literal = pointer.expression;
        while let ExpressionType::Parenthesized { expression } = literal.kind {
            literal = expression;
        }
        let ExpressionType::StringLiteral(value) = literal.kind else {
            return;
        };
        let Some(position) = index
            .integer
            .filter(|_| index.ice && !index.folding.exceptional())
            .and_then(Integer::to_i128)
            .and_then(|position| usize::try_from(position).ok())
        else {
            return;
        };
        let units = self.literal_units(value);
        let unit = match position.cmp(&units.len()) {
            | std::cmp::Ordering::Less => units[position],
            | std::cmp::Ordering::Equal => 0,
            | std::cmp::Ordering::Greater => return,
        };
        let Some((bits, signed)) = self.integer_type(info.ty) else {
            return;
        };
        info.integer = Some(Integer::int(i128::from(unit)).cast(bits, signed));
        info.constant = ConstantClass::Arithmetic;
        info.ice = false;
        info.folding = ConstantFolding::Address;
    }

    /// C99: §6.4.5p5-6, pp. 62-63; PDF pp. 74-75. The count includes the final
    /// zero; narrow source characters contribute their UTF-8 code units.
    /// C11: §6.4.5 paragraph 6, p. 71; PDF p. 89: `u8`, `u` and `U` literals
    /// have `char` (C23: `char8_t`), `char16_t` and `char32_t` elements.
    pub(in crate::translation_phases::semantic_analysis) fn string_type(
        &mut self,
        value: StringTokenType,
    ) -> (TypeId, u64) {
        let (element, units) = match value {
            | StringTokenType::String(id) => (
                Scalar::Char,
                self.context
                    .literal_units(id)
                    .iter()
                    .map(|u| match u {
                        | LiteralUnit::Character(c) => c.len_utf8() as u64,
                        | LiteralUnit::Numeric(_) => 1,
                    })
                    .sum::<u64>(),
            ),
            | StringTokenType::WideString(id) => (
                self.types.target.wchar_t,
                self.context.wide_literal_units(id).count() as u64,
            ),
            | StringTokenType::EncodedString(id, encoding) => (
                self.encoded_character_type(encoding),
                self.context.encoded_literal_units(id, encoding).count() as u64,
            ),
        };
        (self.types.scalar(element), units + 1)
    }

    /// The element type of a `u8`, `u` or `U` literal: `char16_t` and
    /// `char32_t` are `uint_least16_t` and `uint_least32_t` on every target,
    /// and `char8_t` (C23) is `unsigned char`; a C11/C17 `u8` string has
    /// `char` elements.
    /// C11: §6.4.5 paragraph 6, p. 71; PDF p. 89; §7.28 paragraph 2.
    pub(in crate::translation_phases::semantic_analysis) fn encoded_character_type(
        &self,
        encoding: LiteralEncoding,
    ) -> Scalar {
        match encoding {
            | LiteralEncoding::Utf8 if self.context.configuration.standard() >= CStandard::C23 =>
                Scalar::UnsignedChar,
            | LiteralEncoding::Utf8 => Scalar::Char,
            | LiteralEncoding::Utf16 => Scalar::UnsignedShort,
            | LiteralEncoding::Utf32 => Scalar::UnsignedInt,
        }
    }

    /// A member access whose record lacks the member, or is incomplete
    /// and has no members yet, worded as the diagnostic format's compiler
    /// words it.
    /// C99: §6.5.2.3p1-2, p. 72; PDF p. 84.
    #[cold]
    #[inline(never)]
    fn missing_member(
        &mut self,
        e: &'tu Expression<'tu>,
        record: TypeId,
        tag: usize,
        member: Identifier,
    ) -> ExpressionInfo<'tu> {
        let incomplete = !self.types.tags[tag].complete.get();
        if !e.recovered && !incomplete && self.cl_missing_member(tag, member) {
            return Self::expression_result(e, self.types.unknown());
        }
        let member = member.name;
        let kind = if incomplete {
            SemanticErrorKind::IncompleteMemberAccess
        } else {
            SemanticErrorKind::InvalidMemberAccess
        };
        if !e.recovered {
            let words = self.member_wording(record, tag, member, incomplete);
            self.error(
                kind,
                e.operator_source_vectors.unwrap_or(e.source_vectors),
                words,
                None,
            );
        }
        Self::expression_result(e, self.types.unknown())
    }

    /// `cl`'s error C2106 for an assignment to a value that is no lvalue
    /// (not a `void` one, which is its C2186), at the left operand's
    /// operator, or the start of a constant or a call: whether it was
    /// reported, under `cl`'s formats. Microsoft Learn: "Compiler Error
    /// C2106".
    /// C99: §6.5.16p2, p. 91; PDF p. 103.
    fn cl_not_lvalue(&mut self, op: BinaryOperator, left: ExpressionInfo<'tu>) -> bool {
        if left.category != ValueCategory::Rvalue
            || !self.context.configuration.msvc_wording()
            || self.void_type(left.ty)
        {
            return false;
        }
        let mut operand = left.expression;
        while let ExpressionType::Parenthesized { expression } = operand.kind {
            operand = expression;
        }
        let site = match operand.kind {
            | ExpressionType::Constant(_) | ExpressionType::Call { .. } => operand.source_vectors,
            | ExpressionType::Unary { .. }
            | ExpressionType::Binary { .. }
            | ExpressionType::Conditional(_) => operand
                .operator_source_vectors
                .unwrap_or(operand.source_vectors),
            | _ => return false,
        };
        let words = format_in!(
            self.scratch,
            "'{}': left operand must be l-value",
            super::super::always_nonnull::binary_spelling(op)
        );
        self.cl_error(ClErrorCode::LeftOperand, site, words, None);
        true
    }

    /// `cl`'s error C2039 for a member a complete record lacks, at the
    /// member's name, with a note at the tag's declaration: whether it was
    /// reported, which needs `cl`'s formats and a named, visible tag.
    /// Microsoft Learn: "Compiler Error C2039".
    /// C99: §6.5.2.3p1-2, p. 72; PDF p. 84.
    fn cl_missing_member(&mut self, tag: usize, member: Identifier) -> bool {
        if !self.context.configuration.msvc_wording() {
            return false;
        }
        let Some(name) = self.types.tags[tag].name else {
            return false;
        };
        let Some(entry) = self
            .lookup(Namespace::Tag, name)
            .filter(|entry| entry.binding == tag)
        else {
            return false;
        };
        let tag_name = self.context.string_cache.at(name);
        let words = format_in!(
            self.scratch,
            "'{}': is not a member of '{tag_name}'",
            self.context.string_cache.at(member.name)
        );
        let note = format_in!(self.scratch, "see declaration of '{tag_name}'");
        self.cl_error(
            ClErrorCode::NotAMember,
            member.source_vectors,
            words,
            Some((entry.name.source_vectors, note)),
        );
        true
    }

    /// An expression that uses the value of a void expression, which has
    /// none, worded as the diagnostic format's compiler words it.
    /// C99: §6.3.2.2p1, p. 46; PDF p. 58.
    #[cold]
    #[inline(never)]
    fn void_value_used(
        &mut self,
        e: &'tu Expression<'tu>,
        use_: VoidUse,
        target: TypeId,
    ) -> ExpressionInfo<'tu> {
        if !e.recovered {
            let words = self.void_value_wording(use_, target);
            self.error(
                SemanticErrorKind::VoidValueUsed,
                e.operator_source_vectors.unwrap_or(e.source_vectors),
                words,
                None,
            );
        }
        Self::expression_result(e, self.types.unknown())
    }

    #[cold]
    #[inline(never)]
    pub(in crate::translation_phases::semantic_analysis) fn invalid_expression(
        &mut self,
        e: &'tu Expression<'tu>,
        kind: SemanticErrorKind,
    ) -> ExpressionInfo<'tu> {
        if !e.recovered {
            // Clang underlines the operands beside the operator's caret.
            let operands = match e.kind {
                | ExpressionType::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => [
                    left_expression.source_vectors,
                    right_expression.source_vectors,
                ],
                | ExpressionType::Unary {
                    operand_expression, ..
                } if e.operator_source_vectors.is_some() => [
                    operand_expression.source_vectors,
                    crate::translation_phases::SourceVectors::default(),
                ],
                | _ => [crate::translation_phases::SourceVectors::default(); 2],
            };
            self.with_highlights(operands, |analyzer| {
                analyzer.error(
                    kind,
                    e.operator_source_vectors.unwrap_or(e.source_vectors),
                    None,
                    None,
                );
            });
        }
        Self::expression_result(e, self.types.unknown())
    }
}

/// The retained lookup from expression syntax to its record and its run of
/// conversion records.
pub(in crate::translation_phases::semantic_analysis) struct ExpressionIndex<'tu> {
    pub(in crate::translation_phases::semantic_analysis) conversions: &'tu [Conversion<'tu>],
    pub(in crate::translation_phases::semantic_analysis) conversion_starts: &'tu [usize],
}

/// Whether TCC (`mob`) knows `spelling` as a builtin: the operators
/// its parser implements (`tcctok.h`), the macros and the prototypes its
/// `tccdefs.h` predefines (the library aliases, bound to the library names,
/// only off Windows), and the bit-counting family its runtime provides.
fn tcc_builtin(spelling: &str, target: crate::target::Target) -> bool {
    const OPERATORS: &[&str] = &[
        "expect",
        "constant_p",
        "frame_address",
        "return_address",
        "unreachable",
        "va_start",
        "va_arg",
        "va_copy",
        "va_end",
        "offsetof",
        "extract_return_addr",
        "types_compatible_p",
        "choose_expr",
    ];
    const LIBRARY: &[&str] = &[
        "memcpy", "memmove", "memset", "memcmp", "strlen", "strcpy", "strncpy", "strcmp",
        "strncmp", "strcat", "strncat", "strchr", "strrchr", "strdup", "malloc", "realloc",
        "calloc", "memalign", "free", "alloca", "abort",
    ];
    const BITS: &[&str] = &["ffs", "clz", "ctz", "clrsb", "popcount", "parity"];
    let Some(name) = spelling.strip_prefix("__builtin_") else {
        return false;
    };
    let windows = matches!(
        target,
        crate::target::Target::WindowsGnu | crate::target::Target::WindowsMsvc
    );
    OPERATORS.contains(&name)
        || (!windows && LIBRARY.contains(&name))
        || BITS.iter().any(|&bits| {
            name.strip_prefix(bits)
                .is_some_and(|suffix| matches!(suffix, "" | "l" | "ll"))
        })
}
