//! Expression typing reduces immutable syntax after its children have been
//! visited. [`Analyzer::expression_done`] checks the operator, chooses its type
//! and value category, and retains the result. Contextual conversions are
//! recorded separately so the original category remains available to later
//! phases.
//!
//! For `1 + 2L`, child visits first retain an `int` literal and a `long`
//! literal. The addition then applies the usual arithmetic conversions, records
//! the operand conversions and retains a `long` result. No child is evaluated
//! by a recursive Rust call.
//!
//! Read [`Analyzer::expression_done`] and [`ExpressionInfo`] first, then
//! [`Analyzer::type_binary`] and [`Analyzer::converted`] for operator typing
//! and value conversion. [`Conversion`] records a conversion at its syntax
//! site.
//!
//! - Operator typing and conversions: `typing.rs`.
//! - Pointer constraint classification: `pointers.rs`.
//! - Retained categories and conversions: `results.rs`.
//! - Constant addresses and address differences: `address.rs`.
//! - GCC's reverse scalar storage order of designated objects:
//!   `storage_order.rs`.
//!
//! C99: §6.3, pp. 42-48; PDF pp. 54-60; §6.5, pp. 67-94; PDF pp. 79-106
//! (translation phase 7, expression typing and conversions).
//! Statement control flow is checked by the statement analyzer; initializer
//! subobjects are walked by the initializer analyzer.

// Operator typing and conversions
mod pointers;
mod typing;

// Retained categories and conversions
mod results;

// Constant addresses
mod address;

// GCC scalar storage order
mod storage_order;

use std::num::NonZeroU8;

pub(crate) use address::AddressBase;
pub(crate) use results::{
    ConstantClass,
    ConstantFolding,
    Conversion,
    ConversionKind,
    ValueCategory,
};
pub(crate) use storage_order::ReverseStorage;

