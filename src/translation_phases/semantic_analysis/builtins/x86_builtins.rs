//! Checks of x86 builtin immediates and of Clang's operand-overloaded vector
//! builtins. Signatures and immediate limits come from the generated
//! `src/builtins/x86.rs` registry shard, whose generator independently
//! compiles every signature on four targets; an overload is identified by
//! its descriptor's [`VectorOverload`] rule.
//! Extensions: GCC x86 Built-in Functions and Clang Language Extensions.
//!
//! These extensions are checked during translation phase 7. Operand types and
//! constant requirements are validated here; backend instructions are not
//! emitted. C99: §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22;
//! §6.5.2.2, pp. 71-72; PDF pp. 83-84 (extended function calls).

use crate::{
    builtins::{
        ConstantConstraint,
        TypeRule,
        VectorOverload,
        gcc_immediate,
    },
    configuration::{
        CompilerIdentity,
        RuleSet,
    },
    translation_phases::{
        parsing::{
            declaration_syntax::TypeQualifiers,
            syntax::Expression,
        },
        semantic_analysis::{
            Analyzer,
            Floating,
            SemanticErrorKind,
            expressions::ExpressionInfo,
            functions::{
                EnclosingOperands,
                PendingImmediate,
            },
            types::{
                Scalar,
                TypeId,
                TypeKind,
            },
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Checks constant immediate arguments after prototype argument conversion.
    /// GNU extension: GCC manual, "x86 Built-in Functions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/x86-Built-in-Functions.html>
    /// C99: §6.5.2.2 paragraph 7, p. 72; PDF p. 84.
    pub(in crate::translation_phases::semantic_analysis) fn x86_immediates(
        &mut self,
        function: ExpressionInfo<'tu>,
        args: super::ArenaList<'tu, &'tu Expression<'tu>>,
    ) {
        let Some(descriptor) = function
            .binding
            .and_then(|binding| self.bindings[binding].origin.descriptor())
        else {
            return;
        };
        if descriptor.type_rule != TypeRule::X86Signature {
            return;
        }
        // C99 §6.5.2.2p7, p. 72; PDF p. 84: prototype arguments convert
        // to parameter types before GNU intrinsic immediate constraints apply.
        let TypeKind::Function { parameters, .. } = self.types.nodes[function.ty.index] else {
            return;
        };
        let identity = self.context.configuration.compiler_identity();
        for (index, rule) in descriptor.arguments.iter().enumerate() {
            let ConstantConstraint::Immediate(low, high, mask) = rule.constraint else {
                continue;
            };
            // GCC checks its own limits, with its own words, on the value
            // its `int` parameter receives (`x86_gcc_immediates.rs`).
            let gcc = if identity == CompilerIdentity::Gcc {
                gcc_immediate(descriptor.id, index)
            } else {
                None
            };
            let (low, high, mask) =
                gcc.map_or((low, high, mask), |(low, high, mask, _)| (low, high, mask));
            if let Some(&arg) = args.get(index) {
                let info = self.expression_info(arg);
                if self.types.unanalyzed(info.ty) {
                    continue;
                }
                let value = info
                    .integer
                    .filter(|_| info.ice)
                    .and_then(|value| {
                        let (bits, signed) = if gcc.is_some() {
                            (32, true)
                        } else {
                            self.integer_type(*parameters.get(index)?)?
                        };
                        self.wide.convert(value, bits, signed).to_i128()
                    })
                    .or_else(|| gcc.and_then(|_| self.gcc_floating_argument(info, arg)));
                if !value.is_some_and(|v| {
                    v >= i128::from(low)
                        && v <= i128::from(high)
                        && (mask == 0 || (v < 16 && (mask & (1 << v)) != 0))
                }) {
                    if let Some((.., message)) = gcc {
                        self.error(
                            SemanticErrorKind::GccImmediate(message),
                            arg.source_vectors,
                            None,
                            None,
                        );
                        continue;
                    }
                    // Clang's `-Wargument-outside-range` is an error by
                    // default, which `-w` silences; a scale outside its
                    // set stays an error.
                    if let Some(value) = value.and_then(|value| i64::try_from(value).ok())
                        && mask == 0
                        && identity.rules() == RuleSet::Clang
                    {
                        self.error(
                            SemanticErrorKind::ImmediateOutOfRange { value, low, high },
                            arg.source_vectors,
                            None,
                            None,
                        );
                        continue;
                    }
                    // Clang's words for a gather's scale.
                    let kind = if mask == SCALES && identity.rules() == RuleSet::Clang {
                        SemanticErrorKind::ScaleImmediate
                    } else {
                        super::registry::diagnostic(rule.diagnostic)
                    };
                    self.error(kind, arg.source_vectors, None, None);
                }
            }
        }
    }

    /// `__bcc_builtin_ia32_immediate(value, clang, gcc)`, which bcc's
    /// AVX-512 headers call in an unevaluated `sizeof` for an intrinsic's
    /// immediate: `value` checked by the rule of the compiler the identity
    /// follows, as its builtin checks the immediate the intrinsic passes on.
    /// `clang` is 0 for no check, `n` for `[0, 2^n - 1]` (5 for `[0, 31]`),
    /// `10 + n` for that range of an `unsigned` parameter, 100 for a scale
    /// and 101 for an embedded rounding operand (4, or 8 to 11); `gcc` is
    /// 0, 1000 for a scale, 1001 for a rounding operand, or `100 *
    /// position + 10 * named + n`: `[0, 2^n - 1]`, whose message names a
    /// `named`-bit immediate in the last (`position` 0) or next to last
    /// argument.
    /// The codes come from probing Clang 23 and GCC 14 (`gcc -O0`, the
    /// macro forms) on each intrinsic (`scripts/generate_avx512_headers.py`).
    /// A range code plus 200 says that the header uses an out-of-range value
    /// as Clang's instruction does (its low eight bits, as measured), so
    /// bcc may compile it wherever Clang does; without it the range error
    /// holds wherever bcc's code might run, even where Clang's graph does
    /// not look (the bound of a variable-length array in a type name).
    /// In an operand the program never evaluates around the intrinsic
    /// (`sizeof(_mm512_shuffle_epi32(a, 300))`, `_Alignof`, `_Generic`'s
    /// controlling operand), GCC checks nothing, as it checks an immediate
    /// only when it expands the builtin, and Clang keeps its errors for a
    /// scale or a rounding operand but drops its range check, a warning it
    /// gives only where the code runs (`-Wargument-outside-range`,
    /// `DiagRuntimeBehavior`). Whether a `sizeof` or `typeof` operand is
    /// evaluated follows from its type, known once it is analyzed, so such
    /// a check waits for it ([`Self::operand_evaluated`]).
    /// GNU extension: GCC manual, "x86 Built-in Functions"; Clang extension:
    /// Clang Language Extensions, "Builtin Functions".
    pub(in crate::translation_phases::semantic_analysis) fn x86_immediate_rules(
        &mut self,
        e: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
    ) -> ExpressionInfo<'tu> {
        let result = Self::expression_result(e, self.types.scalar(Scalar::Int));
        let &[value, clang, gcc_rule] = args else {
            self.error(
                SemanticErrorKind::InvalidArgumentCount,
                e.source_vectors,
                None,
                None,
            );
            return result;
        };
        let code = |this: &Self, arg: &'tu Expression<'tu>| {
            let info = this.expression_info(arg);
            info.integer
                .filter(|_| info.ice)
                .and_then(|v| this.wide.convert(v, 32, true).to_i128())
        };
        let (Some(clang), Some(gcc_rule)) = (code(self, clang), code(self, gcc_rule)) else {
            return result;
        };
        let (clang, exact) = if clang >= 200 {
            (clang - 200, true)
        } else {
            (clang, false)
        };
        let info = self.expression_info(value);
        if self.types.unanalyzed(info.ty) {
            return result;
        }
        let constant = |this: &Self, signed: bool| {
            info.integer
                .filter(|_| info.ice)
                .and_then(|v| this.wide.convert(v, 32, signed).to_i128())
        };
        let scale = |v: i128| matches!(v, 1 | 2 | 4 | 8);
        let rounding = |v: i128| matches!(v, 4 | 8..=11);
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        // Whether the check waits for the operands around it: every one of
        // GCC's, which it makes when it expands the builtin, and Clang's
        // range check, which it gives only where the code runs; Clang's
        // scale and rounding checks hold everywhere.
        let (kind, deferred) = if gcc {
            let Some(v) = constant(self, true) else {
                return result;
            };
            let kind = match gcc_rule {
                | 0 => None,
                | 1000 => (!scale(v)).then_some(SemanticErrorKind::GccImmediate(
                    "the last argument must be scale 1, 2, 4, 8",
                )),
                | 1001 => (!rounding(v)).then_some(SemanticErrorKind::GccImmediate(
                    "incorrect rounding operand",
                )),
                | rule => {
                    let bits = rule % 10;
                    (!(0..1 << bits).contains(&v)).then(|| {
                        SemanticErrorKind::GccImmediate(gcc_immediate_words(
                            rule / 100,
                            rule / 10 % 10,
                        ))
                    })
                },
            };
            (kind, true)
        } else {
            let Some(v) = constant(self, clang <= 10) else {
                return result;
            };
            match clang {
                | 0 => (None, false),
                | 100 => (
                    (!scale(v)).then_some(SemanticErrorKind::ScaleImmediate),
                    false,
                ),
                | 101 => (
                    (!rounding(v)).then_some(SemanticErrorKind::RoundingImmediate),
                    false,
                ),
                | rule => {
                    let high = (1 << (rule % 10)) - 1;
                    let kind = (!(0..=high).contains(&v)).then(|| {
                        SemanticErrorKind::ImmediateOutOfRange {
                            value: i64::try_from(v).unwrap_or(i64::MAX),
                            low:   0,
                            high:  i32::try_from(high).unwrap_or(i32::MAX),
                        }
                    });
                    (kind, true)
                },
            }
        };
        let Some(kind) = kind else {
            return result;
        };
        let operands = if deferred {
            self.operands_beyond_innermost_sizeof()
        } else {
            EnclosingOperands::Evaluated
        };
        match operands {
            // GCC expands no builtin in code it folds away: what no level
            // expands, at once; when it optimizes, what code generation's
            // fold leaves out, which reads `const` objects as GCC's does
            // then; else the code around the check is judged at the end of
            // the function by GCC's rule without optimization, which reads
            // no object (`Held::Gcc`).
            | EnclosingOperands::Evaluated
                if gcc
                    && (self.gcc_never_expands() || self.gcc_optimizes() && self.folded_away()) => {
            },
            | EnclosingOperands::Evaluated
                if gcc && let Some(anchor) = self.innermost_sizeof() =>
                self.error_where_gcc_expands(anchor, kind, value.source_vectors),
            // Clang's range check is a `DiagRuntimeBehavior` warning, given
            // only where its control-flow graph reaches the code; it takes
            // an operand that a selection drops, and a
            // `__builtin_constant_p` operand, for reached. Where its graph
            // does not look, only a header that uses the value as Clang's
            // instruction does may let the code through.
            | EnclosingOperands::Evaluated
                if deferred
                    && !gcc
                    && !self.clang_reports_unreached()
                    && let Some(anchor) = self.innermost_sizeof() =>
                if exact {
                    self.warn_if_reachable(
                        anchor,
                        crate::configuration::DiagnosticGroup::ArgumentOutsideRange,
                        kind,
                        value.source_vectors,
                        None,
                    );
                } else {
                    self.warn_unless_unreachable(
                        anchor,
                        crate::configuration::DiagnosticGroup::ArgumentOutsideRange,
                        kind,
                        value.source_vectors,
                    );
                },
            | EnclosingOperands::Evaluated => self.error(kind, value.source_vectors, None, None),
            | EnclosingOperands::Unevaluated => {},
            // A type name Clang analyzes as unevaluated may still be
            // evaluated, as a variable-length array's bound: only an exact
            // header lets it through.
            | EnclosingOperands::Pending { sizeof, context } =>
                self.functions.pending_immediates.push(PendingImmediate {
                    kind,
                    source: value.source_vectors,
                    highlights: self.highlights,
                    sizeof,
                    context,
                    clang: !gcc && exact,
                }),
        }
        result
    }

    /// The `int` GCC's parameter receives from the floating constant
    /// argument `arg`, with GCC's `-Woverflow` where the conversion changes
    /// a value outside `int`, NaN folding to 0 and an infinity saturating.
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55, leaves such a value
    /// undefined; GCC folds it.
    fn gcc_floating_argument(
        &mut self,
        info: ExpressionInfo<'tu>,
        arg: &'tu Expression<'tu>,
    ) -> Option<i128> {
        let (value, changed) = gcc_floating_conversion(info.floating()?)?;
        if changed {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "overflow in conversion from `{}` to `int` changes value to {value}",
                self.conversion_spelling(info.ty),
            );
            let text = self.context.string_cache.intern(text);
            self.group_diagnostic(
                crate::configuration::DiagnosticGroup::Overflow,
                SemanticErrorKind::FloatOverflow(text),
                arg.source_vectors,
                None,
                None,
            );
        }
        Some(value)
    }

    /// Clang overloads these builtins by their operands; they cannot be given
    /// a single C prototype. Retain the checked operand-dependent result.
    /// Clang extension: Clang Language Extensions, "Builtin Functions".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#builtin-functions>
    pub(in crate::translation_phases::semantic_analysis) fn vector_overload(
        &mut self,
        e: &'tu Expression<'tu>,
        callee: super::Identifier,
        operation: VectorOverload,
        args: super::ArenaList<'tu, &'tu Expression<'tu>>,
    ) -> ExpressionInfo<'tu> {
        use VectorOverload as O;
        let arity = operation.arity();
        let integer = matches!(operation, O::AddSat | O::SubSat);
        let floating = matches!(operation, O::Sqrt | O::Fma);
        let load = operation == O::NontemporalLoad;
        let store = operation == O::NontemporalStore;
        let absolute = operation == O::Abs;
        let min_max = matches!(operation, O::Min | O::Max);
        self.report_extension(
            crate::configuration::Feature::VectorBuiltins,
            "vector builtin",
            callee.source_vectors,
        );
        // GNU overload constraints cannot add errors for already failed
        // operands.
        if args
            .iter()
            .any(|&arg| self.types.unanalyzed(self.expression_info(arg).ty))
        {
            return Self::expression_result(e, self.types.unknown());
        }
        let input = args.first().map(|&arg| self.expression_info(arg));
        if args.len() == arity
            && let Some(input) = input
        {
            let mut ty = self.converted(input);
            if load {
                if let TypeKind::Pointer(element) = self.types.nodes[ty.index]
                    && self.nontemporal_element(element)
                {
                    return Self::expression_result(e, element.unqualified());
                }
            } else if store {
                let pointer = self.expression_info(args[1]);
                let pointer = self.converted(pointer);
                if let TypeKind::Pointer(to) = self.types.nodes[pointer.index]
                    && self.nontemporal_element(to)
                    && !to.qualifiers.contains(TypeQualifiers::CONST)
                    && self.assignment_compatible(to, input)
                {
                    ty = self.types.scalar(Scalar::Void);
                    return Self::expression_result(e, ty);
                }
            } else {
                // Each operand is a value, converted as the first is (C99
                // §6.3.2.1p2), so lowering loads every lvalue operand.
                let mut same = true;
                for &arg in &args[1..] {
                    let operand = self.expression_info(arg);
                    same &= self.converted(operand).unqualified() == ty.unqualified();
                }
                let element = self.vector(ty).map_or(ty, |v| v.0);
                let valid = (self.integer_type(element).is_some()
                    || matches!(
                        self.types.nodes[element.index],
                        TypeKind::Scalar(Scalar::Float | Scalar::Double | Scalar::LongDouble)
                    ))
                    // Clang's GNU min/max overloads exclude C99 §6.2.5p2 _Bool.
                    && (!min_max || !matches!(self.types.nodes[element.index], TypeKind::Scalar(Scalar::Bool)))
                    && (!absolute || self.integer_type(element).is_none_or(|(_, signed)| signed))
                    && (!integer || self.integer_type(element).is_some())
                    && (!floating
                        || matches!(
                            self.types.nodes[element.index],
                            TypeKind::Scalar(Scalar::Float | Scalar::Double | Scalar::LongDouble)
                        ))
                    && same;
                if valid {
                    return Self::expression_result(e, ty.unqualified());
                }
            }
        }
        self.error(
            SemanticErrorKind::InvalidVectorBuiltin,
            e.source_vectors,
            None,
            None,
        );
        Self::expression_result(e, self.types.unknown())
    }

    /// Checks scalar element eligibility for non-temporal load and store
    /// builtins.
    /// Clang extension: Clang Language Extensions, "Non-temporal load/store
    /// builtins".
    /// <https://clang.llvm.org/docs/LanguageExtensions.html#non-temporal-load-store-builtins>
    fn nontemporal_element(&self, ty: TypeId) -> bool {
        let element = self.vector(ty).map_or(ty, |v| v.0);
        self.integer_type(element).is_some()
            || matches!(
                self.types.nodes[element.index],
                TypeKind::Pointer(_)
                    | TypeKind::Scalar(Scalar::Float | Scalar::Double | Scalar::LongDouble)
            )
    }
}

