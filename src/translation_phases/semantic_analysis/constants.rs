//! Phase-7 arithmetic constant values, including complex components.
//! Standard floating constants compute in the x87 `long double` carrier of
//! the software floating library (`crate::float_parsing`), rounded to their
//! type's precision; binary128 constants compute with the
//! software IEEE binary128 arithmetic of `crate::binary128`, so a folded
//! value is the one libgcc's routines give at run time. An invalid
//! operation's NaN takes the sign of whoever computes it ([`NanSource`]).
//! C99: §6.6p4-8, pp. 95-96; PDF pp. 107-108; arithmetic conversions
//! §6.3.1.8, pp. 44-45; PDF pp. 56-57. Integer arithmetic remains in
//! integer.rs.

use std::cmp::Ordering;

use super::{
    Analyzer,
    SemanticTranslationUnit,
    WideStore,
    expressions::{
        ConstantClass,
        ExpressionInfo,
    },
    integer::Integer,
    types::{
        Scalar,
        TargetLayout,
        TypeId,
        TypeKind,
    },
};
use crate::{
    binary128::Binary128,
    float_parsing::LongDouble,
    half_precision::HalfFormat,
    translation_phases::{
        Context,
        parsing::syntax::BinaryOperator,
        preprocessing::HalfConstant,
    },
    x87::X87,
};