use super::{
    super::preprocessing::{
        CharacterTokenType,
        FloatTokenType,
        IntegerTokenType,
        LiteralEncoding,
    },
    Analyzer,
    BindingKind,
    Duration,
    SemanticErrorKind,
    constants::{
        Binary128Value,
        Floating,
    },
    integer::Integer,
    types::{
        ArrayBound,
        Scalar,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::RuleSet,
    decimal_float::{
        Decimal,
        DecimalFormat,
    },
    float_parsing::LongDouble,
    half_precision::HalfFormat,
    translation_phases::parsing::{
        SpecifierExtensionKind,
        declaration_syntax::DeclarationSpecifiers,
        syntax::{
            BinaryOperator,
            Constant,
            Expression,
            ExpressionType,
            UnaryOperator,
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Postorder reduction never evaluates an operand through Rust recursion.
    /// C99: §6.5.1-§6.5.17, pp. 69-94; PDF pp. 81-106.
    pub(super) fn expression_done(&mut self, e: &'tu Expression<'tu>) {
        use ExpressionType as E;
        // Whether the operation `e` performs raises a floating exception,
        // which decides whether it folds where the floating environment is
        // accessible (`floating_environment.rs`).
        let exceptions = self.watch_floating_exceptions();
        self.retain_expression_actions(e);
        let mut info = Self::expression_result(e, self.types.unknown());
        match e.kind {
            | E::Identifier(name) => {
                self.report_c90_func(name);
                self.report_predefined_identifier(name);
                let (found, self_reference) = self.identifier_lookup(name);
                if let Some(index) = found {
                    self.ambiguous_enumerator(index, name.source_vectors);
                    self.weak_alias_ambiguity(index, name);
                    let binding = self.bindings[index];
                    self.version_reference(index, e, &mut info);
                    if let Some(&alignment) = self.binding_alignments.get(&index) {
                        info.ty = info.ty.with_alignment(alignment);
                        info.place_alignment = self
                            .types
                            .alignment(binding.ty)
                            .and_then(|a| u8::try_from(a.trailing_zeros() + 1).ok())
                            .and_then(NonZeroU8::new);
                    }
                    info.binding = Some(index);
                    if self.attributes.availability.marked {
                        self.check_identifier_availability(index, name);
                    }
                    if self.unused.tracking {
                        self.note_identifier_use(index, e);
                    }
                    if self.function_extensions.function(index).is_none()
                        && !self.overload_previous.contains_key(&index)
                    {
                        self.record_binding_use(index, name);
                    }
                    info.register = self.names_register(index);
                    // The loader writes an imported object's address at
                    // run time, so it is not an address constant; an
                    // imported function's import thunk is (Clang).
                    // C99: §6.6p9, p. 96; PDF p. 108. A GNU nested
                    // function, which has no linkage, is called through a
                    // trampoline its definer makes at run time, so its
                    // address is no constant either, as in GCC.
                    info.static_address = (binding.duration == Duration::Static
                        && self.dll_storage(index) != Some(super::DllStorage::Import))
                        || (binding.kind == BindingKind::Function
                            && !(binding.linkage == super::Linkage::None && binding.scope != 0));
                    info.category = match binding.kind {
                        | BindingKind::Function => ValueCategory::FunctionDesignator,
                        | BindingKind::Enumerator => ValueCategory::Rvalue,
                        | BindingKind::Typedef => {
                            info.ty = self.types.unknown();
                            ValueCategory::Rvalue
                        },
                        | _ => self.object_category(info.ty),
                    };
                    info.ice = binding.kind == BindingKind::Enumerator;
                    if info.ice {
                        info.integer = binding.value;
                        info.constant = ConstantClass::Arithmetic;
                    } else if binding.kind == BindingKind::Object
                        && binding.value.is_some()
                        && self.context.configuration.gnu_extensions()
                        // Clang's evaluator reads no weak object, whose value
                        // may be another definition's; GCC folds it.
                        && !(self.context.configuration.compiler_identity().rules()
                            == RuleSet::Clang
                            && !self.main_declarator
                            && self.value_may_be_weak(index))
                    {
                        // Not a C99 constant expression (§6.6p6-8); GCC folds
                        // it, as §6.6p10 allows.
                        info.integer = binding.value;
                        info.constant = ConstantClass::Arithmetic;
                    }
                    self.constexpr_self_reference(index, name);
                    // C23 §6.6p7: a `constexpr` object's name is a named
                    // constant.
                    if let Some(&initializer) = self.named_objects.get(&index) {
                        self.read_named_constant(
                            &mut info,
                            super::ConstantPlace {
                                initializer,
                                offset: 0,
                                bit_field: None,
                            },
                        );
                    }
                } else if !self_reference && !e.recovered && !self.builtin_name(name) {
                    let kind = if self.functions.current.is_some() {
                        SemanticErrorKind::UndeclaredIdentifier
                    } else {
                        SemanticErrorKind::UndeclaredOutsideFunction
                    };
                    self.error(kind, name.source_vectors, Some(name.name), None);
                }
            },
            | E::Constant(Constant::Integer(value)) => {
                let scalar = match value {
                    | IntegerTokenType::Int(_) => Scalar::Int,
                    | IntegerTokenType::UnsignedInt(_) => Scalar::UnsignedInt,
                    | IntegerTokenType::Long(_) => Scalar::Long,
                    | IntegerTokenType::UnsignedLong(_) => Scalar::UnsignedLong,
                    | IntegerTokenType::LongLong(_) => Scalar::LongLong,
                    | IntegerTokenType::UnsignedLongLong(_) => Scalar::UnsignedLongLong,
                    // C23 §6.4.4.2p6: a `wb` constant has the narrowest
                    // bit-precise type that holds its value (and a sign bit).
                    | IntegerTokenType::BitInt(_, width, unsigned) => {
                        info.ty = self.types.intern(TypeKind::BitInt {
                            width:  u32::from(width),
                            signed: !unsigned,
                        });
                        info.integer = Some(Integer {
                            value:  value.into(),
                            bits:   u32::from(width),
                            signed: !unsigned,
                            wide:   None,
                        });
                        info.ice = true;
                        info.constant = ConstantClass::Arithmetic;
                        self.retain_expression(info);
                        return;
                    },
                    | IntegerTokenType::Imaginary(magnitude, kind) => {
                        self.imaginary_integer(&mut info, magnitude.get(), kind);
                        self.retain_expression(info);
                        return;
                    },
                    | IntegerTokenType::WideBitInt(spelling, width, unsigned) => {
                        info.ty = self.types.intern(TypeKind::BitInt {
                            width,
                            signed: !unsigned,
                        });
                        let spelling = self.context.string_cache.at(spelling);
                        info.integer = Some(self.wide.literal(spelling, width, !unsigned));
                        info.ice = true;
                        info.constant = ConstantClass::Arithmetic;
                        self.retain_expression(info);
                        return;
                    },
                };
                info.ty = self.types.scalar(scalar);
                if let Some((bits, signed)) = self.integer_type(info.ty) {
                    info.integer = Some(Integer {
                        value: value.into(),
                        bits,
                        signed,
                        wide: None,
                    });
                }
                info.ice = true;
                info.constant = ConstantClass::Arithmetic;
            },
            | E::Constant(Constant::Char(value)) => {
                if let CharacterTokenType::MultiChar(packed) = value {
                    self.report_multicharacter_constant(e, packed);
                }
                // C11 §6.4.4.4p11: `u` and `U` constants have `char16_t` and
                // `char32_t` type; C23 §6.4.4.5p12: `u8` (a C23 construct in
                // every mode) has `char8_t`.
                let scalar = match value {
                    | CharacterTokenType::WideChar(_) => self.types.target.wchar_t,
                    | CharacterTokenType::EncodedChar(_, LiteralEncoding::Utf8) =>
                        Scalar::UnsignedChar,
                    | CharacterTokenType::EncodedChar(_, encoding) =>
                        self.encoded_character_type(encoding),
                    | _ => Scalar::Int,
                };
                info.ty = self.types.scalar(scalar);
                let value = i128::from(value.target_value(&self.types.target));
                let (bits, signed) = self
                    .integer_type(info.ty)
                    .expect("character type is integer");
                info.integer = Some(Integer {
                    value,
                    bits,
                    signed,
                    wide: None,
                });
                info.ice = true;
                info.constant = ConstantClass::Arithmetic;
            },
            | E::Nullptr => {
                info.ty = self.types.intern(TypeKind::Nullptr);
                info.integer = Some(Integer::int(0).cast(64, false));
                info.constant = ConstantClass::Address;
            },
            // C23 §6.4.4.6p3: `false` and `true` are constants of type
            // `bool`.
            | E::Boolean(value) => {
                info.ty = self.types.scalar(Scalar::Bool);
                info.integer = Some(Integer::boolean(value));
                info.ice = true;
                info.constant = ConstantClass::Arithmetic;
            },
            | E::Constant(Constant::Float(value))
                if let Some((scalar, folded)) = binary128_constant(value) =>
            {
                info.ty = self.types.scalar(scalar);
                info.set_binary128(Some(folded));
                info.constant = ConstantClass::Arithmetic;
            },
            // C23 §6.4.4.3p5: a decimal floating constant has the type its
            // suffix names.
            | E::Constant(Constant::Float(value)) if let Some(decimal) = value.decimal_value() =>
                self.type_decimal_constant(&mut info, decimal),
            | E::Constant(Constant::Float(value)) => {
                let value = self.directed_constant(e, value);
                info.ty = self.types.scalar(match value {
                    | FloatTokenType::Float(_) => Scalar::Float,
                    | FloatTokenType::Double(_) => Scalar::Double,
                    | FloatTokenType::LongDouble(_) => Scalar::LongDouble,
                    | FloatTokenType::ImaginaryFloat(_) => Scalar::ComplexFloat,
                    | FloatTokenType::ImaginaryDouble(_) => Scalar::ComplexDouble,
                    | FloatTokenType::ImaginaryLongDouble(_) => Scalar::ComplexLongDouble,
                    | FloatTokenType::Float32(_) => Scalar::Float32,
                    | FloatTokenType::Float64(_) => Scalar::Float64,
                    | FloatTokenType::Float32x(_) => Scalar::Float32x,
                    | FloatTokenType::Float64x(_) => Scalar::Float64x,
                    | FloatTokenType::Float16(_) => Scalar::Float16,
                    | FloatTokenType::BFloat16(_) => Scalar::BFloat16,
                    | FloatTokenType::ImaginaryFloat16(_) => Scalar::Float16.complex_type(),
                    | FloatTokenType::ImaginaryFloat32(_) => Scalar::ComplexFloat32,
                    | FloatTokenType::ImaginaryFloat64(_) => Scalar::ComplexFloat64,
                    | FloatTokenType::ImaginaryFloat32x(_) => Scalar::ComplexFloat32x,
                    | FloatTokenType::ImaginaryFloat64x(_) => Scalar::ComplexFloat64x,
                    | _ => {
                        self.retain_expression(info);
                        return;
                    },
                });
                info.set_floating(Some(Floating::real(match value {
                    | FloatTokenType::Float(value) | FloatTokenType::Float32(value) =>
                        LongDouble::from_double(f64::from(value)),
                    | FloatTokenType::Double(value)
                    | FloatTokenType::Float64(value)
                    | FloatTokenType::Float32x(value) => LongDouble::from_double(value.get()),
                    | FloatTokenType::LongDouble(value) | FloatTokenType::Float64x(value) => value,
                    | FloatTokenType::Float16(value) => LongDouble::from_double(f64::from(
                        self.half_constant(value, HalfFormat::Binary16),
                    )),
                    | FloatTokenType::BFloat16(value) => LongDouble::from_double(f64::from(
                        self.half_constant(value, HalfFormat::BFloat16),
                    )),
                    | _ => LongDouble::ZERO,
                })));
                info.set_floating(match value {
                    | FloatTokenType::ImaginaryFloat(value)
                    | FloatTokenType::ImaginaryFloat32(value) => Some(Floating {
                        real: LongDouble::ZERO,
                        imag: LongDouble::from_double(f64::from(value)),
                    }),
                    | FloatTokenType::ImaginaryDouble(value)
                    | FloatTokenType::ImaginaryFloat64(value)
                    | FloatTokenType::ImaginaryFloat32x(value) => Some(Floating {
                        real: LongDouble::ZERO,
                        imag: LongDouble::from_double(value.get()),
                    }),
                    | FloatTokenType::ImaginaryLongDouble(value)
                    | FloatTokenType::ImaginaryFloat64x(value) => Some(Floating {
                        real: LongDouble::ZERO,
                        imag: value,
                    }),
                    // The imaginary part has the value a real `f16`
                    // constant has, excess precision included.
                    | FloatTokenType::ImaginaryFloat16(value) => Some(Floating {
                        real: LongDouble::ZERO,
                        imag: LongDouble::from_double(f64::from(
                            self.half_constant(value, HalfFormat::Binary16),
                        )),
                    }),
                    | _ => info.floating(),
                });
                info.constant = ConstantClass::Arithmetic;
            },
            | E::StringLiteral(value) => {
                let (element, count) = self.string_type(value);
                info.ty = self
                    .types
                    .intern(TypeKind::Array(element, ArrayBound::Constant(count)));
                info.category = ValueCategory::Lvalue;
                info.static_address = true;
            },
            | E::Parenthesized { expression } => {
                info = ExpressionInfo {
                    expression: e,
                    ..self.expression_info(expression)
                };
                if let Some(labels) = self.control.difference_labels(expression) {
                    self.control.record_difference(e, labels);
                }
            },
            | E::LabelAddress(_) => {
                // GNU extension: GCC "Labels as Values". `&&label` is a
                // `void *` address constant of the enclosing function.
                let void = self.types.scalar(Scalar::Void);
                info.ty = self.types.intern(TypeKind::Pointer(void));
                info.constant = ConstantClass::Address;
            },
            | E::Generic(generic) => info = self.type_generic(e, generic),
            | E::Unary {
                operator,
                operand_expression,
            } => {
                info = self.type_unary(e, operator, self.expression_info(operand_expression));
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } => {
                if operator == BinaryOperator::Comma
                    && (self.unused.values || (self.unused.results && self.discard_marks()))
                {
                    self.check_comma_left(left_expression, e);
                }
                let left = self.expression_info(left_expression);
                let right = self.expression_info(right_expression);
                self.string_plus_int(e, operator, left, right);
                // GNU: bcc refuses some operators of a hardbool operand.
                info = match self.hardbool_operation(e, operator, left, right) {
                    | Some(refused) => refused,
                    | None => self.type_binary(e, operator, left, right),
                };
                self.check_operator_warnings(e, operator, left_expression, right_expression);
            },
            | E::Conditional(c) | E::OmittedConditional(c) => {
                info = self.type_conditional(e, c);
                if matches!(e.kind, E::Conditional(_)) {
                    self.check_conditional_warnings(e, c);
                }
            },
            | E::SizeofType(name) | E::AlignofType(name) => {
                info = self.sizeof_type_result(e, name);
                // GNU: a record the operand defines is laid out all the same.
                if info.ice || matches!(e.kind, E::AlignofType(_)) {
                    self.unevaluated_layouts(std::ptr::from_ref(e).addr());
                }
            },
            | E::SizeofExpr(operand) | E::AlignofExpr(operand) => {
                let operand_syntax = operand;
                let operand = self.expression_info(operand);
                info = self.type_sizeof(
                    e,
                    if matches!(e.kind, E::AlignofExpr(_)) {
                        self.aligned_operand_type(operand_syntax, &operand)
                    } else {
                        operand.ty
                    },
                    operand.bit_field,
                    matches!(e.kind, E::AlignofExpr(_)),
                );
                // A function's `aligned` attribute replaces the alignment of
                // its type, in GCC and Clang alike.
                if matches!(e.kind, E::AlignofExpr(_))
                    && matches!(
                        self.types.nodes[operand.ty.index],
                        TypeKind::Function { .. }
                    )
                    && let Some(binding) = operand.binding
                    && let Some(alignment) = self.code_alignment(binding)
                    && let Some(integer) = info.integer.as_mut()
                {
                    integer.value = i128::from(alignment);
                }
                if info.ice || matches!(e.kind, E::AlignofExpr(_)) {
                    self.unevaluated_layouts(std::ptr::from_ref(e).addr());
                }
                if matches!(e.kind, E::SizeofExpr(_)) {
                    _ = self.size_query_sites.insert(
                        std::ptr::from_ref(e).addr(),
                        super::SizeQueryFacts {
                            formula: None,
                            site:    super::BoundSiteFacts {
                                ty:                  operand.ty,
                                bounds:              &[],
                                operand_evaluations: &[],
                            },
                            operand: (!info.ice).then_some(operand_syntax),
                        },
                    );
                }
            },
            | E::Cast {
                target_type,
                operand_expression,
            } => {
                let target = self
                    .resolved_type_names
                    .get(&super::type_name_identity(target_type))
                    .copied()
                    .unwrap_or_else(|| self.types.unknown());
                info = self.cast_with_order(e, target, self.expression_info(operand_expression));
            },
            | E::DirectMember {
                base_expression,
                member,
            }
            | E::IndirectMember {
                base_expression,
                member,
            } => {
                info = self.type_member(
                    e,
                    self.expression_info(base_expression),
                    member,
                    matches!(e.kind, E::IndirectMember { .. }),
                );
                // C23 §6.6p15: `.` on a structure or union constant forms a
                // named constant.
                if matches!(e.kind, E::DirectMember { .. }) && !self.types.unanalyzed(info.ty) {
                    self.member_constant(&mut info, base_expression, member);
                }
            },
            | E::Call {
                function_expression,
                arguments,
            } => {
                // C99 §6.5.1p5: parentheses preserve the callee designation.
                // GNU vector builtins retain constraints through parentheses.
                let vector_callee = self.selected_designator(function_expression);
                let callee = self.expression_info(vector_callee).binding;
                self.note_direct_call(e, callee);
                let intrinsic = self
                    .expression_info(vector_callee)
                    .binding
                    .is_some_and(|id| self.bindings[id].origin.is_intrinsic());
                // Clang's context for each argument's conversion is the
                // call, which begins where its callee does.
                info = self.with_conversion_context(e.source_vectors, |analyzer| {
                    if intrinsic
                        && let Some(info) =
                            analyzer.common_builtin_call(e, function_expression, arguments)
                    {
                        info
                    } else {
                        let mut info = analyzer.type_call(
                            e,
                            analyzer.expression_info(function_expression),
                            arguments,
                        );
                        if intrinsic {
                            analyzer.fold_absolute_value(
                                &mut info,
                                vector_callee,
                                arguments.as_slice(),
                            );
                        }
                        info
                    }
                });
            },
            | E::Builtin(b) => {
                info = self.type_builtin(e, b);
            },
            | E::CompoundLiteral {
                type_name,
                initializer,
            } => info = self.type_compound_literal(e, type_name, initializer),
            | E::StatementExpression(statement) =>
                info = self.type_statement_expression(e, statement),
            // Unmodeled extensions retain unknown results and suppress
            // constraints.
            | _ => {},
        }
        self.drop_dynamic_value(e, &mut info, exceptions);
        if info.unfolded_binary128 {
            info.integer = None;
            info.set_floating(None);
            info.set_binary128(None);
            info.ice = false;
        }
        if e.recovered {
            info.unfolded_binary128 = false;
            info.ty = self.types.unknown();
            info.integer = None;
            info.set_floating(None);
            info.set_binary128(None);
            info.ice = false;
            info.constant = ConstantClass::None;
        }
        // GNU vector lane designation survives parentheses and selections.
        // The address-of constraint below extends C99 §6.5.3.2p1.
        if let E::Binary {
            operator: BinaryOperator::Subscript,
            left_expression,
            ..
        } = e.kind
            && self
                .vector(
                    self.types
                        .non_atomic(self.expression_info(left_expression).ty),
                )
                .is_some()
        {
            info.vector_role = VectorRole::Element;
        }
        self.note_gcc_addressable_operand(e, &info);
        // Size/alignment and generic controlling operands are unevaluated.
        // Generic selection already copied only its selected expression.
        let atomic_cast = match e.kind {
            | E::Unary {
                operand_expression, ..
            } => self.expression_info(operand_expression).atomic_cast(),
            | E::Binary {
                left_expression,
                right_expression,
                ..
            } =>
                self.expression_info(left_expression).atomic_cast()
                    || self.expression_info(right_expression).atomic_cast(),
            | E::Conditional(c) | E::OmittedConditional(c) =>
                self.expression_info(c.condition_expression).atomic_cast()
                    || self.expression_info(c.then_expression).atomic_cast()
                    || self.expression_info(c.else_expression).atomic_cast(),
            | E::Cast {
                operand_expression, ..
            } =>
                matches!(self.types.nodes[info.ty.index], TypeKind::Atomic(_))
                    || self.expression_info(operand_expression).atomic_cast(),
            | _ => false,
        };
        if info.atomic_cast() || atomic_cast {
            info.folding = ConstantFolding::AtomicCast;
            info.ice = false;
        } else {
            self.operand_folding(e, &mut info);
        }
        if let E::StatementExpression(block) = e.kind {
            self.close_block_effects();
            self.retain_statement_expression(e, block, info.ty);
        }
        // A `~` this steps through to, and one this took the value of
        // without converting it to `_Bool`.
        if !self.bool_negations.is_empty() {
            self.note_negation_holder(e, info.selected_expression);
            self.flush_negations(None, self.expression_depth);
        }
        self.retain_expression(info);
    }

    /// The result of the statement expression `e` with body `statement`:
    /// the value of its final expression statement, or `void`. Outside a
    /// function it was refused unread, and its type stays unknown
    /// ([`Self::statement_expression_outside_function`]).
    /// GNU extension: GCC manual, "Statement Exprs".
    fn type_statement_expression(
        &mut self,
        e: &'tu Expression<'tu>,
        statement: &'tu crate::translation_phases::parsing::syntax::Statement<'tu>,
    ) -> ExpressionInfo<'tu> {
        if self.statement_expression_outside_function(e) {
            return Self::expression_result(e, self.types.unknown());
        }
        let Some((_, tail)) = self.statement_expression_tail(statement) else {
            return Self::expression_result(e, self.types.scalar(Scalar::Void));
        };
        // GNU extension: GCC "Statement Exprs" returns the value of the
        // final expression statement. Its ValueExpression work already
        // recorded C99 §6.3.2.1p2-4 conversions (p. 46; PDF p. 58), even
        // under an enclosing sizeof. Reuse their type without recording them
        // twice. The result is a value, without the tail's lvalue/bit-field
        // identity; block effects prevent constant folding.
        // <https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html>
        let tail = self.expression_info(tail);
        let (ty, _) = self.value_conversion(tail);
        let mut info = Self::expression_result(e, ty);
        info.unfolded_binary128 = tail.unfolded_binary128;
        info.reverse_storage = self.sequence_storage_order(tail);
        // GCC keeps a bit-field tail's own type: `({ s.u40; }) + 1`.
        info.promotion_width = tail.promotion_width.filter(|_| self.gcc_identity());
        info
    }

    /// The type GNU `__alignof__` and `_Alignof` of an expression query: the
    /// operand's, with the alignment of the place it designates. An array of
    /// unknown size has its element type's alignment: under Clang's rules
    /// whatever the expression, under GCC's only a declared object or member
    /// (a flexible array member, `extern int a[];`), as GCC refuses
    /// `__alignof__ (*(int (*)[]) p)` as incomplete.
    /// GNU extension: GCC manual, "Alignment".
    fn aligned_operand_type(
        &self,
        syntax: &Expression<'tu>,
        operand: &ExpressionInfo<'tu>,
    ) -> TypeId {
        let mut named = syntax;
        while let ExpressionType::Parenthesized { expression } = named.kind {
            named = expression;
        }
        let declared = matches!(
            named.kind,
            ExpressionType::Identifier(_)
                | ExpressionType::DirectMember { .. }
                | ExpressionType::IndirectMember { .. }
        );
        let queried = match self.types.nodes[operand.ty.index] {
            | TypeKind::Array(element, ArrayBound::Incomplete)
                if declared
                    || self.context.configuration.compiler_identity().rules() == RuleSet::Clang =>
                element,
            | _ => operand.ty,
        };
        operand
            .place_alignment()
            .map_or(queried, |alignment| queried.with_alignment(alignment))
    }

    /// Clang's `-pedantic` note that `_Alignof` or `alignof` of an array
    /// type of unknown size is a C2y extension before C2y, in its words
    /// ("'alignof' on an incomplete array type is a C2y extension",
    /// `-Wc2y-extensions`); GNU `__alignof__` is no ISO operator and goes
    /// unreported; nor is it inside `__extension__`. C23 forbids it
    /// (§6.5.4.4p1, p. 82; PDF p. 95), and C2y allows it.
    fn alignof_incomplete_array(&mut self, e: &'tu Expression<'tu>) {
        let Some(keyword) = e.operator_source_vectors else {
            return;
        };
        if matches!(
            self.context.source_spelling(keyword),
            Some("_Alignof" | "alignof")
        ) && !self.under_extension()
        {
            self.context.report_alignof_incomplete_array(keyword);
        }
    }

    /// The result of `sizeof` or `_Alignof` of the type name `name`.
    /// C99: §6.5.3.4, p. 80; PDF p. 92.
    fn sizeof_type_result(
        &mut self,
        e: &'tu Expression<'tu>,
        name: &'tu crate::translation_phases::parsing::declaration_syntax::TypeName<'tu>,
    ) -> ExpressionInfo<'tu> {
        let ty = self
            .resolved_type_names
            .get(&super::type_name_identity(name))
            .copied()
            .unwrap_or_else(|| self.types.unknown());
        let align = matches!(e.kind, ExpressionType::AlignofType(_));
        // Clang takes the alignment of an array type of unknown size, its
        // element's (a C2y change, which it accepts in every mode); GCC 14
        // refuses it as incomplete.
        let ty = match self.types.nodes[ty.index] {
            | TypeKind::Array(element, ArrayBound::Incomplete)
                if align
                    && self.context.configuration.compiler_identity().rules() == RuleSet::Clang =>
            {
                self.alignof_incomplete_array(e);
                element.with_alignment(ty.alignment)
            },
            | _ => ty,
        };
        let info = self.type_sizeof(e, ty, None, align);
        if matches!(e.kind, ExpressionType::SizeofType(_))
            && let Some(site) = self.type_name_sites.get(&super::type_name_identity(name))
        {
            // C99 6.5.3.4p2: constant sizeof does not execute its
            // type operand, even when a pointer is VM through its
            // pointee. The declaration/cast site still retains
            // typeof's operand evaluation independently.
            _ = self.size_query_sites.insert(
                std::ptr::from_ref(e).addr(),
                super::SizeQueryFacts {
                    formula: None,
                    operand: None,
                    site:    super::BoundSiteFacts {
                        bounds: if info.ice { &[] } else { site.bounds },
                        ty,
                        operand_evaluations: if info.ice {
                            &[]
                        } else {
                            site.operand_evaluations
                        },
                    },
                },
            );
        }
        info
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Types the compound literal `e` of the type `type_name` names, as an
    /// object its `initializer` initializes: its storage-class specifiers
    /// give its storage duration, as [`Self::literal_storage`] tells, and a
    /// `constexpr` one is a `const` named constant. Clang's identity
    /// rejects the specifiers, as Clang parses none.
    /// C99: §6.5.2.5 paragraphs 1-6, pp. 75-76; PDF pp. 87-88. C23 (N3220):
    /// §6.5.3.6 paragraphs 4-7, p. 79; PDF p. 92.
    fn type_compound_literal(
        &mut self,
        e: &'tu Expression<'tu>,
        type_name: &'tu crate::translation_phases::parsing::declaration_syntax::TypeName<'tu>,
        initializer: &'tu crate::translation_phases::parsing::declaration_syntax::Initializer<'tu>,
    ) -> ExpressionInfo<'tu> {
        let mut info = Self::expression_result(e, self.types.unknown());
        let ty = self
            .resolved_type_names
            .get(&super::type_name_identity(type_name))
            .copied()
            .unwrap_or_else(|| self.types.unknown());
        let specifiers = type_name.declaration_specifiers;
        // C23 §6.5.3.6p4: a `constexpr` literal is a `constexpr` object, so
        // its type is `const`.
        let mut constexpr = Self::constexpr_storage(specifiers.extensions);
        let clang_storage = self.context.configuration.compiler_identity().rules()
            == RuleSet::Clang
            && !type_name.recovered
            && literal_storage_class(specifiers);
        if clang_storage {
            self.error(
                SemanticErrorKind::LiteralStorageClass,
                specifiers.source_vectors,
                None,
                None,
            );
            constexpr = false;
        }
        let ty = if constexpr && !self.types.unanalyzed(ty) {
            self.types.const_object(ty)
        } else {
            ty
        };
        let errors_before = self.semantic_errors;
        // Clang's error leaves a literal without storage-class specifiers.
        let (duration, register) = if clang_storage {
            let duration = if self.scope == 0 {
                Duration::Static
            } else {
                Duration::Automatic
            };
            (duration, false)
        } else {
            self.literal_storage(e, type_name)
        };
        // §6.5.2.5p1 excludes variable length array types; a pointer to one
        // is a valid compound literal type, and under Clang's rules, which
        // leave a pointed-to bound variable length, an array of such
        // pointers too.
        let clang =
            self.clang_declarator_rules() && !self.main_declarator && !self.unmeasured_type(ty);
        if !self.types.unanalyzed(ty)
            && ((matches!(self.types.nodes[ty.index], TypeKind::Array(..))
                && if clang {
                    self.clang_variable_array(ty)
                } else {
                    self.variably_modified(ty)
                })
                || (!self.complete_object(ty)
                    && !matches!(
                        self.types.nodes[ty.index],
                        TypeKind::Array(_, ArrayBound::Incomplete)
                    )))
        {
            info = self.invalid_expression(e, SemanticErrorKind::InvalidCompoundLiteral);
        } else {
            // A compound literal's flexible array member stays empty.
            let static_storage = duration.is_static_or_thread();
            info.ty = self
                .check_initializer(ty, initializer, static_storage, false, None)
                .0;
            if static_storage && self.scope != 0 {
                self.inline_static_literal(e, info.ty);
            }
            self.fold_compound_literal(&mut info, initializer);
            if constexpr {
                self.constexpr_literal(&mut info, initializer, errors_before);
            }
        }
        info.category = self.object_category(info.ty);
        // A thread-local literal's address is the evaluating thread's, no
        // address constant (C11 §6.6p9).
        info.static_address = duration == Duration::Static;
        info.register = register;
        info
    }

    /// Carries into `info`, the result of `e`, the folding its operands
    /// had.
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108.
    fn operand_folding(&self, e: &'tu Expression<'tu>, info: &mut ExpressionInfo<'tu>) {
        use ExpressionType as E;
        if self.context.configuration.folds_exceptional_constants()
            && let Some(folding) = self.carried_exceptional(e, info)
        {
            info.folding = folding;
            info.ice = false;
            return;
        }
        // C99 §6.6p10 permits additional constant forms. Preserve the
        // GNU-folded address difference and compound literal value
        // through enclosing arithmetic, a literal's read over an
        // address's; evaluate reports them through the existing
        // extension policy.
        let operands = match e.kind {
            | E::Cast {
                operand_expression, ..
            }
            | E::Unary {
                operand_expression, ..
            } => [Some(operand_expression), None, None],
            | E::Binary {
                left_expression,
                right_expression,
                ..
            } => [Some(left_expression), Some(right_expression), None],
            | E::Conditional(c) | E::OmittedConditional(c) => [
                Some(c.condition_expression),
                Some(c.then_expression),
                Some(c.else_expression),
            ],
            | _ => [None; 3],
        };
        let operands = operands.map(|operand| operand.map(|o| self.expression_info(o)));
        // GCC's overflow mark follows arithmetic and the operand `?:`
        // selects, not a comparison, a logical operator or a conversion to
        // `_Bool`, whose result is a fresh constant, though still no integer
        // constant expression.
        let marked = |operand: Option<ExpressionInfo<'tu>>| {
            operand.is_some_and(|o| o.folding == ConstantFolding::Overflow && o.integer.is_some())
        };
        let carried = match e.kind {
            | E::Binary { operator, .. } =>
                matches!(
                    operator,
                    BinaryOperator::Multiplication
                        | BinaryOperator::Division
                        | BinaryOperator::Modulo
                        | BinaryOperator::Addition
                        | BinaryOperator::Subtraction
                        | BinaryOperator::LeftShift
                        | BinaryOperator::RightShift
                        | BinaryOperator::BitwiseAnd
                        | BinaryOperator::BitwiseXor
                        | BinaryOperator::BitwiseOr
                ) && (marked(operands[0]) || marked(operands[1])),
            | E::Unary { operator, .. } =>
                operator != UnaryOperator::LogicalNot && marked(operands[0]),
            | E::Cast { .. } =>
                !matches!(
                    self.types.nodes[self.types.non_atomic(info.ty).index],
                    TypeKind::Scalar(Scalar::Bool)
                ) && marked(operands[0]),
            | E::Conditional(_) | E::OmittedConditional(_) => {
                let truth = operands[0].and_then(|o| o.integer).map(|v| !v.is_zero());
                match (truth, e.kind) {
                    | (Some(true), E::OmittedConditional(_)) => marked(operands[0]),
                    | (Some(true), _) => marked(operands[1]),
                    | (Some(false), _) => marked(operands[2]),
                    | (None, _) => false,
                }
            },
            | _ => false,
        };
        if info.integer.is_some()
            && operands
                .iter()
                .flatten()
                .any(|o| o.folding.overflowed() && o.integer.is_some())
        {
            info.folding = if carried {
                ConstantFolding::Overflow
            } else {
                ConstantFolding::OverflowOperand
            };
        } else if operands.iter().flatten().any(|o| o.folded_literal()) {
            info.folding = ConstantFolding::CompoundLiteral;
        } else if operands.iter().flatten().any(|o| o.folded_address()) {
            info.folding = ConstantFolding::Address;
        }
    }
}

