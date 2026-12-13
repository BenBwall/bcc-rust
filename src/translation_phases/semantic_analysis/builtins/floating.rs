//! Scalar floating GCC calls, preserving signed zero and NaN signs.
//! C99: §7.12.3, pp. 216-218; PDF pp. 228-230; §7.12.11.1, p. 236;
//! PDF p. 248. GNU extension and constant folding: GCC Other Builtins,
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>;
//! C99 §6.6p10, p. 96; PDF p. 108 (additional constant expressions).

use crate::{
    binary128::Binary128,
    builtins::{
        FloatCompare,
        FloatOperation,
        SignatureType,
        SpecialValue,
    },
    configuration::CompilerIdentity,
    decimal_float::{
        Class as DecimalClass,
        Decimal,
        DecimalFormat,
    },
    float_parsing::LongDouble,
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
        },
        preprocessing::StringTokenType,
        semantic_analysis::{
            Analyzer,
            ConstantClass,
            ConversionKind,
            ExpressionInfo,
            Integer,
            Scalar,
            SemanticErrorKind,
            TypeId,
            TypeKind,
            constants::{
                Binary128Value,
                Floating,
            },
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// GCC constructors implement the math-header constants as arithmetic
    /// constant expressions. A dynamic NaN tag remains an ordinary libm call;
    /// only a string literal may initialize a static object.
    /// C99: §7.12p3-5, pp. 212-213; PDF pp. 224-225; §7.12.11.2p2,
    /// p. 237; PDF p. 249; §6.6p10, p. 96; PDF p. 108 (GNU extension).
    pub(in crate::translation_phases::semantic_analysis) fn floating_constant_builtin(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
        ty: SignatureType,
        special: SpecialValue,
    ) -> ExpressionInfo<'tu> {
        let ty = self.signature_type(ty);
        let mut result = Self::expression_result(expression, ty);
        let tag = if special.nan() {
            let mut literal = args[0];
            while let ExpressionType::Parenthesized { expression } = literal.kind {
                literal = expression;
            }
            let ExpressionType::StringLiteral(StringTokenType::String(tag)) = literal.kind else {
                return result;
            };
            Some(
                self.context
                    .literal_text_in(self.scratch, tag, false)
                    .unwrap_or(""),
            )
        } else {
            None
        };
        // GCC 14 encodes a decimal NaN without the tag's payload, whatever
        // the tag (`real.cc`, `encode_decimal32` and its kin), and signals
        // only through the signaling bit.
        // C23: §5.2.5.3.4 paragraph 7, p. 32; PDF p. 45 (`DEC_NAN`).
        if let Some(format) = self.decimal_format(ty) {
            result.set_decimal(Some(match special {
                | SpecialValue::Infinity => Decimal::infinity(format, false),
                | SpecialValue::QuietNan => Decimal::nan(format, false, false, 0),
                | SpecialValue::SignalingNan => Decimal::nan(format, false, true, 0),
            }));
            result.constant = ConstantClass::Arithmetic;
            return result;
        }
        // The binary signaling NaNs are binary128 primitives (`Math128`).
        let TypeKind::Scalar(scalar) = self.types.nodes[ty.index] else {
            return result;
        };
        if special == SpecialValue::SignalingNan {
            return result;
        }
        result.constant = ConstantClass::Arithmetic;
        // `long double` is binary128 on WebAssembly, so its constants are
        // binary128 values there, as Clang folds them.
        if self.binary128_type(ty) {
            let value = match tag {
                | Some(tag) => Binary128::nan(true, nan_payload_wide(tag.as_bytes())),
                | None => Binary128::infinity(false),
            };
            result.set_binary128(Some(Binary128Value::real(value)));
            self.mark_unfolded_binary128(&mut result);
            return result;
        }
        let value = match tag {
            | Some(tag) => LongDouble::quiet_nan(
                half_payload(scalar, nan_payload(tag.as_bytes())),
                self.floating_precision(scalar).unwrap_or(3),
            ),
            | None => LongDouble::from_double(f64::INFINITY),
        };
        result.set_floating(Some(Floating::real(value)));
        result
    }

    pub(in crate::translation_phases::semantic_analysis) fn floating_builtin(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
        operation: FloatOperation,
        fixed: Option<SignatureType>,
    ) -> ExpressionInfo<'tu> {
        if let FloatOperation::Compare(compare) = operation {
            return self.floating_compare_builtin(expression, args, compare);
        }
        let (classes, args) = args.split_at(operation.operand_index());
        let int = self.types.scalar(Scalar::Int);
        for &class in classes {
            _ = self.common_argument(class, int);
        }
        // GCC requires class codes that fold to integer constants as it
        // builds them (`check_builtin_function_arguments`): a converted
        // floating or decimal constant is one, a comma, a subscript or an
        // indirection is not ([`Self::constant_tree`]). Clang evaluates them.
        let mut refused = None;
        if self.gcc_identity() {
            for (index, &class) in classes.iter().enumerate() {
                if !self.types.unanalyzed(self.expression_info(class).ty)
                    && (self.class_code(class).is_none() || self.constant_tree(class).is_none())
                {
                    refused = Some(index);
                    break;
                }
            }
        }
        if let Some(index) = refused {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "non-const integer argument {} in call to function '__builtin_fpclassify'",
                index + 1
            );
            self.compiler_refusal(text, expression.source_vectors);
            return Self::expression_result(expression, int);
        }
        let first = self.expression_info(args[0]);
        let operand = if let Some(fixed) = fixed {
            let ty = self.signature_type(fixed);
            for &argument in args {
                let info = self.expression_info(argument);
                if !self.types.unanalyzed(info.ty) && !self.assignment_compatible(ty, info) {
                    self.error(
                        SemanticErrorKind::InvalidArgumentType,
                        argument.source_vectors,
                        None,
                        None,
                    );
                }
                self.convert(argument, ty, ConversionKind::Assignment);
            }
            ty
        } else {
            let ty = self.converted(first);
            // GCC classifies a decimal operand too.
            if !self.types.unanalyzed(ty)
                && !matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Scalar(s) if s.floating() && !s.complex()
                )
                && self.decimal_format(ty).is_none()
            {
                return self.invalid_expression(expression, SemanticErrorKind::InvalidArgumentType);
            }
            ty
        };
        let result_type = if matches!(operation, FloatOperation::Copysign | FloatOperation::Fabs) {
            operand
        } else {
            self.types.scalar(Scalar::Int)
        };
        let mut result = Self::expression_result(expression, result_type);
        result.operation_type = Some(operand);
        if let Some(format) = self.decimal_format(operand) {
            self.fold_decimal_classification(&mut result, operation, (classes, args), format);
            return result;
        }
        if matches!(
            operation,
            FloatOperation::Isfpclass | FloatOperation::Issubnormal | FloatOperation::Iszero
        ) {
            let mask = match operation.fixed_fpclass() {
                | Some(mask) => Some(mask),
                | None => self.fpclass_mask(expression, args[1]),
            };
            let Some(mask) = mask else {
                return result;
            };
            if first.constant == ConstantClass::Arithmetic
                && let Some(class) = self.fpclass_constant(first, operand)
            {
                result.integer = Some(Integer::int(i128::from(mask & class != 0)));
                result.ice = true;
                result.constant = ConstantClass::Arithmetic;
            }
            return result;
        }
        if operation == FloatOperation::Issignaling && first.constant == ConstantClass::Arithmetic {
            if let Some(signaling) = self.signaling_constant(first, operand) {
                result.integer = Some(Integer::int(i128::from(signaling)));
                result.ice = true;
                result.constant = ConstantClass::Arithmetic;
            }
            return result;
        }
        let constant = classes
            .iter()
            .chain(args)
            .all(|arg| self.expression_info(arg).constant == ConstantClass::Arithmetic);
        if constant
            && self.binary128_type(operand)
            && matches!(operation, FloatOperation::Copysign | FloatOperation::Fabs)
        {
            // GCC folds the binary128 sign operations too, as for
            // `__builtin_fabsf128` in a static initializer.
            let real = |index: usize| {
                args.get(index)
                    .and_then(|&argument| self.binary128_value(self.expression_info(argument)))
                    .map(|value| value.real)
            };
            let folded = if operation == FloatOperation::Fabs {
                real(0).map(|value| value.with_sign(false))
            } else {
                real(0)
                    .zip(real(1))
                    .map(|(value, sign)| value.with_sign(sign.is_negative()))
            };
            if folded.is_some() {
                result.constant = ConstantClass::Arithmetic;
                result.set_binary128(folded.map(Binary128Value::real));
                self.mark_unfolded_binary128(&mut result);
            }
        } else if constant
            && self.binary128_type(operand)
            && let Some(value) = self.binary128_value(first)
            && let Some(value) =
                self.classification(operation, classes, binary128_parts(value.real.to_bits()))
        {
            // GCC and Clang fold a binary128 classification as any other.
            result.integer = Some(Integer::int(value));
            result.ice = true;
            result.constant = ConstantClass::Arithmetic;
        } else if constant
            && !self.binary128_type(operand)
            && let Some(value) = self.converted_floating(first, operand)
            && let Some((sign, exponent, significand)) = value.real.x87_parts()
        {
            if operation == FloatOperation::Fabs {
                result.set_floating(Some(Floating::real(value.real.with_sign(false))));
                result.constant = ConstantClass::Arithmetic;
            } else if operation == FloatOperation::Copysign {
                let second = self.expression_info(args[1]);
                if let Some(sign) = self
                    .converted_floating(second, operand)
                    .and_then(|value| value.real.x87_parts())
                    .map(|parts| parts.0)
                {
                    result.set_floating(Some(Floating::real(value.real.with_sign(sign))));
                    result.constant = ConstantClass::Arithmetic;
                }
            } else if let Some(value) =
                self.classify_constant(operation, classes, operand, (sign, exponent, significand))
            {
                result.integer = Some(Integer::int(value));
                result.ice = true;
                result.constant = ConstantClass::Arithmetic;
            }
        }
        result
    }

    /// Whether the constant `info` of the real floating type `operand` is a
    /// signaling NaN. The value is read as it stands, not rounded to
    /// `operand` again, which would quiet it: `__builtin_nans` and its
    /// negation stay signaling. An x87 `long double` follows the claimed
    /// compiler for the encodings the format leaves unsupported (a pseudo-NaN
    /// or pseudo-infinity, with the explicit integer bit clear, and an
    /// unnormal): GCC calls them signaling, as glibc's `issignaling` does,
    /// and Clang does not.
    /// C23: §7.12.3.8, pp. 240-241; PDF pp. 253-254 (N3220).
    fn signaling_constant(&self, info: ExpressionInfo<'tu>, operand: TypeId) -> Option<bool> {
        if self.binary128_type(operand) {
            let value = self.binary128_value(info)?.real;
            return Some(value.is_nan() && value.to_bits() & 1 << 111 == 0);
        }
        let TypeKind::Scalar(scalar) = self.types.nodes[self.types.non_atomic(operand).index]
        else {
            return None;
        };
        let (_, exponent, significand) = self.floating_value(info)?.real.x87_parts()?;
        let quiet_nan_bits = significand >> 62;
        let nan_fraction = significand & ((1 << 62) - 1) != 0;
        let signaling = exponent == 0x7FFF && quiet_nan_bits == 0b10 && nan_fraction;
        let unsupported = self.floating_precision(scalar) == Some(3)
            && exponent != 0
            && significand >> 63 == 0
            && !matches!(
                self.context.configuration.compiler_identity(),
                CompilerIdentity::Clang | CompilerIdentity::ClangCl
            );
        Some(signaling || unsupported)
    }

    /// The class mask of `__builtin_isfpclass`, which must be an integer
    /// constant expression from 0 to 1023, as Clang checks it
    /// (`Sema::BuiltinConstantArgRange`); `None` once its error is reported.
    /// C99: §6.6 paragraph 6, p. 95; PDF p. 107 (integer constant
    /// expressions).
    fn fpclass_mask(
        &mut self,
        call: &'tu Expression<'tu>,
        mask: &'tu Expression<'tu>,
    ) -> Option<u16> {
        let info = self.expression_info(mask);
        if self.types.unanalyzed(info.ty) {
            return None;
        }
        let ty = self.converted(info);
        let Some(value) = info
            .integer
            .filter(|_| info.ice && self.integer_type(ty).is_some())
        else {
            self.compiler_refusal(
                "argument to '__builtin_isfpclass' must be a constant integer",
                call.source_vectors,
            );
            return None;
        };
        let mask = value
            .to_i128()
            .and_then(|mask| u16::try_from(mask).ok())
            .filter(|&mask| mask <= 0x3FF);
        if mask.is_none() {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "argument value {value} is outside the valid range [0, 1023]"
            );
            self.compiler_refusal(text, call.source_vectors);
        }
        mask
    }

    /// The `__builtin_isfpclass` bit of the class of the constant `info` of
    /// the real floating type `operand`: signaling and quiet NaN (bits 0 and
    /// 1), then negative infinity, normal, subnormal and zero (2 to 5), then
    /// positive zero, subnormal, normal and infinity (6 to 9). A NaN is read
    /// as it stands, so that rounding does not quiet it; every other class
    /// from the value in `operand`'s format.
    /// C99: §5.2.4.2.2 paragraphs 2-4, pp. 23-24; PDF pp. 35-36.
    fn fpclass_constant(&self, info: ExpressionInfo<'tu>, operand: TypeId) -> Option<u16> {
        let signaling = self.signaling_constant(info, operand)?;
        let (sign, positive) = if self.binary128_type(operand) {
            let bits = self.binary128_value(info)?.real.to_bits();
            let exponent = bits >> 112 & 0x7FFF;
            let fraction = bits & ((1 << 112) - 1);
            let class = match (exponent, fraction) {
                | (0x7FFF, 0) => 9,
                | (0x7FFF, _) => return Some(if signaling { 1 } else { 2 }),
                | (0, 0) => 6,
                | (0, _) => 7,
                | _ => 8,
            };
            (bits >> 127 != 0, class)
        } else {
            let TypeKind::Scalar(scalar) = self.types.nodes[self.types.non_atomic(operand).index]
            else {
                return None;
            };
            let value = self.converted_floating(info, operand)?;
            let (sign, exponent, significand) = value.real.x87_parts()?;
            let minimum_exponent = match self.floating_precision(scalar)? {
                | _ if matches!(scalar, Scalar::Float16 | Scalar::Fp16) => 16383 - 14,
                | 1 => 16383 - 126,
                | 2 => 16383 - 1022,
                | _ => 1,
            };
            let class = match (exponent, significand) {
                | (0x7FFF, 0x8000_0000_0000_0000) => 9,
                | (0x7FFF, _) => return Some(if signaling { 1 } else { 2 }),
                | (_, 0) => 6,
                | _ if exponent < minimum_exponent => 7,
                | _ => 8,
            };
            (sign, class)
        };
        Some(1 << if sign { 11 - positive } else { positive })
    }

    /// `__builtin_isless(x, y)` and its siblings: both operands are real,
    /// at least one floating, and the usual arithmetic conversions bring
    /// them to the type they are compared in, as GCC and Clang check them.
    /// Constant operands fold, a NaN being unordered.
    /// C99: §7.12.14p1, p. 240; PDF p. 252; §6.3.1.8p1, pp. 44-45;
    /// PDF pp. 56-57.
    fn floating_compare_builtin(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
        compare: FloatCompare,
    ) -> ExpressionInfo<'tu> {
        let (left, right) = (self.expression_info(args[0]), self.expression_info(args[1]));
        let (lt, rt) = (self.converted(left), self.converted(right));
        if self.types.unanalyzed(lt) || self.types.unanalyzed(rt) {
            return Self::expression_result(expression, self.types.unknown());
        }
        // GCC compares decimal operands too (C23 §7.12.17, pp. 279-282;
        // PDF pp. 292-295).
        let floating = |this: &Self, ty: TypeId| {
            matches!(
                this.types.nodes[this.types.non_atomic(ty).index],
                TypeKind::Scalar(s) if s.floating() && !s.complex()
            ) || this.decimal_format(ty).is_some()
        };
        if !(self.real(lt) && self.real(rt)) || !(floating(self, lt) || floating(self, rt)) {
            return self.invalid_expression(expression, SemanticErrorKind::InvalidArgumentType);
        }
        let operand = self.common_arithmetic(left, right, lt, rt);
        let mut result = Self::expression_result(expression, self.types.scalar(Scalar::Int));
        result.operation_type = Some(operand);
        if left.constant == ConstantClass::Arithmetic && right.constant == ConstantClass::Arithmetic
        {
            let ordering = if let Some(format) = self.decimal_format(operand) {
                super::super::decimal_constant(&left, format, &self.types.nodes)
                    .zip(super::super::decimal_constant(
                        &right,
                        format,
                        &self.types.nodes,
                    ))
                    .map(|(left, right)| left.compare(right))
            } else if self.binary128_type(operand) {
                self.binary128_value(left)
                    .zip(self.binary128_value(right))
                    .map(|(left, right)| left.real.compare(right.real))
            } else {
                // GCC compares half operands' excess, as for `<`
                // (`half_operand`); Clang their rounded values.
                let value = |info| {
                    if self.half_type(operand) && self.half_in_float() {
                        self.half_operand(info, operand)
                    } else {
                        self.converted_floating(info, operand)
                    }
                };
                value(left).zip(value(right)).map(|(left, right)| {
                    match left.real.compare(right.real) {
                        | 2 => None,
                        | order => Some(order.cmp(&0)),
                    }
                })
            };
            if let Some(ordering) = ordering {
                result.integer = Some(Integer::int(i128::from(compare.holds(ordering))));
                result.ice = true;
                result.constant = ConstantClass::Arithmetic;
            }
        }
        result
    }

    /// `__builtin_complex(real, imaginary)`: after lvalue conversion both
    /// operands have the same real floating type, without promotion, and the
    /// result has the corresponding complex type. Two arithmetic constants
    /// form an arithmetic constant, so glibc's `CMPLX` initializes static
    /// objects. C99: complex types §6.2.5p11, p. 34; PDF p. 46; arithmetic
    /// constants §6.6p8, p. 96; PDF p. 108; `CMPLX` is C11 §7.3.9.3, p. 197;
    /// PDF p. 215. GNU extension: GCC "Other Builtins"; Clang rejects
    /// operands of different types.
    pub(in crate::translation_phases::semantic_analysis) fn complex_builtin(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
    ) -> ExpressionInfo<'tu> {
        let mut parts = [None; 2];
        for (part, &argument) in parts.iter_mut().zip(args) {
            let info = self.expression_info(argument);
            let ty = self.converted(info);
            if self.types.unanalyzed(ty) {
                return Self::expression_result(expression, self.types.unknown());
            }
            let ty = self.types.non_atomic(ty);
            let Some(scalar) = (match self.types.nodes[ty.index] {
                | TypeKind::Scalar(s) if s.floating() && !s.complex() => Some(s),
                | _ => None,
            }) else {
                self.error(
                    SemanticErrorKind::InvalidArgumentType,
                    argument.source_vectors,
                    None,
                    None,
                );
                return Self::expression_result(expression, self.types.unknown());
            };
            *part = Some((scalar, ty, info));
        }
        let [Some((scalar, operand, real)), Some((other, _, imaginary))] = parts else {
            return Self::expression_result(expression, self.types.unknown());
        };
        if scalar != other {
            self.error(
                SemanticErrorKind::InvalidArgumentType,
                args[1].source_vectors,
                None,
                None,
            );
            return Self::expression_result(expression, self.types.unknown());
        }
        let complex = scalar.complex_type();
        let mut result = Self::expression_result(expression, self.types.scalar(complex));
        result.operation_type = Some(operand);
        if real.constant == ConstantClass::Arithmetic
            && imaginary.constant == ConstantClass::Arithmetic
        {
            let value = |info| self.converted_floating(info, operand);
            if self.binary128_type(operand) {
                result.set_binary128(
                    self.binary128_value(real)
                        .zip(self.binary128_value(imaginary))
                        .map(|(re, im)| Binary128Value {
                            real: re.real,
                            imag: im.real,
                        }),
                );
                result.constant = ConstantClass::Arithmetic;
                self.mark_unfolded_binary128(&mut result);
            } else if let Some((re, im)) = value(real).zip(value(imaginary)) {
                result.set_floating(Some(Floating {
                    real: re.real,
                    imag: im.real,
                }));
                result.constant = ConstantClass::Arithmetic;
            }
        }
        result
    }

    /// Whether `__builtin_isinf` of a constant negative infinity folds to
    /// -1, as GCC's `fold_builtin_classify` folds it; Clang folds 1. At run
    /// time both give 1.
    fn gcc_folds_isinf_sign(&self) -> bool {
        self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
    }

    /// Folds a classification or `fabs` of a decimal constant, as GCC folds
    /// those it folds; `__builtin_isnormal` and `__builtin_fpclassify`, on
    /// which GCC 13 fails with an internal error, fold to their C23
    /// meaning. A decimal operand converts to the fixed type of
    /// `__builtin_isnand32` and its kin first.
    /// C23: §7.12.3, pp. 238-241; PDF pp. 251-254; §5.2.5.3.4 paragraph 5,
    /// p. 31; PDF p. 44 (`DEC32_MIN`, the least normal value).
    fn fold_decimal_classification(
        &self,
        result: &mut ExpressionInfo<'tu>,
        operation: FloatOperation,
        (classes, args): (&[&'tu Expression<'tu>], &[&'tu Expression<'tu>]),
        format: DecimalFormat,
    ) {
        let constant = classes
            .iter()
            .chain(args)
            .all(|arg| self.expression_info(arg).constant == ConstantClass::Arithmetic);
        let Some(value) = constant
            .then(|| {
                super::super::decimal_constant(
                    &self.expression_info(args[0]),
                    format,
                    &self.types.nodes,
                )
            })
            .flatten()
        else {
            return;
        };
        if operation == FloatOperation::Fabs {
            result.set_decimal(Some(value.abs()));
            result.constant = ConstantClass::Arithmetic;
            return;
        }
        let class = value.class();
        let folded = if operation == FloatOperation::Issignaling {
            i128::from(matches!(
                class,
                DecimalClass::Nan {
                    signaling: true,
                    ..
                }
            ))
        } else {
            let class = match class {
                | DecimalClass::Nan { .. } => FloatClass::Nan,
                | DecimalClass::Infinite => FloatClass::Infinite,
                | _ if value.is_zero() => FloatClass::Zero,
                | _ if value.is_normal() => FloatClass::Normal,
                | _ => FloatClass::Subnormal,
            };
            let Some(folded) =
                self.classification(operation, classes, (value.is_negative(), class))
            else {
                return;
            };
            folded
        };
        result.integer = Some(Integer::int(folded));
        result.ice = true;
        result.constant = ConstantClass::Arithmetic;
    }

    /// Folds a classification of a constant already rounded to `operand`,
    /// from its exact x87 parts. A value is normal in its own format when its
    /// exponent reaches that format's minimum: binary32 and binary64
    /// subnormals are normal x87 values. C99: §7.12.3, pp. 216-217;
    /// PDF pp. 228-229; normalized numbers §5.2.4.2.2p2, p. 23; PDF p. 35.
    fn classify_constant(
        &self,
        operation: FloatOperation,
        classes: &[&'tu Expression<'tu>],
        operand: TypeId,
        (sign, exponent, significand): (bool, u16, u64),
    ) -> Option<i128> {
        let TypeKind::Scalar(scalar) = self.types.nodes[self.types.non_atomic(operand).index]
        else {
            return None;
        };
        let minimum_exponent = match self.floating_precision(scalar)? {
            // A `_Float16` is normal from 2^-14, whatever precision it was
            // evaluated to; a `__bf16` from 2^-126, as a `float`.
            | _ if matches!(scalar, Scalar::Float16 | Scalar::Fp16) => 16383 - 14,
            | 1 => 16383 - 126,
            | 2 => 16383 - 1022,
            | _ => 1,
        };
        let class = if exponent == 0x7FFF {
            if significand == 1 << 63 {
                FloatClass::Infinite
            } else {
                FloatClass::Nan
            }
        } else if significand == 0 {
            FloatClass::Zero
        } else if exponent >= minimum_exponent {
            FloatClass::Normal
        } else {
            FloatClass::Subnormal
        };
        self.classification(operation, classes, (sign, class))
    }

    /// The value of the classification `operation` of a constant of sign
    /// `negative` and class `class`, after `__builtin_fpclassify`'s class
    /// codes; `None`
    /// for an operation folded apart, or a class code that is no constant.
    /// GCC folds a constant negative infinity's `isinf` to -1, as
    /// `isinf_sign` (`fold_builtin_classify`), where Clang gives 1.
    /// C99: §7.12.3, pp. 216-217; PDF pp. 228-229.
    fn classification(
        &self,
        operation: FloatOperation,
        classes: &[&'tu Expression<'tu>],
        (negative, class): (bool, FloatClass),
    ) -> Option<i128> {
        let infinite = class == FloatClass::Infinite;
        let nan = class == FloatClass::Nan;
        Some(match operation {
            | FloatOperation::Signbit => i128::from(negative),
            | FloatOperation::Isinf if negative && infinite && self.gcc_folds_isinf_sign() => -1,
            | FloatOperation::Isinf => i128::from(infinite),
            | FloatOperation::Isnan => i128::from(nan),
            | FloatOperation::Isfinite => i128::from(!nan && !infinite),
            | FloatOperation::Isnormal => i128::from(class == FloatClass::Normal),
            | FloatOperation::IsinfSign => match (infinite, negative) {
                | (false, _) => 0,
                | (true, false) => 1,
                | (true, true) => -1,
            },
            | FloatOperation::Fpclassify => self.class_code(classes[class as usize])?,
            // Folded apart, from the value before rounding.
            | FloatOperation::Issignaling
            | FloatOperation::Isfpclass
            | FloatOperation::Issubnormal
            | FloatOperation::Iszero
            | FloatOperation::Copysign
            | FloatOperation::Fabs
            | FloatOperation::Compare(_) => return None,
        })
    }

    /// The constant class code `class` of `__builtin_fpclassify` converted
    /// to the `int` parameter it is passed to, as GCC folds the conversion,
    /// or `None` when it is no arithmetic constant: `4294967297LL` is 1,
    /// `2.5` and `2.5df` are 2, a value beyond `int`'s range its nearest
    /// bound, and a NaN 0.
    /// C99: §6.3.1.3 paragraph 3, p. 43; PDF p. 55; §6.3.1.4 paragraph 1,
    /// p. 43; PDF p. 55. C23: §6.3.1.4 paragraph 2, p. 47; PDF p. 60.
    fn class_code(&self, class: &'tu Expression<'tu>) -> Option<i128> {
        use crate::translation_phases::preprocessing::FloatTokenType;
        let info = self.expression_info(class);
        if info.constant != ConstantClass::Arithmetic {
            return None;
        }
        let int = self.resolved.argument_type(class, info.ty);
        let (bits, signed) = self.integer_type(int)?;
        let value = if let Some(value) = info.integer {
            self.wide.convert(value, bits, signed)
        } else if let Some(value) = info.decimal() {
            let (value, _) = value.saturated_integer(signed, bits);
            Integer::int(value.cast_signed()).cast(bits, signed)
        } else if let Some(value) = info.binary128() {
            self.saturated_float_cast(int, FloatTokenType::Float128(value.real), None)?
                .0
        } else {
            let value = self.floating_value(info)?;
            self.saturated_float_cast(int, FloatTokenType::LongDouble(value.real), None)?
                .0
        };
        Some(value.value)
    }
}