/// Who computes the NaN an invalid operation gives (`0/0`, `∞ - ∞`,
/// `0 × ∞`, `∞/∞`), which decides its sign. IEC 60559 leaves a NaN's sign
/// unspecified (IEEE 754-2008 §6.3), and the two computers differ: the
/// x86-64 hardware gives its default NaN, whose sign bit is set, while GCC's
/// `real.c` and LLVM's `APFloat` give the positive quiet NaN. Only the
/// initializer of an object with static storage duration and an expression
/// a context requires to be constant (an array bound, enumerator, case
/// label and the like) are computed at translation time; any other floating
/// constant expression is evaluated as if during execution, and there bcc
/// keeps the hardware's NaN.
/// C99: §6.6 paragraph 2, p. 95; PDF p. 107; §6.7.8 paragraph 4, p. 125;
/// PDF p. 137; §F.7.4 paragraph 1,
/// p. 449; PDF p. 461; §F.7.5 paragraph 1, p. 450; PDF p. 462.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NanSource {
    /// The compiler's own arithmetic, as in a static initializer.
    Compiler,
    /// The hardware at run time.
    Runtime,
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Who computes an invalid operation analyzed now ([`NanSource`]): the
    /// compiler outside a function, in the initializer of a static or
    /// thread-local object, and wherever a context requires an integer or
    /// arithmetic constant (an array bound, whether or not it turns out
    /// variable length, an enumerator, case label, array designator, static
    /// assertion, bit-field or `_BitInt` width, alignment or attribute
    /// argument), which GCC and Clang fold at translation time, so that one
    /// such expression has one value in every scope; and the hardware in any
    /// other expression in a function body, and in an operand of what stores
    /// or calls at run time ([`Self::runs_at_run_time`]) even inside such a
    /// context, like `(x = 0.0 / 0.0, n)` as a bound, unless a context nested
    /// deeper in that operand requires a constant again. GCC and Clang fold
    /// some operations there too, but which ones depends on trapping math,
    /// pragmas, inlining and the operand order of their code, so bcc computes
    /// every one as the hardware does, and leaves its operand order to decide
    /// which NaN survives where two meet. The tcc and msvc identities keep
    /// the hardware's NaN everywhere: TCC folds no operation whose result is
    /// not finite (its `gen_opif`) and rejects one in a static initializer,
    /// and there is no `cl` to check against.
    /// C99: §6.6 paragraph 2, p. 95; PDF p. 107; §6.7.5.2 paragraph 4,
    /// p. 116; PDF p. 128; §6.7.8 paragraph 4, p. 125; PDF p. 137; §F.7.4
    /// paragraph 1, p. 449; PDF p. 461.
    pub(super) fn nan_source(&self) -> NanSource {
        use crate::configuration::CompilerIdentity;
        let folds = !matches!(
            self.context.configuration.compiler_identity(),
            CompilerIdentity::Tcc | CompilerIdentity::Msvc
        );
        if folds && self.translation_time() {
            NanSource::Compiler
        } else {
            NanSource::Runtime
        }
    }

    /// Whether a floating operation analyzed now is evaluated during
    /// translation: outside a function, in the initializer of a static or
    /// thread-local object, or where a context requires a constant, unless
    /// an operand of what stores or calls at run time encloses it
    /// ([`Self::nan_source`]).
    /// C99: §F.7.4 paragraph 1, p. 449; PDF p. 461; §F.7.5 paragraph 1,
    /// p. 450; PDF p. 462.
    pub(super) fn translation_time(&self) -> bool {
        let depth = self.constant_contexts + self.translation_nans;
        let constant = depth != 0 && self.runtime_floor.is_none_or(|floor| depth > floor);
        self.initializing_static() || constant || self.functions.current.is_none()
    }

    /// Whether `e` stores when it runs: an assignment, increment or
    /// decrement, compound literal or statement expression, whose operands a
    /// function computes at run time, as GCC and Clang do under trapping
    /// math, even in an array bound, which then has variable length. A call
    /// of a function other than a builtin does too, which its arguments
    /// decide once the callee is known (`FunctionWork::CallArguments`).
    /// C99: §5.1.2.3 paragraph 2, p. 13; PDF p. 25.
    pub(super) fn runs_at_run_time(
        e: &crate::translation_phases::parsing::syntax::Expression<'_>,
    ) -> bool {
        use crate::translation_phases::parsing::syntax::{
            BinaryOperator as B,
            ExpressionType as E,
            UnaryOperator as U,
        };
        match e.kind {
            | E::Binary { operator, .. } => matches!(
                operator,
                B::Assignment
                    | B::MultiplicationAssignment
                    | B::DivisionAssignment
                    | B::ModuloAssignment
                    | B::AdditionAssignment
                    | B::SubtractionAssignment
                    | B::LeftShiftAssignment
                    | B::RightShiftAssignment
                    | B::BitwiseAndAssignment
                    | B::BitwiseXorAssignment
                    | B::BitwiseOrAssignment
            ),
            | E::Unary { operator, .. } => matches!(
                operator,
                U::PreIncrement | U::PreDecrement | U::PostIncrement | U::PostDecrement
            ),
            | E::CompoundLiteral { .. } | E::StatementExpression(_) => true,
            | _ => false,
        }
    }

    /// Enters the operands of what stores or calls at run time, which keep
    /// the hardware's NaN unless a constant context nested deeper requires a
    /// constant: the work scheduled after this call is those operands, and
    /// the scope ends once they are done.
    pub(super) fn enter_runtime_nans(&mut self) {
        let previous = self
            .runtime_floor
            .replace(self.constant_contexts + self.translation_nans);
        self.work.push(super::Work::LeaveRuntimeNans(previous));
    }

    /// `left op right` for operands of types `left_type` and `right_type`,
    /// whose values are already converted to the real or complex floating
    /// type `operand_type`, with the NaN of [`Self::nan_source`]: the value
    /// [`Self::floating_binary`] gives, not yet rounded to the result type.
    pub(super) fn floating_operation(
        &self,
        op: BinaryOperator,
        [left, right]: [Floating; 2],
        [left_type, right_type]: [TypeId; 2],
        operand_type: TypeId,
    ) -> Option<Floating> {
        let TypeKind::Scalar(scalar) = self.types.nodes[operand_type.index] else {
            unreachable!("floating scalar operation")
        };
        let precision = self
            .floating_precision(scalar)
            .expect("foldable real precision");
        let complex =
            |ty: TypeId| matches!(self.types.nodes[ty.index], TypeKind::Scalar(s) if s.complex());
        let domains = u8::from(complex(left_type)) | (u8::from(complex(right_type)) << 1);
        Self::floating_binary(op, left, right, precision, domains, self.nan_source())
    }

    /// IEC 60559 arithmetic: a zero divisor gives an infinity or NaN
    /// (Annex F.3), and an invalid operation the NaN of `source`.
    /// C99: §6.5.5-§6.5.6, pp. 82-84; PDF pp. 94-96.
    pub(super) fn floating_binary(
        op: BinaryOperator,
        left: Floating,
        right: Floating,
        precision: i32,
        domains: u8,
        source: NanSource,
    ) -> Option<Floating> {
        use BinaryOperator as B;
        let operation = match op {
            | B::Addition => 0,
            | B::Subtraction => 1,
            | B::Multiplication => 2,
            | B::Division => 3,
            | _ => return None,
        };
        let folded = source != NanSource::Runtime;
        let arithmetic = |a: LongDouble, b: LongDouble, operation| {
            if folded && a.is_nan() && b.is_nan() {
                // GCC's `real.c` and LLVM's `APFloat` keep the first NaN,
                // where x87 keeps the one with the greater significand.
                return a.arithmetic(a, operation, precision);
            }
            let result = a.arithmetic(b, operation, precision);
            if folded {
                compiler_nan(result, &[a, b])
            } else {
                result
            }
        };
        if domains == 1 || domains == 2 {
            let imaginary = if domains == 1 { left.imag } else { right.imag };
            match op {
                | B::Addition =>
                    return Some(Floating {
                        real: arithmetic(left.real, right.real, 0),
                        imag: imaginary,
                    }),
                | B::Subtraction =>
                    return Some(Floating {
                        real: arithmetic(left.real, right.real, 1),
                        imag: if domains == 1 {
                            imaginary
                        } else {
                            imaginary.negate()
                        },
                    }),
                // Which of two NaNs a product keeps depends on operand order:
                // the compilers' folds keep the source order, and the
                // hardware's the order the generated code computes in, the
                // complex part first.
                | B::Multiplication =>
                    return Some(Floating {
                        real: arithmetic(left.real, right.real, 2),
                        imag: if domains == 1 || !folded {
                            arithmetic(
                                imaginary,
                                if domains == 1 { right.real } else { left.real },
                                2,
                            )
                        } else {
                            arithmetic(left.real, right.imag, 2)
                        },
                    }),
                | B::Division if domains == 1 =>
                    return Some(Floating {
                        real: arithmetic(left.real, right.real, 3),
                        imag: arithmetic(imaginary, right.real, 3),
                    }),
                | _ => {},
            }
        }
        // A complex sum or difference computes each part from that part of
        // its operands alone, as a real one does.
        if domains == 3 && folded && matches!(op, B::Addition | B::Subtraction) {
            return Some(Floating {
                real: arithmetic(left.real, right.real, operation),
                imag: arithmetic(left.imag, right.imag, operation),
            });
        }
        if domains != 0 {
            let [real, imag] = LongDouble::complex_arithmetic(
                [left.real, left.imag],
                [right.real, right.imag],
                operation,
                precision,
            );
            if !folded {
                return Some(Floating { real, imag });
            }
            let operands = [left.real, left.imag, right.real, right.imag];
            Some(Floating {
                real: compiler_nan(real, &operands),
                imag: compiler_nan(imag, &operands),
            })
        } else {
            Some(Floating::real(arithmetic(left.real, right.real, operation)))
        }
    }

    /// Folds floating equality and ordering, including unordered NaNs.
    /// C99: §F.3 paragraph 1, pp. 445-447; PDF pp. 457-459.
    /// C99: §6.5.8 paragraph 6, p. 86; PDF p. 98.
    /// C99: §6.5.9 paragraph 3, p. 86; PDF p. 98.
    pub(super) fn floating_comparison(
        op: BinaryOperator,
        left: Floating,
        right: Floating,
    ) -> Option<Integer> {
        use BinaryOperator as B;
        // A NaN operand is unordered: only inequality holds (Annex F.3).
        let comparison = left.real.compare(right.real);
        let imaginary = left.imag.compare(right.imag);
        let unordered = comparison == 2 || imaginary == 2;
        let equal = comparison == 0 && imaginary == 0;
        // A relational operator raises "invalid" for any NaN operand, and
        // every comparison for a signaling one (Annex F.3; §7.12.14).
        let signaling = |value: LongDouble| {
            value.is_nan()
                && value
                    .x87_parts()
                    .is_some_and(|(_, _, significand)| significand & (1 << 62) == 0)
        };
        if (unordered && !matches!(op, B::Equal | B::NotEqual))
            || [left.real, left.imag, right.real, right.imag]
                .into_iter()
                .any(signaling)
        {
            crate::float_parsing::raise_exception();
        }
        let result = match op {
            | B::Equal => equal,
            | B::NotEqual => !equal,
            | _ if unordered => false,
            | B::LessThan => comparison < 0,
            | B::LessThanOrEqual => comparison <= 0,
            | B::GreaterThan => comparison > 0,
            | B::GreaterThanOrEqual => comparison >= 0,
            | _ => return None,
        };
        Some(Integer::int(i128::from(result)))
    }

    /// C99: §6.3.1.3-§6.3.1.8, pp. 43-45; PDF pp. 55-57. A `_Float16` or
    /// `__bf16` value is the one its consumer reads: see
    /// [`Self::half_operand`].
    pub(super) fn floating_value(&self, info: ExpressionInfo<'tu>) -> Option<Floating> {
        if let Some(value) = info.floating() {
            if let Some(format) = self.half_format(info.ty)
                && !self.half_in_float()
            {
                return Some(round_halves(value, format));
            }
            return Some(value);
        }
        // The x87 carrier's 64 bits, rounded once; a conversion to a
        // narrower type reads the integer itself (`converted_floating`).
        self.integer_value(info.integer?, crate::ir::Type::F80)
            .map(Floating::real)
    }

    /// `info`'s value converted to the arithmetic type `ty`. An integer
    /// rounds once from its exact value: [`Self::floating_value`] holds it
    /// at the x87 format's 64 bits, and rounding that again to a narrower
    /// format would round a 128-bit integer twice.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56; §6.3.1.5,
    /// p. 44; PDF p. 56.
    pub(super) fn converted_floating(
        &self,
        info: ExpressionInfo<'tu>,
        ty: TypeId,
    ) -> Option<Floating> {
        if info.floating().is_none()
            && let Some(integer) = info.integer
        {
            return self.integer_floating(integer, ty);
        }
        let value = self.floating_value(info)?;
        if self.carrier_format(info.ty).is_some()
            && self.carrier_format(info.ty) == self.carrier_format(ty)
        {
            let rounded = self.round_floating(value, ty)?;
            return Some(Floating {
                real: kept_nan(value.real, rounded.real),
                imag: kept_nan(value.imag, rounded.imag),
            });
        }
        self.round_floating(self.quieted(value), ty)
    }

    /// The format of the real floating type `ty`, or of a complex type's
    /// parts; `None` for every other type. A conversion between two types
    /// of one format, such as a cast to the operand's own type, a `?:` arm
    /// of its result's type, or `double` to an MSVC `long double`, keeps a
    /// signaling NaN, as Clang's evaluator and GCC's folding keep it.
    /// C99: §6.3.1.5 paragraph 1, p. 44; PDF p. 56.
    pub(in crate::translation_phases::semantic_analysis) fn carrier_format(
        &self,
        ty: TypeId,
    ) -> Option<crate::ir::Type> {
        carrier_format(
            &self.types.nodes[self.types.non_atomic(ty).index],
            &self.types.target,
        )
    }

    /// `value` with each signaling NaN part made quiet, as a conversion to
    /// another format delivers it; see [`quieted_nan`].
    fn quieted(&self, value: Floating) -> Floating {
        let gcc = gcc_nans(self.context);
        Floating {
            real: quieted_nan(value.real, gcc),
            imag: quieted_nan(value.imag, gcc),
        }
    }

    /// The integer constant `integer` converted to the floating type `ty`,
    /// rounded once from its exact value. Every folded conversion of an
    /// integer to a floating type goes through here.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56.
    pub(super) fn integer_floating(&self, integer: Integer, ty: TypeId) -> Option<Floating> {
        let TypeKind::Scalar(scalar) = self.types.nodes[self.types.non_atomic(ty).index] else {
            return None;
        };
        match carrier_type(scalar.real_type(), &self.types.target) {
            | Some(format) => self.integer_value(integer, format).map(Floating::real),
            // Binary128 constants fold apart; the carrier is the nearest.
            | None => self
                .integer_value(integer, crate::ir::Type::F80)
                .map(Floating::real)
                .and_then(|value| self.round_floating(value, ty)),
        }
    }

    /// Tests scalar constant truth for logical and conditional evaluation.
    /// C99: §6.5.3.3 paragraph 5, p. 79; PDF p. 91.
    /// C99: §6.5.15 paragraph 4, p. 90; PDF p. 102.
    pub(super) fn constant_truth(info: ExpressionInfo<'tu>) -> Option<bool> {
        info.integer
            .map(|v| !v.is_zero())
            .or_else(|| info.floating().map(Floating::truth))
            .or_else(|| info.binary128().map(Binary128Value::truth))
            // C23 §6.3.1.2p1: a decimal NaN compares unequal to zero.
            .or_else(|| info.decimal().map(|value| !value.is_zero()))
    }

    /// C99: §6.3.1.5-§6.3.1.8, pp. 44-45; PDF pp. 56-57.
    pub(super) fn round_floating(&self, value: Floating, ty: TypeId) -> Option<Floating> {
        let ty = self.types.non_atomic(ty);
        let TypeKind::Scalar(scalar) = self.types.nodes[ty.index] else {
            return None;
        };
        // A complex integer type keeps each part's integer value, wrapped
        // to the part's width as an integer conversion wraps (C99
        // §6.3.1.3p2), after truncation of a floating part (§6.3.1.4p1).
        // GNU extension: GCC manual, "Complex Numbers".
        if scalar.complex_integer() {
            let (bits, signed) = self.types.target.integer(scalar.real_type())?;
            let part = |value: LongDouble| {
                let truncated =
                    crate::float_parsing::bits::to_integer(&value, 128, true)?.cast_signed();
                self.integer_value(
                    Integer::int(truncated).cast(bits, signed),
                    crate::ir::Type::F80,
                )
            };
            return Some(Floating {
                real: part(value.real)?,
                imag: if scalar.complex() {
                    part(value.imag)?
                } else {
                    LongDouble::ZERO
                },
            });
        }
        if let Some(format) = scalar.real_type().half_format() {
            return Some(Floating {
                real: round_half(value.real, format),
                imag: if scalar.complex() {
                    round_half(value.imag, format)
                } else {
                    LongDouble::ZERO
                },
            });
        }
        let precision = self.floating_precision(scalar)?;
        let complex = scalar.complex();
        Some(Floating {
            real: value.real.arithmetic(LongDouble::ZERO, 4, precision),
            imag: if complex {
                value.imag.arithmetic(LongDouble::ZERO, 4, precision)
            } else {
                LongDouble::ZERO
            },
        })
    }

    /// The carrier's rounding precision for a real or complex floating
    /// scalar: 1 for binary32 and the 16-bit formats, 2 for binary64 and 3
    /// for x87 extended.
    /// Binary128 has no carrier precision. An interchange or extended type
    /// rounds as the standard type whose representation it shares.
    /// C99: implementation-defined floating representations §6.2.5p10,
    /// p. 34; PDF p. 46; characteristics §5.2.4.2.2, pp. 23-27; PDF pp. 35-39.
    pub(super) fn floating_precision(&self, scalar: Scalar) -> Option<i32> {
        Some(match scalar.representation() {
            // `_Float16` and `__bf16` arithmetic computes in `float`; see
            // [`Self::half_operand`].
            | Scalar::Float
            | Scalar::ComplexFloat
            | Scalar::Float16
            | Scalar::ComplexFloat16
            | Scalar::BFloat16
            | Scalar::Fp16 => 1,
            | Scalar::Double | Scalar::ComplexDouble => 2,
            | Scalar::LongDouble | Scalar::ComplexLongDouble =>
                if self.types.target.long_double_is_double() {
                    2
                } else if self.types.target.long_double_is_binary128() {
                    return None;
                } else {
                    3
                },
            | _ => return None,
        })
    }

    /// Whether every `_Float16` and `__bf16` value is evaluated to the range
    /// and precision of `float` and rounded only by a conversion to its type
    /// (an assignment, a cast, an argument or a return), as GCC evaluates it
    /// on x86-64 (`-fexcess-precision=standard`): constants, the arithmetic
    /// operators, `?:` and the comma operator keep the excess, and a
    /// conversion to another type converts the excess value. Otherwise, as
    /// Clang evaluates it (`-ffloat16-excess-precision=standard` and
    /// `-fbfloat16-excess-precision=standard`), only an operand of `+`, `-`,
    /// `*`, `/` or unary `+` and `-` of its own type that is itself one of
    /// those keeps its excess, and every other use, a conversion between the
    /// two types included, reads the value rounded to its type.
    /// C99: §5.2.4.2.2 paragraph 7, p. 24; PDF p. 36 (evaluation formats,
    /// implementation-defined); §6.3.1.8 paragraph 2, p. 45; PDF p. 57.
    pub(super) fn half_in_float(&self) -> bool {
        self.context.configuration.half_in_float()
    }

    /// Whether `ty` is `_Float16`, `_Complex _Float16` or `__bf16`, which
    /// compute in `float`.
    pub(super) fn half_type(&self, ty: TypeId) -> bool {
        self.half_format(ty).is_some()
    }

    /// The format of `_Float16`, `_Complex _Float16` or `__bf16`; `None` for
    /// any other type, `__fp16` included, whose values promote to `float`
    /// instead.
    pub(super) fn half_format(&self, ty: TypeId) -> Option<HalfFormat> {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(Scalar::Float16 | Scalar::ComplexFloat16) =>
                Some(HalfFormat::Binary16),
            | TypeKind::Scalar(Scalar::BFloat16) => Some(HalfFormat::BFloat16),
            | _ => None,
        }
    }

    /// Whether GCC's cast of `operand` to `target` keeps the operand's value
    /// unrounded: a plain value of one half type converted to the other
    /// (real or complex), which GCC folds only after it parses it, unless
    /// the operand is a literal it folds at once
    /// ([`super::excess::folded_constant`]). See `lowering/half.rs`.
    /// C99: §6.3.1.5 paragraph 2, p. 44; PDF p. 56; §5.2.4.2.2 paragraph 7,
    /// p. 24; PDF p. 36.
    pub(super) fn unrounded_half_cast(&self, operand: ExpressionInfo<'tu>, target: TypeId) -> bool {
        let to = match self.types.nodes[self.types.non_atomic(target).index] {
            | TypeKind::Scalar(Scalar::ComplexFloat16) => Some(HalfFormat::Binary16),
            | _ => self.half_format(target),
        };
        let lookup = |e| Some(self.expression_info(e));
        self.half_in_float()
            && to.is_some()
            && self.half_format(operand.ty).is_some()
            && self.half_format(operand.ty) != to
            && operand.floating().is_some()
            && !super::excess::excess_expression(operand.expression, &lookup)
            && !super::excess::folded_constant(operand.expression, &lookup, &|ty| match self
                .types
                .nodes[self.types.non_atomic(ty).index]
            {
                | TypeKind::Scalar(scalar) => Some(scalar),
                | _ => None,
            })
    }

    /// Whether `ty` is a complex floating type.
    pub(super) fn complex_type(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(ty).index],
            TypeKind::Scalar(scalar) if scalar.complex()
        )
    }

    /// Whether `ty` is Clang's storage-only `__fp16`.
    pub(super) fn storage_half(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[self.types.non_atomic(ty).index],
            TypeKind::Scalar(Scalar::Fp16)
        )
    }

    /// The value an operand of a `_Float16` or `__bf16` operator of type
    /// `ty` contributes: its own folded value, excess included, when it has
    /// that type; for GCC, any other half operand's excess and an integer
    /// converted to `float`; for Clang, their values rounded to `ty`. The
    /// result of the operator keeps its `float` precision; see
    /// [`Self::half_in_float`].
    /// C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57.
    pub(super) fn half_operand(&self, info: ExpressionInfo<'tu>, ty: TypeId) -> Option<Floating> {
        let format = self.half_format(ty)?;
        if self.half_format(info.ty) == Some(format)
            || (self.half_in_float() && self.half_type(info.ty))
        {
            return info.floating();
        }
        // An integer rounds once, to `float` for GCC and to the type for
        // Clang.
        if info.floating().is_none()
            && let Some(integer) = info.integer
        {
            let to = match (self.half_in_float(), format) {
                | (true, _) => crate::ir::Type::F32,
                | (false, HalfFormat::Binary16) => crate::ir::Type::F16,
                | (false, HalfFormat::BFloat16) => crate::ir::Type::BF16,
            };
            return self.integer_value(integer, to).map(Floating::real);
        }
        let value = self.floating_value(info)?;
        Some(if self.half_in_float() {
            Floating {
                real: value.real.arithmetic(LongDouble::ZERO, 4, 1),
                imag: value.imag.arithmetic(LongDouble::ZERO, 4, 1),
            }
        } else {
            round_halves(value, format)
        })
    }

    /// The folded value of a `_Float16` arithmetic operator computed in
    /// `float` as `value`. GCC keeps it. Clang's constant evaluator rounds
    /// each operation to `_Float16` (`static_assert ((int) (60000.0f16 * 2 /
    /// 4) == 30000)` fails there), while its function code keeps the excess
    /// through the chain, so the rounded value is the constant-context one
    /// and function code evaluates the operator itself
    /// ([`ExpressionInfo::runtime_query`]).
    pub(super) fn half_result(&self, value: Floating, info: &mut ExpressionInfo<'tu>) -> Floating {
        let Some(format) = self.half_format(info.ty).filter(|_| !self.half_in_float()) else {
            return value;
        };
        info.runtime_query = true;
        round_halves(value, format)
    }

    /// The literal value of an `f16` (or GCC's `bf16`) constant: binary32
    /// for GCC, its own format for Clang.
    pub(super) fn half_constant(&self, constant: HalfConstant, format: HalfFormat) -> f32 {
        if self.half_in_float() {
            constant.single
        } else {
            format.widen(constant.bits)
        }
    }

    /// Negation keeps the sign of zero (Annex F.3).
    /// C99: §F.3 paragraph 1, pp. 445-447; PDF pp. 457-459.
    /// C99: §6.5.3.3 paragraph 3, p. 79; PDF p. 91.
    pub(super) fn floating_negate(value: Floating) -> Floating {
        Floating {
            real: value.real.negate(),
            imag: value.imag.negate(),
        }
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// An arithmetic constant converted to binary128: its folded binary128
    /// value, its standard floating value, which binary128 holds exactly,
    /// or its integer value rounded to nearest.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56; §6.3.1.5
    /// paragraph 1, p. 44; PDF p. 56.
    pub(super) fn binary128_value(&self, info: ExpressionInfo<'tu>) -> Option<Binary128Value> {
        if let Some(value) = info.binary128() {
            return Some(value);
        }
        if let Some(value) = info.floating() {
            return Some(Binary128Value {
                real: binary128_from_carrier(value.real)?,
                imag: binary128_from_carrier(value.imag)?,
            });
        }
        let bits = self.wide.float_bits(info.integer?, crate::ir::Type::F128)?;
        Some(Binary128Value::real(Binary128::from_bits(bits)))
    }

    /// Records `operand`'s arithmetic constant converted to `ty` in `info`
    /// when either type is binary128: as a binary128 value for a binary128
    /// type, and from a binary128 value as a standard floating, integer or
    /// `_Bool` value. A binary128 result that cannot be folded is marked
    /// unfolded.
    /// C99: §6.3.1.2, p. 43; PDF p. 55; §6.3.1.4-§6.3.1.5, pp. 43-44;
    /// PDF pp. 55-56; §6.3.1.7, p. 44; PDF p. 56.
    pub(super) fn convert_binary128(
        &self,
        operand: ExpressionInfo<'tu>,
        ty: TypeId,
        info: &mut ExpressionInfo<'tu>,
    ) {
        let ty = self.types.non_atomic(ty);
        if self.binary128_type(ty) {
            let complex = matches!(
                self.types.nodes[ty.index],
                TypeKind::Scalar(Scalar::ComplexFloat128)
            );
            // A standard NaN converts as `converted_floating` quiets it.
            let mut operand = operand;
            if let Some(value) = operand.floating() {
                operand.set_floating(Some(self.quieted(value)));
            }
            info.set_binary128(self.binary128_value(operand).map(|value| {
                if complex {
                    value
                } else {
                    Binary128Value::real(value.real)
                }
            }));
        } else if let Some(value) = operand.binary128() {
            if self.truth_type(ty) || self.converts_as_bool(ty) {
                info.integer = Some(Integer::int(i128::from(value.truth())).cast(1, false));
            } else if let Some((bits, signed)) = self.integer_type(ty) {
                info.integer = if bits > 128 {
                    match value.real.class() {
                        | crate::binary128::Class::Zero =>
                            Some(self.wide.convert(Integer::int(0), bits, signed)),
                        | crate::binary128::Class::Finite {
                            exponent,
                            significand,
                        } => self.wide.truncated(
                            value.real.is_negative(),
                            significand,
                            exponent,
                            bits,
                            signed,
                        ),
                        | _ => None,
                    }
                } else {
                    value
                        .real
                        .to_integer(signed, bits)
                        .map(|bits_value| Integer::int(bits_value.cast_signed()).cast(bits, signed))
                };
            } else if self.arithmetic(ty) {
                // A real operand's imaginary part is +0, whatever sign
                // negating it gave the folded zero (C99 §6.3.1.7p1).
                let value = if self.complex_type(operand.ty) {
                    value
                } else {
                    Binary128Value::real(value.real)
                };
                let value = Binary128Value {
                    real: self.quieted_binary128(value.real),
                    imag: self.quieted_binary128(value.imag),
                };
                info.set_floating(self.floating_from_binary128(value, ty));
            }
        }
        self.mark_unfolded_binary128(info);
    }

    /// A binary128 signaling NaN about to convert to another format; see
    /// [`quieted_binary128`].
    fn quieted_binary128(&self, value: Binary128) -> Binary128 {
        quieted_binary128(value, gcc_nans(self.context))
    }

    /// Keeps only the value that belongs to a constant's type. An operator
    /// whose operands were converted (a conditional's arms, a usual
    /// arithmetic conversion) may have copied an operand's integer value or
    /// a value of another floating format; the constant's value is the
    /// converted one, rounded as its type rounds, so a floating constant
    /// keeps no integer value and only a binary128 one keeps a binary128
    /// value.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56; §6.3.1.5,
    /// p. 44; PDF p. 56; §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57.
    pub(super) fn constrain_constant(&self, info: &mut ExpressionInfo<'tu>) {
        let ty = self.types.non_atomic(info.ty);
        // Only a decimal type's constant keeps a decimal value.
        if let TypeKind::Decimal(_) = self.types.nodes[ty.index] {
            info.integer = None;
            info.set_floating(None);
            info.set_binary128(None);
            return;
        }
        info.set_decimal(None);
        let TypeKind::Scalar(scalar) = self.types.nodes[ty.index] else {
            return;
        };
        if !scalar.floating() {
            info.set_binary128(None);
        } else if self.binary128_type(ty) {
            info.integer = None;
            info.set_floating(None);
        } else {
            info.integer = None;
            info.set_binary128(None);
        }
    }

    /// Marks a binary128 arithmetic constant whose value was not folded, so
    /// it is not mistaken for a value that needs no evaluation.
    pub(super) fn mark_unfolded_binary128(&self, info: &mut ExpressionInfo<'tu>) {
        if self.binary128_type(info.ty)
            && info.constant == ConstantClass::Arithmetic
            && info.binary128().is_none()
        {
            info.unfolded_binary128 = true;
        }
    }

    /// A binary128 constant converted to the standard real or complex
    /// floating type `ty`, each component rounded once, as `__trunctfdf2`
    /// and its relatives round it (`__trunctfhf2` and `__trunctfbf2` for
    /// the 16-bit types, not through binary32).
    /// C99: §6.3.1.5 paragraph 2, p. 44; PDF p. 56.
    pub(super) fn floating_from_binary128(
        &self,
        value: Binary128Value,
        ty: TypeId,
    ) -> Option<Floating> {
        let TypeKind::Scalar(scalar) = self.types.nodes[self.types.non_atomic(ty).index] else {
            return None;
        };
        let precision = self.floating_precision(scalar)?;
        let half = scalar.real_type().half_format();
        // Narrowing may round; the binary128 library keeps no flags.
        crate::float_parsing::raise_rounded_to_nearest();
        let convert = |component: Binary128| match (half, precision) {
            | (Some(format), _) => Some(LongDouble::from_double(f64::from(
                format.widen(format.round_binary128(component)),
            ))),
            | (_, 1) => Some(LongDouble::from_double(f64::from(component.to_f32()))),
            | (_, 2) => Some(LongDouble::from_double(component.to_f64())),
            | _ => Some(LongDouble::from_x87(component.to_x87())),
        };
        Some(Floating {
            real: convert(value.real)?,
            imag: if scalar.complex() {
                convert(value.imag)?
            } else {
                LongDouble::ZERO
            },
        })
    }

    /// Folds binary128 `+`, `-`, `*` and `/`. `domains` has bit 0 set for a
    /// complex left operand and bit 1 for a complex right one. A mixed real
    /// and complex operation computes only the components the real operand
    /// takes part in (C99 Annex G.5.1); the product and quotient of two
    /// complex values, which libgcc's `__multc3` and `__divtc3` compute with
    /// their own recovery of infinities, stay unfolded.
    /// C99: §6.5.5-§6.5.6, pp. 82-84; PDF pp. 94-96; §G.5.1 paragraphs
    /// 2-3, pp. 474-475; PDF pp. 486-487.
    pub(super) fn binary128_binary(
        op: BinaryOperator,
        left: Binary128Value,
        right: Binary128Value,
        domains: u8,
        source: NanSource,
    ) -> Option<Binary128Value> {
        use BinaryOperator as B;
        let exact = match op {
            | B::Addition => Binary128::add,
            | B::Subtraction => Binary128::sub,
            | B::Multiplication => Binary128::mul,
            | B::Division => Binary128::div,
            | _ => return None,
        };
        // The NaN of `source` for an invalid operation ([`NanSource`]).
        let operation = |a: Binary128, b: Binary128| {
            if source != NanSource::Runtime && a.is_nan() && b.is_nan() {
                // The first NaN, as in GCC's `real.c` and LLVM's `APFloat`.
                return a.quieted();
            }
            let result = exact(a, b);
            if source != NanSource::Runtime && result.is_nan() && !a.is_nan() && !b.is_nan() {
                result.with_sign(false)
            } else {
                result
            }
        };
        // The binary128 library keeps no flags: every operation may raise
        // one, so none folds where the environment is accessible.
        crate::float_parsing::raise_rounded_to_nearest();
        let real = operation(left.real, right.real);
        Some(match (domains, op) {
            | (0, _) => Binary128Value::real(real),
            | (3, B::Addition | B::Subtraction) => Binary128Value {
                real,
                imag: operation(left.imag, right.imag),
            },
            | (1, B::Addition | B::Subtraction) => Binary128Value {
                real,
                imag: left.imag,
            },
            | (2, B::Addition) => Binary128Value {
                real,
                imag: right.imag,
            },
            | (2, B::Subtraction) => Binary128Value {
                real,
                imag: right.imag.negate(),
            },
            | (1, B::Multiplication | B::Division) => Binary128Value {
                real,
                imag: operation(left.imag, right.real),
            },
            | (2, B::Multiplication) => Binary128Value {
                real,
                imag: operation(left.real, right.imag),
            },
            | _ => return None,
        })
    }

    /// Folds binary128 equality and ordering; a NaN operand is unordered,
    /// so only inequality holds.
    /// C99: §F.3 paragraph 1, pp. 445-447; PDF pp. 457-459; §6.5.8
    /// paragraph 6, p. 86; PDF p. 98; §6.5.9 paragraph 3, p. 86; PDF p. 98.
    pub(super) fn binary128_comparison(
        op: BinaryOperator,
        left: Binary128Value,
        right: Binary128Value,
    ) -> Option<Integer> {
        use BinaryOperator as B;
        let comparison = left.real.compare(right.real);
        let imaginary = left.imag.compare(right.imag);
        if (comparison.is_none() || imaginary.is_none()) && !matches!(op, B::Equal | B::NotEqual)
            || [left.real, left.imag, right.real, right.imag]
                .into_iter()
                .any(Binary128::is_signaling)
        {
            crate::float_parsing::raise_exception();
        }
        let equal =
            comparison.is_some_and(Ordering::is_eq) && imaginary.is_some_and(Ordering::is_eq);
        let result = match op {
            | B::Equal => equal,
            | B::NotEqual => !equal,
            | B::LessThan => comparison.is_some_and(Ordering::is_lt),
            | B::LessThanOrEqual => comparison.is_some_and(Ordering::is_le),
            | B::GreaterThan => comparison.is_some_and(Ordering::is_gt),
            | B::GreaterThanOrEqual => comparison.is_some_and(Ordering::is_ge),
            | _ => return None,
        };
        Some(Integer::int(i128::from(result)))
    }
}

