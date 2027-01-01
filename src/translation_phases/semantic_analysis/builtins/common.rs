//! Common GCC scalar intrinsics. Calls are checked after their operands on
//! the semantic work stack using neutral descriptor contracts.
//! GNU extension: GCC "Other Builtins", "Bit Operation Builtins",
//! "Byte-Swapping Builtins", "Integer Overflow Builtins", and "Stack
//! Allocation". <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Bit-Operation-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Byte-Swapping-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Stack-Allocation.html>
//! C99: §6.5.2.2 paragraphs 2 and 7, pp. 71-72; PDF pp. 83-84.

use crate::{
    builtins::{
        BuiltinDescriptor,
        BuiltinOperation as CommonBuiltin,
        ComplexPart,
        ConstantConstraint,
        ConversionRule,
        OverflowOperation,
    },
    translation_phases::{
        parsing::{
            declaration_syntax::TypeQualifiers,
            syntax::{
                BinaryOperator,
                Expression,
                ExpressionType,
                UnaryOperator,
            },
        },
        semantic_analysis::{
            Analyzer,
            ConstantClass,
            ConversionKind,
            ExpressionInfo,
            Floating,
            Scalar,
            SemanticErrorKind,
            TagKind,
            TypeId,
            TypeKind,
            constants::Binary128Value,
            integer::Integer,
        },
    },
    util::{
        arena_list::ArenaList,
        bump::ArenaVec,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Validates overloaded operands without applying integer promotions to
    /// overflow inputs or the `overflow_p` destination. Constant queries never
    /// evaluate their operand; unknown object bounds use GCC's permitted
    /// answer. GNU extension: GCC manuals linked in this module's
    /// documentation.
    pub(in crate::translation_phases::semantic_analysis) fn common_builtin_call(
        &mut self,
        e: &'tu Expression<'tu>,
        callee: &'tu Expression<'tu>,
        arguments: ArenaList<'tu, &'tu Expression<'tu>>,
    ) -> Option<ExpressionInfo<'tu>> {
        let function = callee;
        let callee = self.selected_designator(callee);
        let ExpressionType::Identifier(name) = callee.kind else {
            return None;
        };
        let binding = self.expression_info(callee).binding?;
        let descriptor = self.bindings[binding].origin.descriptor()?;
        let builtin = descriptor.operation;
        match descriptor.type_rule {
            | crate::builtins::TypeRule::Atomic => {
                let CommonBuiltin::Atomic(atomic) = builtin else {
                    return None;
                };
                return Some(self.atomic_call(e, name.name, atomic, arguments));
            },
            // A prototyped call whose immediates `type_call` checks.
            | crate::builtins::TypeRule::X86Signature => return None,
            | crate::builtins::TypeRule::VectorShuffle =>
                return Some(self.shuffle_vector_builtin(e, arguments)),
            | crate::builtins::TypeRule::GnuShuffle =>
                return Some(self.gnu_shuffle_builtin(e, arguments)),
            | crate::builtins::TypeRule::VectorOverload(operation) =>
                return Some(self.vector_overload(e, name, operation, arguments)),
            | crate::builtins::TypeRule::TypeClassify =>
                return Some(self.classify_type(e, &arguments)),
            | crate::builtins::TypeRule::Math128(rule) =>
                return Some(self.math128_builtin(e, rule, &arguments)),
            | crate::builtins::TypeRule::ClearPadding =>
                return Some(self.clear_padding_builtin(e, arguments.as_slice())),
            | crate::builtins::TypeRule::Tgmath =>
                return Some(self.tgmath_builtin(e, arguments.as_slice())),
            | crate::builtins::TypeRule::StaticChainCall =>
                return Some(self.static_chain_call(e, arguments.as_slice())),
            | crate::builtins::TypeRule::X86ImmediateRules =>
                return Some(self.x86_immediate_rules(e, arguments.as_slice())),
            | crate::builtins::TypeRule::GenericBit => {
                let CommonBuiltin::GenericBit(operation) = builtin else {
                    return None;
                };
                return Some(self.generic_bit_builtin(
                    e,
                    name,
                    descriptor,
                    operation,
                    arguments.as_slice(),
                ));
            },
            | _ => {},
        }
        if builtin == CommonBuiltin::Library {
            return None;
        }
        // A builtin's name is reserved to the implementation (C99 §7.1.3p1),
        // so neither GCC nor Clang reports a call under `-pedantic`; its
        // feature only decides whether the name is a builtin at all.
        let args = arguments.as_slice();
        let (min, max) = descriptor.arity;
        if !(min..=max).contains(&args.len()) {
            self.error(
                SemanticErrorKind::InvalidArgumentCount,
                e.source_vectors,
                None,
                None,
            );
            return Some(Self::expression_result(e, self.types.unknown()));
        }
        if descriptor.type_rule == crate::builtins::TypeRule::Varargs
            && let CommonBuiltin::Varargs(operation) = builtin
        {
            return Some(self.type_varargs(e, operation, args, None));
        }
        let intrinsic_type = self.descriptor_type(descriptor);
        let TypeKind::Function { result, .. } = self.types.nodes[intrinsic_type.index] else {
            return None;
        };
        let mut info = Self::expression_result(e, result);
        // C99 §6.4.5p2 wide string literals, as Clang requires of
        // Microsoft's `__annotation`.
        if descriptor.type_rule == crate::builtins::TypeRule::WideStrings {
            for &argument in args {
                let mut literal = argument;
                while let ExpressionType::Parenthesized { expression } = literal.kind {
                    literal = expression;
                }
                if !matches!(
                    literal.kind,
                    ExpressionType::StringLiteral(
                        crate::translation_phases::preprocessing::StringTokenType::WideString(_)
                    )
                ) {
                    self.error(
                        SemanticErrorKind::AnnotationArgument,
                        argument.source_vectors,
                        None,
                        None,
                    );
                }
            }
        }
        if descriptor.type_rule == crate::builtins::TypeRule::Fixed {
            for (index, &argument) in args.iter().enumerate() {
                self.check_registry_argument(descriptor, index, argument, name.name);
            }
        }
        if matches!(builtin, CommonBuiltin::Address(_)) {
            self.clang_frame_level(e, descriptor, args[0]);
        }
        match builtin {
            | CommonBuiltin::CpuInit | CommonBuiltin::CpuQuery(_) =>
                self.cpu_builtin(&mut info, builtin, args),
            // GCC types `__builtin_assoc_barrier` as its converted operand,
            // a scalar, a GNU vector or a structure or union. A constant one
            // folds, as in a static initializer, but is no integer constant
            // expression (§6.6p6): GCC 13 accepts it in a `case` label or
            // `_Static_assert` as a folded constant, and an array it bounds
            // is variably modified.
            | CommonBuiltin::AssocBarrier => {
                let operand = self.expression_info(args[0]);
                let ty = self.converted(operand);
                let record = matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum
                );
                if !self.types.unanalyzed(ty)
                    && !self.scalar_type(ty)
                    && !record
                    && !matches!(self.types.nodes[ty.index], TypeKind::Vector { .. })
                {
                    self.error(
                        SemanticErrorKind::InvalidArgumentType,
                        args[0].source_vectors,
                        None,
                        None,
                    );
                    return Some(Self::expression_result(e, self.types.unknown()));
                }
                let mut info = Self::expression_result(e, ty);
                if operand.constant == ConstantClass::Arithmetic {
                    info.integer = operand.integer;
                    info.ice = false;
                    info.assoc_barrier = true;
                    info.constant = ConstantClass::Arithmetic;
                    info.set_floating(operand.floating());
                    info.set_binary128(operand.binary128());
                }
                return Some(info);
            },
            | CommonBuiltin::Float(operation, scalar) => {
                return Some(self.floating_builtin(e, args, operation, scalar));
            },
            | CommonBuiltin::Complex => {
                // GCC reports the complex type it forms before C99 ("ISO C90
                // does not support complex types"); Clang does not.
                // C99: §6.2.5 paragraph 11, p. 34; PDF p. 46.
                if !matches!(
                    self.context.configuration.compiler_identity(),
                    crate::configuration::CompilerIdentity::Clang
                        | crate::configuration::CompilerIdentity::ClangCl
                ) {
                    self.report_extension(
                        crate::configuration::Feature::Complex,
                        descriptor.spelling,
                        name.source_vectors,
                    );
                }
                return Some(self.complex_builtin(e, args));
            },
            | CommonBuiltin::FloatConstant(ty, value) => {
                if value.nan() {
                    // A dynamic tag lowers as a library call. Retain its
                    // ordinary function decay on the original callee,
                    // including transparent selections and parentheses.
                    // C99: §6.3.2.1p4, p. 46; PDF p. 58.
                    _ = self.converted(self.expression_info(function));
                }
                return Some(self.floating_constant_builtin(e, args, ty, value));
            },
            | CommonBuiltin::Rotate(width, right) => {
                let value = self.expression_info(args[0]);
                let count = self.expression_info(args[1]);
                if value.ice
                    && count.ice
                    && let Some((value, count)) = value.integer.zip(count.integer)
                {
                    let value = value.cast(width, false).value.unsigned_abs();
                    let count = u32::try_from(count.cast(width, false).value % i128::from(width))
                        .expect("rotation count is reduced modulo a supported width");
                    let opposite = (width - count) % width;
                    let value = if right {
                        (value >> count) | (value << opposite)
                    } else {
                        (value << count) | (value >> opposite)
                    } & ((1_u128 << width) - 1);
                    info.integer = Some(
                        Integer::int(
                            i128::try_from(value).expect("rotation result has at most 64 bits"),
                        )
                        .cast(width, false),
                    );
                    info.ice = true;
                    info.constant = ConstantClass::Arithmetic;
                }
            },
            // GCC and Clang fold a constant operand, so the call may
            // initialize a static object.
            | CommonBuiltin::Bswap(bits) => {
                let value = self.expression_info(args[0]);
                // An arithmetic constant folds, as GCC folds
                // `__builtin_bswap32 ((unsigned) (1.0 + 1.0))`, a floating
                // one after its conversion to the parameter type (§6.3.1.4p1);
                // the call is an integer constant expression only if its
                // operand is.
                let ice = value.ice;
                let integer = value.integer.or_else(|| {
                    value.floating().and_then(|floating| {
                        super::super::emission::floating_integer(&self.wide, floating, bits, false)
                    })
                });
                if value.constant == ConstantClass::Arithmetic
                    && let Some(value) = integer
                {
                    #[expect(
                        clippy::cast_sign_loss,
                        clippy::cast_possible_wrap,
                        reason = "The operand's bits are reinterpreted, then swapped."
                    )]
                    let swapped = ((value.cast(bits, false).value as u128).swap_bytes()
                        >> (128 - bits)) as i128;
                    info.integer = Some(Integer::int(swapped).cast(bits, false));
                    info.ice = ice;
                    info.constant = ConstantClass::Arithmetic;
                }
            },
            | CommonBuiltin::Expect(_) => self.fold_expectation(&mut info, args),
            | CommonBuiltin::Constant => {
                info.integer = Some(self.constant_query_integer(args[0]));
                info.runtime_query = self.constant_query_differs_at_runtime(args[0]);
                info.late_query = self.constant_query_answered_late(args[0]);
                info.ice = true;
                info.constant = ConstantClass::Arithmetic;
            },
            | CommonBuiltin::ObjectSize(dynamic) => {
                let ConversionRule::Parameter(pattern) = descriptor.arguments[1].conversion else {
                    return None;
                };
                let int = self.signature_type(pattern);
                let mode = self
                    .common_integer_constant(args[1], int)
                    .and_then(Integer::to_u64)
                    .and_then(|mode| u8::try_from(mode).ok())
                    .unwrap_or(0);
                // GCC's rules find the closest subobject of modes 1 and 3 in
                // the middle end too (`object_sizes/subobjects.rs`).
                let gcc_subobject = mode & 1 != 0
                    && mode <= 3
                    && self.context.configuration.flexible_array_rules()
                        == crate::configuration::RuleSet::Gcc;
                let mode = if gcc_subobject {
                    mode
                } else {
                    self.effective_object_size_mode(args[0], mode)
                };
                let pure = self.effects_pure(args[0], super::super::EffectContext::Value);
                // Function code sizes a variable length array whose bounds
                // Clang's code has as constants; a constant context keeps
                // the unknown answer, as Clang's evaluator does.
                let code_size = (pure
                    && !dynamic
                    && !gcc_subobject
                    && mode <= 3
                    && self.functions.current.is_some())
                .then(|| self.code_object_size(args[0], mode))
                .flatten();
                if let Some(code_size) = code_size {
                    _ = self.function_extensions.object_sizes.insert(
                        std::ptr::from_ref(e).addr(),
                        super::super::ObjectSize::Constant(code_size),
                    );
                    return Some(info);
                }
                let size = if !pure {
                    super::super::ObjectSize::Unknown
                } else if gcc_subobject {
                    self.gcc_subobject_size(args[0], mode, dynamic)
                        .unwrap_or(super::super::ObjectSize::Unknown)
                } else {
                    self.infer_object_size(args[0], mode, dynamic)
                };
                // In a function the object may be known after inlining, as
                // for a wrapper's parameter: the query is then no constant
                // expression, as in Clang, and the middle end answers it. An
                // operand whose evaluation could do anything GCC's
                // unevaluated one does not (side effects, reads through a
                // pointer, atomic or volatile reads, calls) is not
                // evaluated, so its answer is the unknown one now (GCC
                // manual, "Object Size Checking").
                let size = match size {
                    | super::super::ObjectSize::Unknown
                        if pure
                            && self.functions.current.is_some()
                            && mode <= 3
                            && self.deferrable_operand(args[0]) =>
                    {
                        self.function_extensions.hints_subobjects |= gcc_subobject;
                        self.function_extensions.defers_object_sizes = true;
                        super::super::ObjectSize::Deferred {
                            mode,
                            dynamic,
                            through: self.pointer_parameter_base(args[0]),
                        }
                    },
                    | super::super::ObjectSize::Unknown if pure && gcc_subobject =>
                        self.gcc_subobject_bound(args[0], mode),
                    // Where C asks for a constant, or outside a function,
                    // Clang's evaluator sizes `&array[i]` whose index it
                    // folds from `const` objects (`*p` through a `const`
                    // pointer included).
                    | super::super::ObjectSize::Unknown
                        if pure
                            && mode <= 3
                            && self.context.configuration.compiler_identity().rules()
                                == crate::configuration::RuleSet::Clang
                            && !self.main_declarator
                            && self.sizes_element_addresses()
                            && let Some(size) = self
                                .element_address_size(args[0])
                                .and_then(|size| u64::try_from(size).ok()) =>
                        super::super::ObjectSize::Constant(size),
                    | super::super::ObjectSize::Unknown =>
                        super::super::ObjectSize::Constant(if mode >= 2 { 0 } else { u64::MAX }),
                    | size => size,
                };
                if let super::super::ObjectSize::Constant(size) = size {
                    let (bits, signed) = self.integer_type(result)?;
                    info.integer = Some(self.wide.convert(
                        Integer::int(i128::from(size)),
                        bits,
                        signed,
                    ));
                    info.ice = true;
                    info.constant = ConstantClass::Arithmetic;
                }
                _ = self
                    .function_extensions
                    .object_sizes
                    .insert(std::ptr::from_ref(e).addr(), size);
            },
            | CommonBuiltin::Overflow(operation, scalar, predicate) => {
                if let Some(arg) = self.wide_signed_product(operation, args) {
                    self.error(
                        SemanticErrorKind::OverflowBuiltinBitInt,
                        arg.source_vectors,
                        None,
                        None,
                    );
                    return Some(Self::expression_result(e, self.types.unknown()));
                }
                // The type-generic three word what they refuse as each
                // compiler does, and Clang holds `<stdckdint.h>`'s calls to
                // C23's types.
                let destination = if scalar.is_none() && !predicate {
                    self.overflow_arguments(name, callee, operation, args)
                } else {
                    for &arg in &args[..2] {
                        if let Some(scalar) = scalar {
                            let ty = self.types.scalar(scalar);
                            _ = self.common_argument(arg, ty);
                        } else {
                            let operand = self.expression_info(arg);
                            let ty = self.converted(operand);
                            if self.integer_type(ty).is_none() && !self.types.unanalyzed(ty) {
                                self.error(
                                    SemanticErrorKind::InvalidArgumentType,
                                    arg.source_vectors,
                                    None,
                                    None,
                                );
                            }
                        }
                    }
                    let operand = self.expression_info(args[2]);
                    let ty = self.converted(operand);
                    let destination = if predicate {
                        Some(ty)
                    } else {
                        match self.types.nodes[ty.index] {
                            | TypeKind::Pointer(target) => Some(target),
                            | _ => None,
                        }
                    };
                    // GCC and Clang accept a bit-precise destination too.
                    let valid = destination.is_some_and(|ty| {
                        matches!(
                            self.types.nodes[ty.index],
                            TypeKind::Scalar(s) if s.integer() && s != Scalar::Bool
                        ) || (matches!(self.types.nodes[ty.index], TypeKind::BitInt { .. })
                            && scalar.is_none())
                    }) && destination.is_some_and(|ty| {
                        (predicate || !ty.qualifiers.contains(TypeQualifiers::CONST))
                            && scalar
                                .is_none_or(|s| self.types.nodes[ty.index] == TypeKind::Scalar(s))
                    });
                    if !valid {
                        self.error(
                            SemanticErrorKind::InvalidArgumentType,
                            args[2].source_vectors,
                            None,
                            None,
                        );
                    }
                    destination.filter(|_| valid)
                };
                if let Some(destination) = destination {
                    info.operation_type = Some(destination);
                    if predicate {
                        let a = self.expression_info(args[0]);
                        let b = self.expression_info(args[1]);
                        if a.ice
                            && b.ice
                            && self.effects_pure(
                                args[2],
                                crate::translation_phases::semantic_analysis::EffectContext::Value,
                            )
                            && let Some((a, b)) = a.integer.zip(b.integer)
                            && let Some((bits, signed)) = self.integer_type(destination)
                        {
                            let bits = self.expression_info(args[2]).bit_field.unwrap_or(bits);
                            let overflows = if a.wide() || b.wide() || bits > 128 {
                                self.wide.overflows(
                                    match operation {
                                        | OverflowOperation::Add => BinaryOperator::Addition,
                                        | OverflowOperation::Sub => BinaryOperator::Subtraction,
                                        | OverflowOperation::Mul => BinaryOperator::Multiplication,
                                    },
                                    a,
                                    b,
                                    bits,
                                    signed,
                                )
                            } else {
                                constant_overflow(operation, a, b, bits, signed)
                            };
                            info.integer = Some(Integer::int(i128::from(overflows)));
                            info.ice = true;
                            info.constant = ConstantClass::Arithmetic;
                        }
                    }
                }
            },
            // Lowering substitutes the pack in a copy of this function per
            // call, so it must know which bodies evaluate it.
            | CommonBuiltin::ArgumentPack(_) => self.argument_pack_use(),
            // Lowering keeps the function's locals in memory under GCC's
            // identity, which a resumed `__builtin_setjmp` reads.
            | CommonBuiltin::Setjmp =>
                if let Some(function) = self.functions.current {
                    self.function_records[function.id].builtin_setjmp = true;
                },
            // GCC folds a part of a constant, as in a static initializer;
            // Clang does not.
            | CommonBuiltin::ComplexPart(part) => {
                let operand = self.expression_info(args[0]);
                if operand.constant == ConstantClass::Arithmetic
                    && self.context.configuration.compiler_identity().rules()
                        == crate::configuration::RuleSet::Gcc
                    && let ConversionRule::Parameter(pattern) = descriptor.arguments[0].conversion
                {
                    let complex = self.signature_type(pattern);
                    if let Some(value) = self.converted_floating(operand, complex) {
                        let value = match part {
                            | ComplexPart::Real => Floating::real(value.real),
                            | ComplexPart::Imaginary => Floating::real(value.imag),
                            | ComplexPart::Conjugate => Floating {
                                real: value.real,
                                imag: value.imag.negate(),
                            },
                        };
                        info.set_floating(Some(value));
                        info.constant = ConstantClass::Arithmetic;
                    }
                }
            },
            | CommonBuiltin::Atomic(_)
            | CommonBuiltin::ApplyArgs
            | CommonBuiltin::Apply
            | CommonBuiltin::ApplyReturn
            | CommonBuiltin::ClearPadding
            | CommonBuiltin::StaticChainCall
            | CommonBuiltin::Bit(..)
            | CommonBuiltin::GenericBit(_)
            | CommonBuiltin::Carry(..)
            | CommonBuiltin::Memory(_)
            | CommonBuiltin::AllocaAligned
            | CommonBuiltin::ClearCache
            | CommonBuiltin::Unpredictable
            | CommonBuiltin::Aligned
            | CommonBuiltin::Prefetch
            | CommonBuiltin::Alloca
            | CommonBuiltin::Address(_)
            | CommonBuiltin::ExtractReturnAddress
            | CommonBuiltin::Unreachable
            | CommonBuiltin::Trap
            | CommonBuiltin::Longjmp
            | CommonBuiltin::Varargs(_)
            | CommonBuiltin::Library
            | CommonBuiltin::Offsetof
            | CommonBuiltin::ReadTimestamp
            | CommonBuiltin::FltRounds
            | CommonBuiltin::DenormalsAreZero
            | CommonBuiltin::X86Instruction(_)
            | CommonBuiltin::DebugTrap
            | CommonBuiltin::Annotation
            | CommonBuiltin::Semantic(_)
            | CommonBuiltin::Family(_)
            | CommonBuiltin::Powi(_) => {},
            | CommonBuiltin::Assume => self.check_assumption(args[0]),
        }
        Some(info)
    }

    /// Folds `__builtin_expect` and `__builtin_expect_with_probability`
    /// whose value operand is a constant to the claimed compiler to that
    /// value converted to `long`, as GCC and Clang do: the call is then an
    /// integer constant expression, in an enumerator, an array bound, a
    /// `case` label, `_Static_assert` and a static initializer, whatever
    /// the expected value is (`__builtin_expect (3, g)` with a variable
    /// `g`). Both then drop the expected value, so code never evaluates its
    /// side effects (`__builtin_expect (8, f ())` calls nothing), nor does
    /// a constant query in it make the call one answered late. The
    /// probability is a constant the arguments' check requires. A decimal
    /// or binary128 value converts as the others do
    /// (`__builtin_expect (2.5df, 1)` is 2).
    ///
    /// GCC folds the call as it builds it (`fold_builtin_expect`), when the
    /// value is already a constant tree: a comma or a subscript, as in
    /// `(1, 8)` or `"ab"[0]`, is not one yet, so the call is no constant
    /// and the expected value is evaluated. Clang's evaluator folds those,
    /// and a `__builtin_constant_p` it leaves to the optimizer
    /// ([`Self::unanswered_query`]) only in a constant context: code then
    /// evaluates the call as written, as a query whose constant-context
    /// value differs from its run-time one.
    ///
    /// A value that is no constant leaves the call one; but GCC keeps an
    /// inner `__builtin_expect` alone, and its expected value, when the
    /// value is one ([`Self::inner_expectation`]): in
    /// `__builtin_expect (__builtin_expect (v, ++i), ++o)` it evaluates
    /// `++i` and drops `++o`. Clang evaluates both.
    /// GNU extension: GCC manual, "Other Builtins", `__builtin_expect`;
    /// GCC's `fold_builtin_expect`.
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55 (a floating value's
    /// conversion); §6.6 paragraph 6, p. 95; PDF p. 107. C23: §6.3.1.4
    /// paragraph 2, p. 47; PDF p. 60 (a decimal value's).
    fn fold_expectation(&mut self, info: &mut ExpressionInfo<'tu>, args: &[&'tu Expression<'tu>]) {
        let value = self.expression_info(args[0]);
        let Some((bits, signed)) = self.integer_type(info.ty) else {
            return;
        };
        let gcc = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Gcc;
        if value.constant != ConstantClass::Arithmetic {
            if gcc && self.inner_expectation(args[0]) {
                self.resolved.keep_inner_expectation(info.expression);
            }
            return;
        }
        let Some(unanswered) = self.constant_tree(args[0]) else {
            return;
        };
        let integer = value.integer.or_else(|| {
            value
                .floating()
                .and_then(|floating| {
                    super::super::emission::floating_integer(&self.wide, floating, bits, signed)
                })
                .or_else(|| {
                    let converted = if let Some(decimal) = value.decimal() {
                        decimal.to_integer(signed, bits)
                    } else {
                        value.binary128()?.real.to_integer(signed, bits)
                    }?;
                    Some(Integer::int(converted.cast_signed()))
                })
        });
        if let Some(integer) = integer {
            info.integer = Some(integer.cast(bits, signed));
            info.ice = true;
            info.constant = ConstantClass::Arithmetic;
            info.runtime_query |= unanswered;
            self.resolved.fold_expectation(info.expression);
        }
    }

    /// Whether the claimed compiler folds the arithmetic constant `value`
    /// where it folds a tree it builds (`__builtin_expect`'s value, a class
    /// code of `__builtin_fpclassify`), and if so whether only in a
    /// constant context: GCC not when a comma, subscript or indirection is
    /// evaluated in it, Clang only there when it holds a query its
    /// evaluator leaves unanswered outside one. An operand that a constant
    /// condition discards is not evaluated: GCC folds
    /// `1 ? 2 : (1, 3)` and `0 && (1, 2)`.
    /// C99: §6.5.13 paragraph 4, §6.5.14 paragraph 4 and §6.5.15
    /// paragraph 4, pp. 89-90; PDF pp. 101-102.
    pub(in crate::translation_phases::semantic_analysis) fn constant_tree(
        &mut self,
        value: &'tu Expression<'tu>,
    ) -> Option<bool> {
        let gcc = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Gcc;
        let mut unanswered = false;
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(value);
        while let Some(expression) = work.pop() {
            let truth = |this: &Self, operand: &'tu Expression<'tu>| {
                Self::constant_truth(this.expression_info(operand))
            };
            match expression.kind {
                // Not evaluated.
                | ExpressionType::SizeofExpr(_)
                | ExpressionType::SizeofType(_)
                | ExpressionType::AlignofExpr(_)
                | ExpressionType::AlignofType(_) => continue,
                | ExpressionType::Conditional(conditional)
                    if let Some(truth) = truth(self, conditional.condition_expression) =>
                {
                    work.push(conditional.condition_expression);
                    work.push(if truth {
                        conditional.then_expression
                    } else {
                        conditional.else_expression
                    });
                    continue;
                },
                | ExpressionType::Binary {
                    operator: operator @ (BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr),
                    left_expression,
                    right_expression,
                } => {
                    work.push(left_expression);
                    let decided =
                        truth(self, left_expression) == Some(operator == BinaryOperator::LogicalOr);
                    if !decided {
                        work.push(right_expression);
                    }
                    continue;
                },
                | ExpressionType::Binary {
                    operator: BinaryOperator::Comma | BinaryOperator::Subscript,
                    ..
                }
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    ..
                } if gcc => return None,
                | ExpressionType::Call { arguments, .. } if self.constant_query(expression) => {
                    unanswered |= !gcc && self.unanswered_query(arguments.as_slice()[0]);
                    continue;
                },
                | _ => {},
            }
            super::super::emission::expression_children(self.scratch, expression, |child| {
                work.push(child);
            });
        }
        Some(unanswered)
    }

    /// Whether `call` is `__builtin_constant_p`.
    fn constant_query(&self, call: &'tu Expression<'tu>) -> bool {
        self.common_builtin_of(call)
            .is_some_and(|operation| operation == CommonBuiltin::Constant)
    }

    /// The operation of the common builtin `call` calls, if it is a call of
    /// one.
    fn common_builtin_of(&self, call: &'tu Expression<'tu>) -> Option<CommonBuiltin> {
        let ExpressionType::Call {
            function_expression,
            ..
        } = call.kind
        else {
            return None;
        };
        self.expression_info(self.selected_designator(function_expression))
            .binding
            .and_then(|binding| self.bindings[binding].origin.descriptor())
            .map(|descriptor| descriptor.operation)
    }

    /// Whether `value`, the value operand of a `__builtin_expect`, is
    /// another `__builtin_expect` call (or `_with_probability`), seen as
    /// GCC sees it: through parentheses and conversions between integer
    /// types, and through a comparison of it with an integer constant,
    /// such as the `!= 0` a truth value adds (`fold_builtin_expect`).
    fn inner_expectation(&self, value: &'tu Expression<'tu>) -> bool {
        let strip = |mut expression: &'tu Expression<'tu>| {
            loop {
                expression = match expression.kind {
                    | ExpressionType::Parenthesized { expression } => expression,
                    | ExpressionType::Cast {
                        operand_expression, ..
                    } if self
                        .integer_type(self.expression_info(expression).ty)
                        .is_some()
                        && self
                            .integer_type(self.expression_info(operand_expression).ty)
                            .is_some() =>
                        operand_expression,
                    | _ => return expression,
                };
            }
        };
        let mut inner = strip(value);
        if let ExpressionType::Binary {
            operator:
                BinaryOperator::Equal
                | BinaryOperator::NotEqual
                | BinaryOperator::LessThan
                | BinaryOperator::GreaterThan
                | BinaryOperator::LessThanOrEqual
                | BinaryOperator::GreaterThanOrEqual,
            left_expression,
            right_expression,
        } = inner.kind
            && let right = self.expression_info(right_expression)
            && right.ice
            && right.integer.is_some()
        {
            inner = strip(left_expression);
        }
        matches!(
            self.common_builtin_of(inner),
            Some(CommonBuiltin::Expect(_))
        )
    }

    /// Whether Clang's evaluator leaves `__builtin_constant_p (operand)`
    /// to the optimizer outside a constant context: an operand that is no
    /// constant and has no side effects (`ExprConstant.cpp`,
    /// `BI__builtin_constant_p`).
    fn unanswered_query(&mut self, operand: &'tu Expression<'tu>) -> bool {
        self.expression_info(operand).constant != ConstantClass::Arithmetic
            && !self.query_has_side_effects(operand)
    }

    /// Folds a call of `__builtin_abs`, `__builtin_labs`, `__builtin_llabs`
    /// or `__builtin_imaxabs` whose operand is an arithmetic constant, as
    /// GCC and Clang do, so that the call may initialize a static object
    /// and is an integer constant expression where its operand is one. A
    /// floating operand converts to the parameter type first (§6.3.1.4p1).
    /// The most negative value overflows: GCC folds it to itself
    /// ("overflow in constant expression") and no longer takes the call
    /// for an integer constant expression; Clang does not fold it.
    /// `__builtin_fabs`, `__builtin_fabsf` and `__builtin_fabsl` fold the
    /// same way ([`Self::fold_floating_absolute_value`]). The ordinary
    /// names stay calls of the library function: Clang never folds them,
    /// and GCC folds them only with a `-Wpedantic` warning.
    /// C99: §7.20.6.1, p. 319; PDF p. 331; §7.8.2.1, p. 199; PDF p. 211.
    pub(in crate::translation_phases::semantic_analysis) fn fold_absolute_value(
        &mut self,
        info: &mut ExpressionInfo<'tu>,
        callee: &'tu Expression<'tu>,
        arguments: &[&'tu Expression<'tu>],
    ) {
        use crate::builtins::BuiltinId;
        let Some(binding) = self.expression_info(callee).binding else {
            return;
        };
        let data = self.bindings[binding];
        let super::super::BindingOrigin::Intrinsic(id) = data.origin else {
            return;
        };
        if self.context.string_cache.at(data.name.name) != id.descriptor().spelling {
            return;
        }
        if matches!(
            id,
            BuiltinId::LibraryFabs | BuiltinId::LibraryFabsf | BuiltinId::LibraryFabsl
        ) {
            self.fold_floating_absolute_value(info, arguments);
            return;
        }
        if !matches!(
            id,
            BuiltinId::LibraryAbs
                | BuiltinId::LibraryLabs
                | BuiltinId::LibraryLlabs
                | BuiltinId::LibraryImaxabs
        ) {
            self.fold_math_library(info, id, callee, arguments);
            return;
        }
        let ([argument], Some((bits, true))) = (arguments, self.integer_type(info.ty)) else {
            return;
        };
        let operand = self.expression_info(argument);
        if operand.constant != ConstantClass::Arithmetic {
            return;
        }
        let converted = operand
            .integer
            .map(|integer| self.wide.convert(integer, bits, true))
            .or_else(|| {
                operand.floating().and_then(|floating| {
                    super::super::emission::floating_integer(&self.wide, floating, bits, true)
                })
            });
        let Some(value) = converted.map(|integer| integer.value) else {
            return;
        };
        let overflow = value == -(1_i128 << (bits - 1));
        if overflow && !self.gcc_identity() {
            return;
        }
        info.integer = Some(Integer::int(value.wrapping_abs()).cast(bits, true));
        info.ice = operand.ice && !overflow;
        info.constant = ConstantClass::Arithmetic;
    }

    /// Folds `__builtin_fabs`, `__builtin_fabsf` or `__builtin_fabsl` of an
    /// arithmetic constant, as GCC and Clang do in a static initializer:
    /// the operand converted to the parameter type as a cast converts it
    /// (`fold_conversion`: narrowed from a wider format, a complex operand's
    /// real part, a decimal one by libgcc's rules), then its sign cleared,
    /// which is exact in every rounding mode. As for the binary128 forms in
    /// `floating_builtin`, the call is no integer constant expression.
    /// C99: §7.12.7.2, p. 228; PDF p. 240; §6.5.2.2 paragraph 7, p. 72;
    /// PDF p. 84 (the argument converted as if by assignment).
    fn fold_floating_absolute_value(
        &mut self,
        info: &mut ExpressionInfo<'tu>,
        arguments: &[&'tu Expression<'tu>],
    ) {
        let [argument] = arguments else {
            return;
        };
        let operand = self.expression_info(argument);
        if operand.constant != ConstantClass::Arithmetic {
            return;
        }
        let mut converted = Self::expression_result(argument, info.ty);
        self.fold_conversion(&mut converted, info.ty, operand);
        if converted.constant != ConstantClass::Arithmetic || converted.unfolded_binary128 {
            return;
        }
        if let Some(value) = converted.binary128() {
            info.set_binary128(Some(Binary128Value::real(value.real.with_sign(false))));
        } else if let Some(value) = converted.floating() {
            info.set_floating(Some(Floating::real(value.real.with_sign(false))));
        } else {
            return;
        }
        info.ice = false;
        info.constant = ConstantClass::Arithmetic;
    }

    /// Clang's `-Wassume`: `__assume` or `__builtin_assume` of an operand
    /// with side effects, which neither Clang nor `cl` evaluates, so the
    /// promise is ignored (`warn_assume_side_effects`, which
    /// `Sema::CheckBuiltinFunctionCall` reports when `Expr::HasSideEffects`
    /// holds, [`Self::clang_has_side_effects`]). `cl` says nothing. Clang
    /// converts the operand to `bool` first, which draws its
    /// `-Wpointer-bool-conversion` for an address (`BuiltinAssume`).
    /// MSVC extension: Microsoft Learn, "__assume".
    fn check_assumption(&mut self, operand: &'tu Expression<'tu>) {
        use crate::configuration::{
            CompilerIdentity,
            DiagnosticGroup as G,
            RuleSet,
        };
        let identity = self.context.configuration.compiler_identity();
        if identity.rules() == RuleSet::Clang {
            self.bool_conversion_nonnull(operand, operand.source_vectors);
        }
        if identity == CompilerIdentity::Msvc || !self.clang_has_side_effects(operand, false) {
            return;
        }
        let text = self
            .context
            .string_cache
            .intern("assumption is ignored because it contains (potential) side-effects");
        self.group_diagnostic(
            G::Assume,
            SemanticErrorKind::ValueWarning(G::Assume),
            operand.source_vectors,
            Some(text),
            None,
        );
    }

    /// Whether the operand of `__assume` or `__builtin_assume` goes
    /// unevaluated, its promise ignored: under `cl` when it has any side
    /// effect ([`Self::has_side_effects`]); elsewhere when Clang finds one
    /// ([`Self::clang_has_side_effects`]), Clang evaluating the others for
    /// `llvm.assume`, or when evaluating it would run an `asm` statement or
    /// a variable length array's size, which Clang does.
    /// MSVC extension: Microsoft Learn, "__assume".
    pub(in crate::translation_phases::semantic_analysis) fn assumption_ignored(
        &self,
        operand: &'tu Expression<'tu>,
    ) -> bool {
        if self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Msvc
        {
            self.has_side_effects(operand)
        } else {
            self.clang_has_side_effects(operand, true)
        }
    }

    /// Checks a runtime processor query. Its text must be a string literal
    /// naming what the claimed compiler knows. An unknown name is an error in
    /// each compiler but for a feature in Clang, which warns and answers 0, as
    /// it does in lowering. WebAssembly has no such processor: Clang refuses
    /// them there, and GCC has no such target.
    /// GCC manual, "x86 Built-in Functions"; Clang's `checkBuiltinCpu`.
    fn cpu_builtin(
        &mut self,
        info: &mut ExpressionInfo<'tu>,
        builtin: CommonBuiltin,
        args: &[&'tu Expression<'tu>],
    ) {
        let clang = self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang;
        if self.context.configuration.target().is_wasm() {
            self.error(
                SemanticErrorKind::CpuBuiltinTarget,
                info.expression.source_vectors,
                None,
                None,
            );
            return;
        }
        let CommonBuiltin::CpuQuery(processor) = builtin else {
            // GCC's returns the constructor's `int`, Clang's nothing.
            if clang {
                info.ty = self.types.scalar(Scalar::Void);
            }
            return;
        };
        let Some(&argument) = args.first() else {
            return;
        };
        let mut literal = argument;
        while let ExpressionType::Parenthesized { expression } = literal.kind {
            literal = expression;
        }
        let ExpressionType::StringLiteral(kind) = literal.kind else {
            self.error(
                SemanticErrorKind::CpuBuiltinNotLiteral,
                info.expression.source_vectors,
                None,
                None,
            );
            return;
        };
        let Some(text) = kind.narrow() else {
            self.error(
                SemanticErrorKind::CpuBuiltinNotLiteral,
                info.expression.source_vectors,
                None,
                None,
            );
            return;
        };
        let (name, _) = self.context.literal_text_lossy_in(self.scratch, text);
        let name = crate::target::cpu_query_name(name, clang);
        let known = if processor {
            crate::target::cpu_processor(name, clang).is_some()
        } else {
            crate::target::cpu_feature_bit(name, clang).is_some()
        };
        if !known {
            let kind = match (clang, processor) {
                | (true, true) => SemanticErrorKind::CpuNameUnknown,
                | (true, false) => SemanticErrorKind::CpuFeatureUnknown,
                | (false, _) => SemanticErrorKind::CpuBuiltinParameter,
            };
            let name = self.context.string_cache.intern(name);
            self.error(kind, info.expression.source_vectors, Some(name), None);
        }
    }

    /// Under the Clang identity, the first operand or result of a
    /// `__builtin_mul_overflow` that is a signed `_BitInt` of more than 128
    /// bits, which Clang refuses (its runtime multiplies at most 128 bits);
    /// an unsigned one is accepted, and GCC accepts both.
    /// Clang extension: the error "`__builtin_mul_overflow` does not support
    /// 'signed `_BitInt`' operands of more than 128 bits".
    fn wide_signed_product(
        &mut self,
        operation: OverflowOperation,
        args: &[&'tu Expression<'tu>],
    ) -> Option<&'tu Expression<'tu>> {
        if operation != OverflowOperation::Mul
            || self.context.configuration.bit_int_rules() != crate::configuration::RuleSet::Clang
        {
            return None;
        }
        args.iter().take(3).enumerate().find_map(|(index, &arg)| {
            let ty = self.converted(self.expression_info(arg));
            let ty = if index == 2 {
                match self.types.nodes[ty.index] {
                    | TypeKind::Pointer(target) => target,
                    | _ => return None,
                }
            } else {
                ty
            };
            matches!(
                self.types.nodes[ty.index],
                TypeKind::BitInt { width, signed: true } if width > 128
            )
            .then_some(arg)
        })
    }

    /// Clang takes a level of `__builtin_frame_address` and
    /// `__builtin_return_address` from 0 to 65535 after its conversion to
    /// `unsigned int` (`Sema::BuiltinConstantArgRange`), which GCC does not
    /// bound; the level must be a constant either way, which the
    /// descriptor's constraint checks.
    /// Clang extension: the error "argument value 4294967295 is outside the
    /// valid range [0, 65535]".
    fn clang_frame_level(
        &mut self,
        call: &'tu Expression<'tu>,
        descriptor: &BuiltinDescriptor,
        level: &'tu Expression<'tu>,
    ) {
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Clang
        {
            return;
        }
        let ConversionRule::Parameter(pattern) = descriptor.arguments[0].conversion else {
            return;
        };
        let ty = self.signature_type(pattern);
        if let Some(value) = self
            .common_integer_constant(level, ty)
            .and_then(Integer::to_u64)
            .filter(|&value| value > 65535)
        {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "argument value {value} is outside the valid range [0, 65535]"
            );
            self.compiler_refusal(text, call.source_vectors);
        }
    }

    /// Apply compatibility before the descriptor's converted/original constant
    /// constraint, retaining the existing diagnostic catalog and operand
    /// source. C99: §6.5.2.2p7, p. 72; PDF p. 84; §6.3.1.3p1-3, p. 43;
    /// PDF p. 55; §6.3.1.5p2, p. 44; PDF p. 56.
    fn check_registry_argument(
        &mut self,
        descriptor: &BuiltinDescriptor,
        index: usize,
        argument: &'tu Expression<'tu>,
        name: crate::util::string_cache::StringCacheId,
    ) {
        // An argument after a variadic builtin's parameters has no rule.
        let Some(&rule) = descriptor.arguments.get(index) else {
            return;
        };
        let ConversionRule::Parameter(pattern) = rule.conversion else {
            return;
        };
        let ty = self.signature_type(pattern);
        // The carry of `__builtin_addc` and `__builtin_subc` converts as a
        // prototyped argument does: GCC 14 and Clang 23 warn for a pointer
        // to the signed type or to a `const` one (`-Wpointer-sign`,
        // discarded qualifiers) and refuse one to another width. So does
        // any other pointer parameter (C99 §6.5.2.2p7): both warn when the
        // argument points to a `volatile` or `const` object that the
        // parameter's type does not qualify (`__builtin_prefetch` of a
        // `volatile` array, gcc.c-torture/execute/builtin-prefetch-3.c).
        // So does the byte count of `__builtin_apply`, which GCC takes from
        // a pointer under `-Wint-conversion` as any `size_t` parameter.
        let compatible = if matches!(
            descriptor.operation,
            CommonBuiltin::Carry(..) | CommonBuiltin::Apply
        ) || self.pointer_target(ty).is_some()
        {
            self.prototype_argument(argument, ty, index, name)
        } else {
            self.common_argument(argument, ty)
        };
        if !compatible {
            return;
        }
        let info = self.expression_info(argument);
        let valid = match rule.constraint {
            // Immediates belong to x86 prototypes, checked by `x86_immediates`.
            | ConstantConstraint::None | ConstantConstraint::Immediate(..) => true,
            | ConstantConstraint::ConvertedIntegerRange(max) => self
                .common_integer_constant(argument, ty)
                .and_then(Integer::to_u64)
                .is_some_and(|v| v <= max),
            | ConstantConstraint::OriginalIntegerRange(max) => info
                .integer
                .filter(|_| info.ice)
                .and_then(Integer::to_u64)
                .is_some_and(|v| v <= max),
            | ConstantConstraint::ConvertedIntegerValue(value) => {
                let converted = self.common_integer_constant(argument, ty);
                if let Some((original, converted)) =
                    info.integer.filter(|_| info.ice).zip(converted)
                    && original.value != converted.value
                {
                    self.constant_conversion_warning(argument, info.ty, ty, original, converted);
                }
                converted
                    .and_then(Integer::to_u64)
                    .is_some_and(|v| v == value)
            },
            | ConstantConstraint::AllocaAlignment => {
                let largest = if self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Gcc
                {
                    1 << 31
                } else {
                    1 << 30
                };
                self.common_integer_constant(argument, ty)
                    .and_then(Integer::to_u64)
                    .is_some_and(|bits| bits.is_power_of_two() && (8..=largest).contains(&bits))
            },
            | ConstantConstraint::ArithmeticConstant =>
                info.constant == ConstantClass::Arithmetic
                    && (info.integer.is_some() || info.floating().is_some()),
            | ConstantConstraint::ConvertedPowerOfTwo => self
                .common_integer_constant(argument, ty)
                .and_then(Integer::to_u64)
                .is_some_and(u64::is_power_of_two),
            | ConstantConstraint::ConvertedProbability =>
                info.constant == ConstantClass::Arithmetic
                    && self.converted_floating(info, ty).is_some_and(|v| {
                        matches!(
                            v.real.compare(crate::float_parsing::LongDouble::ZERO),
                            0 | 1
                        ) && matches!(
                            v.real
                                .compare(crate::float_parsing::LongDouble::from_double(1.0)),
                            -1 | 0
                        )
                    }),
        };
        // GCC warns of a constant read/write or locality argument out of
        // range and prefetches with zero; Clang refuses it.
        // GNU extension: GCC manual, "Other Builtins".
        if !valid
            && let Some(position) = match rule.diagnostic {
                | crate::builtins::ConstraintDiagnostic::PrefetchReadWrite => Some("second"),
                | crate::builtins::ConstraintDiagnostic::PrefetchLocality => Some("third"),
                | _ => None,
            }
            && info.ice
            && info.integer.is_some()
            && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc
        {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "invalid {position} argument to '__builtin_prefetch'; using zero"
            );
            let text = self.context.string_cache.intern(text);
            self.error(
                SemanticErrorKind::CompilerWarning(text),
                argument.source_vectors,
                None,
                None,
            );
            return;
        }
        if !valid {
            self.error(
                super::registry::diagnostic(rule.diagnostic),
                argument.source_vectors,
                Some(name),
                None,
            );
        }
    }

    /// Clang's `-Wconstant-conversion`: an integer constant argument whose
    /// conversion to the parameter type `to` changes its value, which wraps
    /// modulo 2^N on every target, an implementation-defined choice.
    /// C99: §6.3.1.3p3, p. 43; PDF p. 55.
    fn constant_conversion_warning(
        &mut self,
        argument: &'tu Expression<'tu>,
        from: TypeId,
        to: TypeId,
        original: Integer,
        converted: Integer,
    ) {
        let (TypeKind::Scalar(from), TypeKind::Scalar(to)) =
            (self.types.nodes[from.index], self.types.nodes[to.index])
        else {
            return;
        };
        let text = crate::diagnostics::format_in!(
            self.scratch,
            "implicit conversion from `{}` to `{}` changes value from {} to {}",
            from.spelling(),
            to.spelling(),
            original.value,
            converted.value
        );
        let text = self.context.string_cache.intern(text);
        self.group_diagnostic(
            crate::configuration::DiagnosticGroup::ConstantConversion,
            SemanticErrorKind::ConstantConversion(text),
            argument.source_vectors,
            None,
            None,
        );
    }

    /// Reports incompatible types before checking dependent value constraints.
    /// C99: §6.5.2.2p2,p7, pp. 71-72; PDF pp. 83-84.
    pub(super) fn common_argument(&mut self, e: &'tu Expression<'tu>, ty: TypeId) -> bool {
        let info = self.expression_info(e);
        let compatible = !self.types.unanalyzed(info.ty) && self.assignment_compatible(ty, info);
        if !self.types.unanalyzed(info.ty) && !compatible {
            self.error(
                SemanticErrorKind::InvalidArgumentType,
                e.source_vectors,
                None,
                None,
            );
        }
        _ = self.converted(info);
        self.convert(e, ty, ConversionKind::Assignment);
        compatible
    }

    /// `e`, the builtin `name`'s argument at 0-based `index`, converted to
    /// the parameter type `ty` as a prototyped call's argument, with that
    /// conversion's warnings and errors in a call's words.
    /// C99: §6.5.2.2 paragraph 7, p. 72; PDF p. 84.
    fn prototype_argument(
        &mut self,
        e: &'tu Expression<'tu>,
        ty: TypeId,
        index: usize,
        name: crate::util::string_cache::StringCacheId,
    ) -> bool {
        let info = self.expression_info(e);
        let site = super::super::compiler_wording::ConversionSite::Argument {
            position: index + 1,
            callee:   Some(name),
        };
        let compatible =
            self.types.unanalyzed(info.ty) || self.assignment_conversion_for(ty, info, site);
        if !compatible {
            self.error(
                SemanticErrorKind::InvalidArgumentType,
                e.source_vectors,
                None,
                None,
            );
        }
        _ = self.converted(info);
        self.convert(e, ty, ConversionKind::Assignment);
        compatible
    }

    /// Checks fixed-parameter immediates after the target's integer conversion.
    /// Signed narrowing uses the implementation's truncation/sign extension.
    /// C99: §6.5.2.2p7, p. 72; PDF p. 84; §6.3.1.3p1-3, p. 43;
    /// PDF p. 55. GNU extension: GCC manuals linked above.
    fn common_integer_constant(&self, e: &'tu Expression<'tu>, ty: TypeId) -> Option<Integer> {
        let info = self.expression_info(e);
        let value = info.integer.filter(|_| info.ice)?;
        let (bits, signed) = self.integer_type(ty)?;
        Some(self.wide.convert(value, bits, signed))
    }
}