/// The class of a constant a classification reads, numbered as the
/// class codes of `__builtin_fpclassify` are ordered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FloatClass {
    Nan,
    Infinite,
    Normal,
    Subnormal,
    Zero,
}

/// The sign and class of a binary128 value from its encoding: a sign bit,
/// 15 exponent bits and 112 fraction bits.
/// IEEE 754-2008: §3.4 (binary interchange formats).
const fn binary128_parts(bits: u128) -> (bool, FloatClass) {
    let exponent = (bits >> 112) & 0x7FFF;
    let fraction = bits & ((1 << 112) - 1);
    let class = match (exponent, fraction) {
        | (0x7FFF, 0) => FloatClass::Infinite,
        | (0x7FFF, _) => FloatClass::Nan,
        | (0, 0) => FloatClass::Zero,
        | (0, _) => FloatClass::Subnormal,
        | _ => FloatClass::Normal,
    };
    (bits >> 127 != 0, class)
}

/// GCC/glibc numeric NaN tags accept an unsigned integer in base 0. An empty
/// or unrecognized n-char sequence selects the implementation's default NaN.
/// C99: §7.12.11.2p2, p. 237; PDF p. 249 (implementation-defined payload).
pub(in crate::translation_phases::semantic_analysis) fn nan_payload(tag: &[u8]) -> u64 {
    let Some((radix, digits)) = payload_digits(tag) else {
        return 0;
    };
    let mut payload = 0_u64;
    for digit in digits {
        payload = payload
            .saturating_mul(u64::from(radix))
            .saturating_add(u64::from(digit));
    }
    payload
}