impl Analyzer<'_, '_, '_> {
    /// The value of `integer` rounded once to the floating format `ty`, held
    /// exactly in the x87 carrier.
    /// C99: §6.3.1.4 paragraph 2, pp. 43-44; PDF pp. 55-56.
    pub(super) fn integer_value(
        &self,
        integer: Integer,
        ty: crate::ir::Type,
    ) -> Option<LongDouble> {
        use crate::ir::Type;
        let bits = self.wide.float_bits(integer, ty)?;
        if !integer_exact(integer, ty) {
            // In a constant rounding mode (`floating_environment.rs`) an
            // integer of 64 bits rounds to `float` or `double` in it.
            let direction = crate::float_parsing::soft_rounding();
            if direction != crate::float_parsing::SoftRounding::ToNearest
                && matches!(ty, Type::F32 | Type::F64)
                && let Some(value) = directed_integer(integer, ty, direction)
            {
                crate::float_parsing::raise_exception();
                return Some(value);
            }
            crate::float_parsing::raise_rounded_to_nearest();
        }
        let narrow = |bits: u128| u32::try_from(bits).ok();
        Some(match ty {
            | Type::F16 | Type::BF16 => {
                let format = ty.half_format()?;
                LongDouble::from_double(f64::from(format.widen(u16::try_from(bits).ok()?)))
            },
            | Type::F32 => LongDouble::from_double(f64::from(f32::from_bits(narrow(bits)?))),
            | Type::F64 => LongDouble::from_double(f64::from_bits(u64::try_from(bits).ok()?)),
            | _ => LongDouble::from_x87(X87::from_bits(bits)),
        })
    }
}