/// Retained result keyed by immutable expression identity. The sequence is
/// deterministic postorder; identities are never printed as host addresses.
/// C99: §6.5p1, p. 67; PDF p. 79; §6.3.2.1, pp. 46-47; PDF pp. 58-59.
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Independent retained facts describe category, address eligibility and constant \
              evaluation; none is a state transition."
)]
pub(crate) struct ExpressionInfo<'tu> {
    pub(crate) expression: &'tu Expression<'tu>,
    /// Selected operand identity for address decomposition.
    /// C11: §6.5.1.1p4, p. 79; PDF p. 97; GNU `choose_expr` follows it.
    /// Constant address conditionals: C99 §6.5.15p4, p. 90; PDF p. 102.
    pub(crate) selected_expression: Option<&'tu Expression<'tu>>,
    /// The whole operand is skipped by Clang code generation.
    pub(crate) elided: bool,
    /// Function code computes a different value than `integer` and
    /// `floating`, which hold Clang's constant-context value: the operand
    /// holds a `__builtin_constant_p` whose emitted value is one where a
    /// constant context reads zero. Lowering evaluates it structurally.
    /// GNU extension: GCC manual, "Other Builtins".
    pub(crate) runtime_query: bool,
    /// The operand holds a `__builtin_constant_p` that an optimizing
    /// compilation answers late, after inlining and constant propagation
    /// (`Analyzer::constant_query_answered_late`). `integer` holds the
    /// answer of a compilation that does not optimize, zero, and stays the
    /// value wherever a constant is required; lowering evaluates the
    /// operand structurally when the optimizer will run.
    /// GNU extension: GCC manual, "Other Builtins".
    pub(crate) late_query: bool,
    /// The value reads a folded `__builtin_assoc_barrier`, which GCC folds
    /// wherever a constant is required but never in an array bound: the
    /// array is variable length.
    /// GNU extension: GCC manual, "Other Builtins".
    pub(crate) assoc_barrier: bool,
    pub(crate) ty: TypeId,
    /// Arithmetic type before the final compound-assignment conversion.
    pub(crate) operation_type: Option<TypeId>,
    /// Alignment guaranteed by the containing place and resolved member offset.
    /// It survives independently of contextual destination-type conversions.
    /// C99: §6.7.2.1p12, p. 103; PDF p. 115; GNU packed extension.
    /// Stored as log2(bytes) + 1, so the optional fact uses one byte.
    pub(in crate::translation_phases::semantic_analysis) place_alignment: Option<NonZeroU8>,
    pub(crate) category: ValueCategory,
    pub(crate) binding: Option<usize>,
    pub(crate) bit_field: Option<u32>,
    /// Width used by integer promotions, independent of bit-field designation.
    /// GCC/Clang preserve it through comma, assignment and prefix updates;
    /// casts and postfix updates produce ordinary values of the declared type.
    /// C99: §6.3.1.1p2, pp. 42-43; PDF pp. 54-55.
    /// Checked integer bit-fields have at most 128 bits; one byte fits the
    /// retained record's existing padding.
    pub(in crate::translation_phases::semantic_analysis) promotion_width: Option<NonZeroU8>,
    pub(crate) register: bool,
    /// What the GNU vector extension makes of the expression; one byte for
    /// two exclusive facts, as a lane is no vector.
    pub(crate) vector_role: VectorRole,
    /// GCC's `scalar_storage_order`: the designated object, or what the
    /// value points to, is stored in the byte order opposite the target's.
    pub(crate) reverse_storage: ReverseStorage,
    /// Whether designation can form an address constant without reading an
    /// object.
    pub(crate) static_address: bool,
    /// An arithmetic constant containing a binary128 operation that is not
    /// folded (the product or quotient of two complex values), retained
    /// without approximate folding.
    pub(crate) unfolded_binary128: bool,
    /// The folded value of a floating constant: a standard floating value
    /// in the host carrier, a binary128 value computed with IEEE binary128
    /// arithmetic, or a decimal value. A constant has one floating type, so
    /// one slot holds any of them and the record keeps its size; read it
    /// through [`Self::floating`], [`Self::binary128`] and
    /// [`Self::decimal`].
    pub(in crate::translation_phases::semantic_analysis) folded: Option<FoldedFloating>,
    pub(crate) integer: Option<Integer>,
    pub(crate) ice: bool,
    pub(crate) constant: ConstantClass,
    pub(crate) folding: ConstantFolding,
}