/// GCC's words for an immediate outside `n` bits: in the last argument
/// (`position` 0) or the next to last, naming a `bits`-bit immediate.
const fn gcc_immediate_words(position: i128, bits: i128) -> &'static str {
    match (position, bits) {
        | (0, 1) => "the last argument must be a 1-bit immediate",
        | (0, 2) => "the last argument must be a 2-bit immediate",
        | (0, 3) => "the last argument must be a 3-bit immediate",
        | (0, 4) => "the last argument must be a 4-bit immediate",
        | (0, 5) => "the last argument must be a 5-bit immediate",
        | (1, _) => "the next to last argument must be an 8-bit immediate",
        | _ => "the last argument must be an 8-bit immediate",
    }
}

/// The scales a gather or scatter takes, as an immediate's bit mask.
const SCALES: u16 = 1 << 1 | 1 << 2 | 1 << 4 | 1 << 8;

/// The `int` GCC's parameter receives from the floating constant `value`
/// where an x86 builtin wants an immediate, which Clang refuses: truncated
/// toward zero, and a value outside `int` saturated, as GCC folds the
/// conversion (with `-Woverflow`). `None` for a NaN or an infinity.
/// GNU extension: GCC manual, "x86 Built-in Functions".
/// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55; §6.5.2.2 paragraph 7,
/// p. 72; PDF p. 84.
pub(crate) fn gcc_floating_immediate(value: Floating) -> Option<i128> {
    gcc_floating_conversion(value).map(|(value, _)| value)
}