impl SemanticTranslationUnit<'_> {
    /// The bits of `part`, a part of the folded value of a constant of type
    /// `from`, that an initializer stores in an object of the floating
    /// format `ty`. The value converts as by assignment, so a conversion to
    /// another format quiets a signaling NaN, as
    /// [`Analyzer::converted_floating`] quiets it, and one within the format
    /// keeps it.
    /// C99: §6.7.8 paragraph 11, p. 126; PDF p. 138; §F.3 paragraph 1,
    /// pp. 445-447; PDF pp. 457-459.
    ///
    /// An initializer semantic analysis evaluated in a constant rounding
    /// mode other than to nearest (`expression`, recorded in
    /// [`Context::fenv_initializers`]) converts in that mode; a conversion
    /// to `_Float16` or `__bf16` there that is inexact is refused (`None`).
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
    pub(crate) fn stored_float_bits(
        &self,
        context: &Context<'_>,
        expression: &crate::translation_phases::parsing::syntax::Expression<'_>,
        from: TypeId,
        part: LongDouble,
        ty: crate::ir::Type,
    ) -> Option<u128> {
        let kind = &self.types.nodes[self.types.non_atomic(from).index];
        let part = if carrier_format(kind, &self.types.target) == Some(ty) {
            part
        } else {
            quieted_nan(part, gcc_nans(context))
        };
        let part = match initializer_rounding(context, expression) {
            | Some(direction) if !part.is_nan() => directed_part(part, ty, direction)?,
            | _ => part,
        };
        crate::float_parsing::bits::constant_bits(&part, ty)
    }

    /// The bits of the folded integer `value` that the initializer
    /// `expression` stores in an object of the floating format `ty`
    /// ([`Self::integer_float_bits`]), rounded in the constant rounding
    /// mode it was evaluated in, if any: by the binary128 or x87 rounding
    /// core in that direction; `None` for a `_BitInt` wider than 128 bits,
    /// which is refused rather than rounded to nearest.
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
    pub(crate) fn stored_integer_float_bits(
        &self,
        context: &Context<'_>,
        expression: &crate::translation_phases::parsing::syntax::Expression<'_>,
        value: Integer,
        ty: crate::ir::Type,
    ) -> Option<u128> {
        match initializer_rounding(context, expression) {
            | Some(direction) if ty == crate::ir::Type::F128 && !integer_exact(value, ty) => {
                let (negative, magnitude) = integer_magnitude(value)?;
                let _mode = crate::float_parsing::RoundingScope::install(direction);
                Some(Binary128::from_integer(negative, magnitude).to_bits())
            },
            | Some(direction) if !integer_exact(value, ty) =>
                crate::float_parsing::bits::constant_bits(
                    &directed_integer(value, ty, direction)?,
                    ty,
                ),
            | _ => self.integer_float_bits(value, ty),
        }
    }

    /// The bits of `part`, a part of a folded binary128 constant, that an
    /// initializer stores in an object of the floating format `ty`, as
    /// [`Self::stored_float_bits`] converts a standard one.
    /// C99: §6.7.8 paragraph 11, p. 126; PDF p. 138; §F.3 paragraph 1,
    /// pp. 445-447; PDF pp. 457-459.
    ///
    /// The initializer `expression` converts in the constant rounding mode
    /// it was analysed in, if any ([`Context::fenv_initializers`]): the
    /// binary128 and x87 rounding cores take the installed direction.
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
    pub(crate) fn stored_binary128_bits(
        context: &Context<'_>,
        expression: &crate::translation_phases::parsing::syntax::Expression<'_>,
        part: Binary128,
        ty: crate::ir::Type,
    ) -> Option<u128> {
        let part = if ty == crate::ir::Type::F128 {
            part
        } else {
            quieted_binary128(part, gcc_nans(context))
        };
        let _mode = initializer_rounding(context, expression)
            .map(crate::float_parsing::RoundingScope::install);
        crate::float_parsing::bits::binary128_bits(part, ty)
    }
}