/// The GNU vector extension's facts about an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VectorRole {
    None,
    /// A lane, which remains assignable but has no address.
    Element,
    /// A GCC vector comparison's mask, which GCC types as an opaque vector
    /// that converts to any vector of its size.
    OpaqueMask,
}

impl ExpressionInfo<'_> {
    /// Whether the expression designates a lane of a GNU vector.
    pub(crate) fn vector_element(&self) -> bool {
        self.vector_role == VectorRole::Element
    }

    /// Whether the expression is a GCC vector comparison's opaque mask.
    pub(crate) fn opaque_vector(&self) -> bool {
        self.vector_role == VectorRole::OpaqueMask
    }

    /// The folded value of a constant of standard floating type.
    pub(crate) fn floating(&self) -> Option<Floating> {
        match self.folded {
            | Some(FoldedFloating::Standard(value)) => Some(value),
            | _ => None,
        }
    }

    /// The folded value of a constant of binary128 type.
    pub(crate) fn binary128(&self) -> Option<Binary128Value> {
        match self.folded {
            | Some(FoldedFloating::Binary128(bytes)) => Some(Binary128Value::from_bytes(bytes)),
            | _ => None,
        }
    }

    /// The folded value of a constant of decimal floating type.
    pub(crate) fn decimal(&self) -> Option<Decimal> {
        match self.folded {
            | Some(FoldedFloating::Decimal(bytes, format)) =>
                Some(Decimal::from_bits(u128::from_le_bytes(bytes), format)),
            | _ => None,
        }
    }

    /// Records a decimal value; `None` clears only such a value.
    pub(crate) fn set_decimal(&mut self, value: Option<Decimal>) {
        match value {
            | Some(value) =>
                self.folded = Some(FoldedFloating::Decimal(
                    value.bits.to_le_bytes(),
                    value.format,
                )),
            | None if self.decimal().is_some() => self.folded = None,
            | None => {},
        }
    }

    /// Records a standard floating value; `None` clears only such a value.
    pub(crate) fn set_floating(&mut self, value: Option<Floating>) {
        match value {
            | Some(value) => self.folded = Some(FoldedFloating::Standard(value)),
            | None if self.floating().is_some() => self.folded = None,
            | None => {},
        }
    }

    /// Records a binary128 value; `None` clears only such a value.
    pub(crate) fn set_binary128(&mut self, value: Option<Binary128Value>) {
        match value {
            | Some(value) => self.folded = Some(FoldedFloating::Binary128(value.to_bytes())),
            | None if self.binary128().is_some() => self.folded = None,
            | None => {},
        }
    }
}