/// [`gcc_floating_immediate`]'s value, and whether the conversion changed
/// a value outside `int`, NaN (which GCC folds to 0) or an infinity (which
/// saturates) among them, as GCC's `-Woverflow` reports.
fn gcc_floating_conversion(value: Floating) -> Option<(i128, bool)> {
    let (negative, exponent, mantissa) = value.real.x87_parts()?;
    if exponent == 0x7FFF {
        // An infinity has an integer bit and nothing else.
        let nan = mantissa & !(1 << 63) != 0;
        let saturated = if nan {
            0
        } else if negative {
            i128::from(i32::MIN)
        } else {
            i128::from(i32::MAX)
        };
        return Some((saturated, true));
    }
    // The x87 significand holds its integer bit: value = m * 2^(e - 16383 -
    // 63).
    let shift = i32::from(exponent) - 16383 - 63;
    let magnitude = if mantissa == 0 || shift <= -64 {
        0
    } else if shift < 0 {
        i128::from(mantissa >> -shift)
    } else {
        // At least 2^63, which no `int` holds.
        i128::from(i64::MAX)
    };
    let value = if negative { -magnitude } else { magnitude };
    let clamped = value.clamp(i128::from(i32::MIN), i128::from(i32::MAX));
    Some((clamped, clamped != value))
}