/// Both parts of `value` rounded to binary16 or bfloat16.
/// C99: §6.3.1.5 paragraph 2, p. 44; PDF p. 56; §6.3.1.6, p. 44; PDF p. 56.
/// Whether the integer `integer` converts to the floating format `ty`
/// exactly; see [`crate::float_parsing::bits::integer_is_exact`].
/// The direction the static initializer `expression` was evaluated in, if
/// a `#pragma STDC FENV_ROUND` set one other than to nearest there.
fn initializer_rounding(
    context: &Context<'_>,
    expression: &crate::translation_phases::parsing::syntax::Expression<'_>,
) -> Option<crate::float_parsing::SoftRounding> {
    use crate::{
        float_parsing::SoftRounding,
        translation_phases::pragma_fenv::RoundingDirection,
    };
    Some(
        match *context
            .fenv_initializers
            .get(&std::ptr::from_ref(expression).addr())?
        {
            | RoundingDirection::Downward => SoftRounding::Downward,
            | RoundingDirection::Upward => SoftRounding::Upward,
            | RoundingDirection::TowardZero => SoftRounding::TowardZero,
            | RoundingDirection::Dynamic | RoundingDirection::ToNearest => return None,
        },
    )
}

/// The integer `value`, inexact in the format `ty`, rounded to it in
/// `direction`, through the x87 format; `None` for one wider than 128
/// bits.
fn directed_integer(
    value: Integer,
    ty: crate::ir::Type,
    direction: crate::float_parsing::SoftRounding,
) -> Option<LongDouble> {
    let (negative, magnitude) = integer_magnitude(value)?;
    // Rounded to the x87 format in the same direction first: rounding twice
    // in one direction rounds as once.
    let wide = {
        let _mode = crate::float_parsing::RoundingScope::install(direction);
        X87::from_integer(negative, magnitude)
    };
    directed_part(LongDouble::from_x87(wide), ty, direction)
}