/// The slot behind [`ExpressionInfo::floating`],
/// [`ExpressionInfo::binary128`] and [`ExpressionInfo::decimal`]. A
/// binary128 or decimal value is kept as bytes, so the slot has byte
/// alignment and the size of the standard value alone.
#[derive(Debug, Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum FoldedFloating {
    Standard(Floating),
    Binary128([u8; 32]),
    /// A decimal floating value's encoding, little-endian, and its format.
    Decimal([u8; 16], DecimalFormat),
}

impl Analyzer<'_, '_, '_> {
    /// GNU: an integer imaginary constant has the complex type of its real
    /// constant's type, held exactly in the floating carrier as complex
    /// constants are. GNU extension: GCC manual, "Complex Numbers".
    fn imaginary_integer(
        &mut self,
        info: &mut ExpressionInfo<'_>,
        magnitude: u64,
        kind: crate::translation_phases::preprocessing::ImaginaryIntegerKind,
    ) {
        use crate::translation_phases::preprocessing::ImaginaryIntegerKind as K;
        let real = match kind {
            | K::Int => Scalar::Int,
            | K::UnsignedInt => Scalar::UnsignedInt,
            | K::Long => Scalar::Long,
            | K::UnsignedLong => Scalar::UnsignedLong,
            | K::LongLong => Scalar::LongLong,
            | K::UnsignedLongLong => Scalar::UnsignedLongLong,
        };
        info.ty = self.types.scalar(real.complex_type());
        if let Some(imag) =
            self.integer_value(Integer::int(i128::from(magnitude)), crate::ir::Type::F80)
        {
            info.set_floating(Some(Floating {
                real: LongDouble::ZERO,
                imag,
            }));
            info.constant = ConstantClass::Arithmetic;
        }
    }
}