/// Infinite precision checking needs only a magnitude and a carry: a result
/// beyond 128 magnitude bits cannot fit any supported C integer destination.
/// GNU extension: GCC "Integer Overflow Builtins".
fn constant_overflow(
    op: OverflowOperation,
    a: Integer,
    b: Integer,
    bits: u32,
    signed: bool,
) -> bool {
    let magnitude = |v: Integer| {
        let negative = v.signed && v.to_i128().is_some_and(|v| v < 0);
        let value = if negative {
            v.to_i128().unwrap().unsigned_abs()
        } else {
            u128::from_le_bytes(
                (v.order_key() ^ if v.signed { 0 } else { i128::MIN }).to_le_bytes(),
            ) & if v.bits == 128 {
                u128::MAX
            } else {
                (1_u128 << v.bits) - 1
            }
        };
        (negative, value)
    };
    let (an, av) = magnitude(a);
    let (mut bn, bv) = magnitude(b);
    if op == OverflowOperation::Sub {
        bn = !bn;
    }
    let (negative, value, carry) = if op == OverflowOperation::Mul {
        let (v, c) = av.overflowing_mul(bv);
        (an ^ bn, v, c)
    } else if an == bn {
        let (v, c) = av.overflowing_add(bv);
        (an, v, c)
    } else if av >= bv {
        (an, av - bv, false)
    } else {
        (bn, bv - av, false)
    };
    let limit = if signed {
        (1_u128 << (bits - 1)) - u128::from(!negative)
    } else if bits == 128 {
        u128::MAX
    } else {
        (1_u128 << bits) - 1
    };
    carry || value > limit || (!signed && negative && value != 0)
}