/// The sign and magnitude of a folded integer of at most 128 bits.
fn integer_magnitude(value: Integer) -> Option<(bool, u128)> {
    if value.wide.is_some() {
        return None;
    }
    let negative = value.signed && value.value < 0;
    Some((
        negative,
        if negative {
            value.value.unsigned_abs()
        } else {
            value.value.cast_unsigned()
        },
    ))
}

/// `part` rounded to the format `ty` in `direction` by the software
/// library and the x87 rounding core.
fn directed_part(
    part: LongDouble,
    ty: crate::ir::Type,
    direction: crate::float_parsing::SoftRounding,
) -> Option<LongDouble> {
    use crate::ir::Type;
    let _scope = crate::float_parsing::RoundingScope::install(direction);
    match ty {
        | Type::F32 => Some(part.arithmetic(part, 4, 1)),
        | Type::F64 => Some(part.arithmetic(part, 4, 2)),
        | Type::F16 | Type::BF16 => {
            let format = ty.half_format()?;
            let bits = format.round_x87(part.to_x87());
            Some(LongDouble::from_double(f64::from(format.widen(bits))))
        },
        | _ => Some(part),
    }
}

pub(super) fn integer_exact(integer: Integer, ty: crate::ir::Type) -> bool {
    if integer.wide.is_some() {
        return false;
    }
    let magnitude = if integer.signed && integer.value < 0 {
        integer.value.unsigned_abs()
    } else {
        integer.value.cast_unsigned()
    };
    crate::float_parsing::bits::integer_is_exact(magnitude, ty)
}