/// The payload a binary128 NaN builtin takes from its tag: the tag's
/// unsigned value in base 0, of which GCC keeps the low bits that fit the
/// fraction, so a payload may exceed 64 bits; an unrecognized tag gives
/// zero.
/// GNU extension: GCC manual, "Other Builtins" (`__builtin_nanf128`).
pub(in crate::translation_phases::semantic_analysis) fn nan_payload_wide(tag: &[u8]) -> u128 {
    let Some((radix, digits)) = payload_digits(tag) else {
        return 0;
    };
    let mut payload = 0_u128;
    for digit in digits {
        payload = payload
            .wrapping_mul(u128::from(radix))
            .wrapping_add(u128::from(digit));
    }
    payload
}

/// The radix and digit values of a NaN tag in base 0, or `None` when a
/// character is not a digit of the radix.
fn payload_digits(tag: &[u8]) -> Option<(u32, impl Iterator<Item = u32>)> {
    let tag = tag.split(|&byte| byte == 0).next().unwrap_or_default();
    let (radix, digits) = if tag.starts_with(b"0x") || tag.starts_with(b"0X") {
        (16, &tag[2..])
    } else if tag.starts_with(b"0") {
        (8, tag)
    } else {
        (10, tag)
    };
    digits
        .iter()
        .all(|&byte| char::from(byte).is_digit(radix))
        .then(|| {
            (
                radix,
                digits
                    .iter()
                    .filter_map(move |&byte| char::from(byte).to_digit(radix)),
            )
        })
}

/// A NaN payload for the carrier at `float` precision, where a 16-bit
/// result's own fraction bits narrow from: GCC and Clang give `_Float16`
/// and `__bf16` NaNs the tag's low payload bits in their own fraction
/// (`__builtin_nanf16 ("5")` is `0x7e05`), which sit 13 and 16 bits higher
/// in `float`'s. Any other type's payload is unchanged.
/// C99: §7.12.11.2 paragraph 2, p. 237; PDF p. 249 (implementation-defined
/// payload).
pub(in crate::translation_phases::semantic_analysis) fn half_payload(
    scalar: Scalar,
    payload: u64,
) -> u64 {
    match scalar.real_type().half_format() {
        | Some(crate::half_precision::HalfFormat::Binary16) => (payload & 0x1FF) << 13,
        | Some(crate::half_precision::HalfFormat::BFloat16) => (payload & 0x3F) << 16,
        | None => payload,
    }
}