/// Whether a compound literal's specifiers include a storage-class
/// specifier: `constexpr`, `thread_local` or a keyword one.
/// C23 (N3220): §6.5.3.6 paragraph 4, p. 79; PDF p. 92.
fn literal_storage_class(specifiers: DeclarationSpecifiers<'_>) -> bool {
    let mut chain = specifiers.extensions;
    while let Some(item) = chain {
        if matches!(
            item.kind,
            SpecifierExtensionKind::Constexpr | SpecifierExtensionKind::ThreadLocal(_)
        ) {
            return true;
        }
        chain = item.next;
    }
    specifiers.storage_class.is_some()
}

/// The type and value of a binary128 floating constant: `__float128`'s
/// `q` suffix, or `long double` where it is binary128, real or imaginary.
fn binary128_constant(value: FloatTokenType) -> Option<(Scalar, Binary128Value)> {
    let imaginary = |imag| Binary128Value {
        real: crate::binary128::Binary128::zero(false),
        imag,
    };
    Some(match value {
        | FloatTokenType::Float128(value) => (Scalar::Float128, Binary128Value::real(value)),
        | FloatTokenType::LongDouble128(value) => (Scalar::LongDouble, Binary128Value::real(value)),
        | FloatTokenType::ImaginaryLongDouble128(value) =>
            (Scalar::ComplexLongDouble, imaginary(value)),
        | FloatTokenType::ImaginaryFloat128(value) => (Scalar::ComplexFloat128, imaginary(value)),
        | _ => return None,
    })
}