fn round_halves(value: Floating, format: HalfFormat) -> Floating {
    Floating {
        real: round_half(value.real, format),
        imag: round_half(value.imag, format),
    }
}

/// `original` when both it and its conversion `rounded` to the same format
/// are NaNs, so that the conversion does not quiet a signaling one;
/// `rounded` otherwise.
fn kept_nan(original: LongDouble, rounded: LongDouble) -> LongDouble {
    let nan = |value: LongDouble| {
        value
            .x87_parts()
            .is_some_and(|(_, exponent, significand)| exponent == 0x7FFF && significand << 1 != 0)
    };
    if nan(original) && nan(rounded) {
        original
    } else {
        rounded
    }
}

/// The IR format a real floating scalar's value has, for those the x87
/// carrier holds exactly; `None` for binary128 and every other type.
fn carrier_type(scalar: Scalar, target: &TargetLayout) -> Option<crate::ir::Type> {
    use crate::ir::Type;
    Some(match scalar.representation() {
        | Scalar::Float16 | Scalar::Fp16 => Type::F16,
        | Scalar::BFloat16 => Type::BF16,
        | Scalar::Float => Type::F32,
        | Scalar::Double => Type::F64,
        | Scalar::LongDouble if target.long_double_is_double() => Type::F64,
        | Scalar::LongDouble => Type::F80,
        | _ => return None,
    })
}

/// The carrier format of a real floating type, or of a complex type's
/// parts, whose node is `kind`; `None` for every other type.
fn carrier_format(kind: &TypeKind<'_>, target: &TargetLayout) -> Option<crate::ir::Type> {
    let &TypeKind::Scalar(scalar) = kind else {
        return None;
    };
    (scalar.floating() && !scalar.complex_integer())
        .then(|| carrier_type(scalar.real_type(), target))
        .flatten()
}

/// Whether NaNs convert as GCC's folding converts them; see
/// [`quieted_nan`].
fn gcc_nans(context: &Context<'_>) -> bool {
    context.configuration.compiler_identity() == crate::configuration::CompilerIdentity::Gcc
}

/// `part` made quiet if it is a signaling NaN, as an IEC 60559 conversion
/// to another format delivers it: Clang's evaluator sets the quiet bit and
/// keeps the payload's leading bits. GCC holds the `__builtin_nans("")`
/// NaN with an empty payload, and only its encoding sets the bit below the
/// quiet bit; so under GCC (`gcc`) that bit alone does not survive
/// (`real_convert` in GCC's `real.cc`).
/// C99: §F.3 paragraph 1, pp. 445-447; PDF pp. 457-459.
fn quieted_nan(part: LongDouble, gcc: bool) -> LongDouble {
    let Some((sign, 0x7FFF, significand)) = part.x87_parts() else {
        return part;
    };
    let payload = significand & ((1 << 62) - 1);
    if significand >> 62 != 0b10 || payload == 0 {
        return part;
    }
    let payload = if gcc && payload == 1 << 61 {
        0
    } else {
        payload
    };
    let bits = u128::from(1 << 63 | 1 << 62 | payload)
        | u128::from(0x7FFF_u16 | if sign { 0x8000 } else { 0 }) << 64;
    LongDouble::from_x87(X87::from_bits(bits))
}

/// A binary128 signaling NaN about to convert to another format, as
/// [`quieted_nan`] has it under GCC (`gcc`): one whose payload is only the
/// bit below the quiet bit becomes the default quiet NaN. The conversion
/// quiets every other one itself.
/// C99: §F.3 paragraph 1, pp. 445-447; PDF pp. 457-459.
fn quieted_binary128(value: Binary128, gcc: bool) -> Binary128 {
    const QUIET: u128 = 1 << 111;
    let bits = value.to_bits();
    if gcc && value.is_signaling() && bits & (QUIET - 1) == QUIET >> 1 {
        Binary128::from_bits(bits & !(QUIET >> 1) | QUIET)
    } else {
        value
    }
}

/// `value` rounded to binary16 or bfloat16, to nearest with ties to even.
/// C99: §6.3.1.5 paragraph 2, p. 44; PDF p. 56.
pub(super) fn round_half(value: LongDouble, format: HalfFormat) -> LongDouble {
    let ty = match format {
        | HalfFormat::Binary16 => crate::ir::Type::F16,
        | HalfFormat::BFloat16 => crate::ir::Type::BF16,
    };
    // A NaN keeps the top of its fraction, its quiet bit included, written
    // into the carrier directly: widening it back through `float` would
    // quiet a signaling one. A fraction the format cannot hold leaves a
    // quiet NaN (C99 §F.3, conversions).
    if let Some((sign, 0x7FFF, significand)) = value.x87_parts()
        && significand << 1 != 0
    {
        let fraction = match format {
            | HalfFormat::Binary16 => 10,
            | HalfFormat::BFloat16 => 7,
        };
        let mut narrowed = significand & !((1_u64 << (63 - fraction)) - 1);
        if narrowed << 1 == 0 {
            narrowed |= 1 << 62;
        }
        if significand & (1 << 62) == 0 {
            crate::float_parsing::raise_exception();
        }
        let bits =
            u128::from(narrowed) | u128::from(0x7FFF_u16 | if sign { 0x8000 } else { 0 }) << 64;
        return LongDouble::from_x87(X87::from_bits(bits));
    }
    let rounded = crate::float_parsing::bits::constant_bits(&value, ty)
        .and_then(|bits| u16::try_from(bits).ok())
        .map_or(value, |bits| {
            LongDouble::from_double(f64::from(format.widen(bits)))
        });
    // A conversion that changes the value raises "inexact" (Annex F.3).
    if rounded.compare(value) != 0 {
        crate::float_parsing::raise_rounded_to_nearest();
    }
    rounded
}

fn binary128_from_carrier(value: LongDouble) -> Option<Binary128> {
    let (negative, exponent, significand) = value.x87_parts()?;
    let bits =
        u128::from(significand) | u128::from(exponent | if negative { 0x8000 } else { 0 }) << 64;
    Some(Binary128::from_x87(X87::from_bits(bits)))
}

/// A folded binary128 real or complex constant (GNU extension: GCC manual,
/// "Additional Floating Types"). A real value has a zero imaginary part.
/// C99: §6.2.5 paragraph 13, p. 34; PDF p. 46.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Binary128Value {
    pub(crate) real: Binary128,
    pub(crate) imag: Binary128,
}

impl Binary128Value {
    /// The two components' little-endian bytes, real first.
    pub(super) fn to_bytes(self) -> [u8; 32] {
        let mut bytes = [0; 32];
        bytes[..16].copy_from_slice(&self.real.to_bits().to_le_bytes());
        bytes[16..].copy_from_slice(&self.imag.to_bits().to_le_bytes());
        bytes
    }

    pub(super) fn from_bytes(bytes: [u8; 32]) -> Self {
        let component = |range: std::ops::Range<usize>| {
            let mut part = [0; 16];
            part.copy_from_slice(&bytes[range]);
            Binary128::from_bits(u128::from_le_bytes(part))
        };
        Self {
            real: component(0..16),
            imag: component(16..32),
        }
    }

    pub(crate) const fn real(value: Binary128) -> Self {
        Self {
            real: value,
            imag: Binary128::zero(false),
        }
    }

    /// Tests whether a value differs from zero; a NaN does.
    /// C99: §6.3.1.2 paragraph 1, p. 43; PDF p. 55.
    pub(super) const fn truth(self) -> bool {
        !self.real.is_zero() || !self.imag.is_zero()
    }

    /// The additive inverse of both components.
    /// C99: §6.5.3.3 paragraph 3, p. 79; PDF p. 91.
    pub(super) const fn negate(self) -> Self {
        Self {
            real: self.real.negate(),
            imag: self.imag.negate(),
        }
    }
}

/// Target real/imaginary constant components; each operation rounds to the
/// result's real component precision. C99: §6.2.5p13, p. 34; PDF p. 46.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Floating {
    pub(crate) real: LongDouble,
    pub(crate) imag: LongDouble,
}

impl Floating {
    /// Tests whether a complex value differs from zero.
    /// C99: §6.3.1.2 paragraph 1, p. 43; PDF p. 55.
    pub(super) fn truth(self) -> bool {
        !self.real.is_zero() || !self.imag.is_zero()
    }

    pub(super) fn real(value: LongDouble) -> Self {
        Self {
            real: value,
            imag: LongDouble::ZERO,
        }
    }
}

/// `result` as the compiler's arithmetic gives it: a NaN that an invalid
/// operation made from `operands`, none of them a NaN, is the positive quiet
/// NaN GCC's `real.c` and LLVM's `APFloat` give, where the hardware sets
/// its sign bit ([`NanSource`]). A NaN operand passes through with its sign,
/// as in both.
fn compiler_nan(result: LongDouble, operands: &[LongDouble]) -> LongDouble {
    if result.is_nan() && !operands.iter().any(|operand| operand.is_nan()) {
        result.with_sign(false)
    } else {
        result
    }
}
