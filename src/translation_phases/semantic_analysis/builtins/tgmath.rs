//! GCC's `__builtin_tgmath (f1, f2, ..., a1, a2, ...)`: a call of the one
//! function among `f1, f2, ...` that `<tgmath.h>`'s rules select for the
//! arguments `a1, a2, ...`, each evaluated once.
//!
//! The functions are prototyped and not variadic, with as many parameters
//! as the first one has, which says where the arguments begin. Each is the
//! function of one floating type `t`, real, complex or decimal, and a
//! different one for each: in a parameter position (or the result) whose
//! type varies between the functions, every function has `t` there, or
//! every one the real type corresponding to its `t`. The arguments in those
//! positions decide the type `u` of the call as the usual arithmetic
//! conversions would, an integer argument standing for `double`, or for
//! `_Decimal64` when the functions are all decimal or an argument is, and
//! any complex argument making `u` complex. The call is to the function
//! whose `t` is `u`; failing that, when every function has one floating
//! result type (a TS 18661 function that rounds to a narrower type, such as
//! `f32addf64`), to the first whose `t` holds every value of `u`.
//!
//! For `__builtin_tgmath (sinf, sin, sinl, x)` with a `float x`, `u` is
//! `float` and the call is `sinf (x)`; with an `int x` it is `sin (x)`.
//!
//! GNU extension: GCC manual, "Other Builtins" (`__builtin_tgmath`);
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>. The rules are
//! C99's for `<tgmath.h>`, §7.22 paragraphs 2-3, pp. 335-336; PDF
//! pp. 347-348, with C23's decimal ones, §7.27 paragraphs 3-5, pp. 368-369;
//! PDF pp. 381-382 (N3220).

use crate::{
    decimal_float::DecimalFormat,
    translation_phases::{
        parsing::syntax::Expression,
        semantic_analysis::{
            Analyzer,
            ExpressionInfo,
            Scalar,
            TypeId,
            TypeKind,
        },
    },
    util::bump::ArenaVec,
};

/// The floating type a function of `__builtin_tgmath` is the function of,
/// or the type its arguments select.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Generic {
    /// A standard, interchange or extended floating type, real or complex.
    Binary(Scalar),
    Decimal(DecimalFormat),
}

impl Generic {
    const fn complex(self) -> bool {
        matches!(self, Self::Binary(scalar) if scalar.complex())
    }

    const fn real(self) -> Self {
        match self {
            | Self::Binary(scalar) => Self::Binary(scalar.real_type()),
            | decimal => decimal,
        }
    }
}

/// How a position (the result, or a parameter) varies between the
/// functions: not at all, as each function's `t`, or as its real type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Fixed,
    Generic,
    Real,
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Types `__builtin_tgmath (functions..., arguments...)` as the call of
    /// the function it selects, whose arguments convert to its parameters
    /// as a prototyped call's do; [`Self::retain_call`] retains that call.
    /// An invalid use is GCC's error.
    pub(in crate::translation_phases::semantic_analysis) fn tgmath_builtin(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
    ) -> ExpressionInfo<'tu> {
        let unknown = Self::expression_result(expression, self.types.unknown());
        if args
            .iter()
            .any(|&argument| self.types.unanalyzed(self.expression_info(argument).ty))
        {
            return unknown;
        }
        let Some((count, functions)) = self.tgmath_functions(expression, args) else {
            return unknown;
        };
        let arguments = &args[count..];
        let Some((generic, kinds)) = self.tgmath_types(expression, args, functions) else {
            return unknown;
        };
        // A fixed real floating result makes the functions those that round
        // to a narrower type, which may take a wider argument.
        let narrowing = kinds[0] == Position::Fixed
            && self
                .generic_type(self.tgmath_position(functions, 0, 0))
                .is_some_and(|ty| !ty.complex());
        let Some(selected) =
            self.tgmath_selection(expression, &generic, &kinds, arguments, narrowing)
        else {
            return unknown;
        };
        // The selected function's value, and its call's arguments.
        let function_type = functions[selected];
        let TypeKind::Function {
            result, parameters, ..
        } = self.types.nodes[function_type.index]
        else {
            return unknown;
        };
        for (&argument, &parameter) in arguments.iter().zip(parameters) {
            _ = self.common_argument(argument, parameter.unqualified());
        }
        self.resolved
            .select_tgmath(expression, args[selected], count);
        Self::expression_result(expression, result.unqualified())
    }

    /// Each function's floating type `t` and how each position (the
    /// result, then the parameters) varies with it, or `None` once GCC's
    /// error about the functions is reported.
    fn tgmath_types(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
        functions: &[TypeId],
    ) -> Option<(ArenaVec<'s, Generic>, ArenaVec<'s, Position>)> {
        let count = functions.len();
        let positions = args.len() - count + 1;
        let at = |this: &Self, function: usize, position: usize| {
            this.tgmath_position(functions, function, position)
        };
        let mut generic = ArenaVec::with_capacity_in(count, self.scratch);
        generic.resize(count, None);
        let mut kinds = ArenaVec::with_capacity_in(positions, self.scratch);
        kinds.resize(positions, Position::Fixed);
        // The parameters first, then the result: a function's `t` is its
        // type at the first parameter that varies, or a complex type in any
        // position that varies, as GCC identifies it.
        for position in (1..positions).chain([0]) {
            let first = at(self, 0, position);
            if (1..count).all(|function| at(self, function, position) == first) {
                continue;
            }
            kinds[position] = Position::Generic;
            for (function, slot) in generic.iter_mut().enumerate() {
                let Some(ty) = self.generic_type(at(self, function, position)) else {
                    let text = if position == 0 {
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "invalid type-generic return type for argument {} of \
                             '__builtin_tgmath'",
                            function + 1
                        )
                    } else {
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "invalid type-generic type for argument {} of '__builtin_tgmath'",
                            function + 1
                        )
                    };
                    self.compiler_refusal(text, args[function].source_vectors);
                    return None;
                };
                if slot.is_none_or(|known: Generic| ty.complex() && !known.complex()) {
                    *slot = Some(ty);
                }
            }
        }
        if kinds.iter().all(|&kind| kind == Position::Fixed) {
            self.compiler_refusal(
                "function arguments of '__builtin_tgmath' all have the same type",
                expression.source_vectors,
            );
            return None;
        }
        let mut known = ArenaVec::with_capacity_in(count, self.scratch);
        for ty in generic {
            let Some(ty) = ty else {
                return None;
            };
            known.push(ty);
        }
        let generic = known;
        for function in 1..count {
            if generic[..function].contains(&generic[function]) {
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "duplicate type-generic parameter type for function argument {} of \
                     '__builtin_tgmath'",
                    function + 1
                );
                self.compiler_refusal(text, args[function].source_vectors);
                return None;
            }
        }
        // A varying position is each function's `t`, or each one's real
        // type where some function's `t` is complex and that position not.
        for position in 0..positions {
            if kinds[position] == Position::Fixed {
                continue;
            }
            let real = (0..count).any(|function| {
                self.generic_type(at(self, function, position)) != Some(generic[function])
            });
            kinds[position] = if real {
                Position::Real
            } else {
                Position::Generic
            };
            for function in 0..count {
                let expected = if real {
                    generic[function].real()
                } else {
                    generic[function]
                };
                if self.generic_type(at(self, function, position)) != Some(expected) {
                    let text = if position == 0 {
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "bad return type for function argument {} of '__builtin_tgmath'",
                            function + 1
                        )
                    } else {
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "bad type for argument {} of function argument {} of \
                             '__builtin_tgmath'",
                            position,
                            function + 1
                        )
                    };
                    self.compiler_refusal(text, args[function].source_vectors);
                    return None;
                }
            }
        }
        // Some parameter must be each function's `t` itself.
        if !kinds[1..].contains(&Position::Generic) {
            self.compiler_refusal(
                "function arguments of '__builtin_tgmath' lack type-generic parameter",
                expression.source_vectors,
            );
            return None;
        }
        Some((generic, kinds))
    }

    /// The type of `function` at `position`, unqualified: its result at 0,
    /// else its parameter `position - 1`.
    fn tgmath_position(&self, functions: &[TypeId], function: usize, position: usize) -> TypeId {
        match self.types.nodes[functions[function].index] {
            | TypeKind::Function { result, .. } if position == 0 => result.unqualified(),
            | TypeKind::Function { parameters, .. } => parameters[position - 1].unqualified(),
            | _ => self.types.unknown(),
        }
    }

    /// The number of functions and their types: the leading arguments, as
    /// many as there are arguments past the first function's parameters.
    fn tgmath_functions(
        &mut self,
        expression: &'tu Expression<'tu>,
        args: &[&'tu Expression<'tu>],
    ) -> Option<(usize, &'tu [TypeId])> {
        let mut parameters = None;
        let mut functions = ArenaVec::new_in(self.types.tu);
        for (index, &argument) in args.iter().enumerate() {
            if parameters.is_some_and(|parameters| args.len() - index <= parameters) {
                break;
            }
            let ty = self.converted(self.expression_info(argument));
            let function = match self.types.nodes[self.types.non_atomic(ty).index] {
                | TypeKind::Pointer(target) => Some(target),
                | _ => None,
            }
            .filter(|&target| matches!(self.types.nodes[target.index], TypeKind::Function { .. }));
            let refusal = |this: &mut Self, what: &str| {
                let text = crate::diagnostics::format_in!(
                    this.scratch,
                    "argument {} of '__builtin_tgmath' {what}",
                    index + 1
                );
                this.compiler_refusal(text, argument.source_vectors);
            };
            let Some(function) = function else {
                refusal(self, "is not a function pointer");
                return None;
            };
            let TypeKind::Function {
                parameters: list,
                prototype,
                variadic,
                ..
            } = self.types.nodes[function.index]
            else {
                return None;
            };
            if !prototype {
                refusal(self, "is unprototyped");
                return None;
            }
            if variadic {
                refusal(self, "has variable arguments");
                return None;
            }
            if list.is_empty() {
                refusal(self, "has no arguments");
                return None;
            }
            match parameters {
                | None => parameters = Some(list.len()),
                | Some(count) if count != list.len() => {
                    refusal(self, "has wrong number of arguments");
                    return None;
                },
                | Some(_) => {},
            }
            functions.push(function);
        }
        let parameters = parameters.unwrap_or(0);
        if functions.len() < 2 || args.len() != functions.len() + parameters {
            self.compiler_refusal(
                "too few arguments to '__builtin_tgmath'",
                expression.source_vectors,
            );
            return None;
        }
        Some((functions.len(), functions.leak()))
    }

    /// The index of the function the arguments select, or `None` once GCC's
    /// error is reported.
    fn tgmath_selection(
        &mut self,
        expression: &'tu Expression<'tu>,
        generic: &[Generic],
        kinds: &[Position],
        arguments: &[&'tu Expression<'tu>],
        narrowing: bool,
    ) -> Option<usize> {
        let all_complex = generic.iter().all(|ty| ty.complex());
        let all_decimal = generic.iter().all(|ty| matches!(ty, Generic::Decimal(_)));
        let all_binary = generic.iter().all(|ty| matches!(ty, Generic::Binary(_)));
        let (mut complex, mut binary, mut decimal) = (all_complex, all_binary, all_decimal);
        let mut types = ArenaVec::with_capacity_in(arguments.len(), self.scratch);
        for (index, &argument) in arguments.iter().enumerate() {
            let (ty, _) = self.value_conversion(self.expression_info(argument));
            let ty = self.types.non_atomic(ty);
            types.push(ty);
            if kinds[index + 1] == Position::Fixed {
                continue;
            }
            let refusal = |this: &mut Self, text: &str| {
                this.compiler_refusal(text, argument.source_vectors);
            };
            let number = index + 1;
            match self.types.nodes[ty.index] {
                | TypeKind::Decimal(_) => {
                    if all_binary {
                        let text = crate::diagnostics::format_in!(
                            self.scratch,
                            "decimal floating-point argument {number} to {}-only type-generic \
                             function",
                            if all_complex { "complex" } else { "binary" }
                        );
                        refusal(self, text);
                        return None;
                    } else if complex {
                        refusal(
                            self,
                            "both complex and decimal floating-point arguments to type-generic \
                             function",
                        );
                        return None;
                    } else if binary {
                        refusal(
                            self,
                            "both binary and decimal floating-point arguments to type-generic \
                             function",
                        );
                        return None;
                    }
                    decimal = true;
                },
                | TypeKind::Scalar(scalar) if scalar.floating() => {
                    if all_decimal {
                        let text = crate::diagnostics::format_in!(
                            self.scratch,
                            "{} argument {number} to decimal-only type-generic function",
                            if scalar.complex() {
                                "complex"
                            } else {
                                "binary"
                            }
                        );
                        refusal(self, text);
                        return None;
                    } else if decimal {
                        refusal(
                            self,
                            if scalar.complex() {
                                "both complex and decimal floating-point arguments to type-generic \
                                 function"
                            } else {
                                "both binary and decimal floating-point arguments to type-generic \
                                 function"
                            },
                        );
                        return None;
                    }
                    binary = true;
                    complex |= scalar.complex();
                },
                | TypeKind::Scalar(scalar) if scalar.complex_integer() => {
                    if all_decimal {
                        let text = crate::diagnostics::format_in!(
                            self.scratch,
                            "complex argument {number} to decimal-only type-generic function"
                        );
                        refusal(self, text);
                        return None;
                    } else if decimal {
                        refusal(
                            self,
                            "both complex and decimal floating-point arguments to type-generic \
                             function",
                        );
                        return None;
                    }
                    complex = true;
                },
                | _ if self.integer_type(ty).is_some() => {},
                | _ => {
                    let text = crate::diagnostics::format_in!(
                        self.scratch,
                        "invalid type of argument {number} of type-generic function"
                    );
                    refusal(self, text);
                    return None;
                },
            }
        }
        // The real type the arguments select, by the usual arithmetic
        // conversions. An integer stands for `double`, or `_Decimal64`
        // among decimal arguments, but yields to a floating argument of the
        // same precision: GCC calls the `_Float32x` function for a
        // `_Float32x` and an `int` argument (`builtin-tgmath-3.c`), where
        // C23 §7.27 paragraph 7 would regard the `int` as `double` and the
        // usual arithmetic conversions choose `double`.
        let long_double_class = self.types.target.long_double_class();
        let mut real: Option<Generic> = None;
        let mut integer = false;
        for (index, &ty) in types.iter().enumerate() {
            if kinds[index + 1] == Position::Fixed {
                continue;
            }
            let ty = match self.types.nodes[ty.index] {
                | TypeKind::Decimal(format) => Generic::Decimal(format),
                | TypeKind::Scalar(scalar) if scalar.floating() =>
                    Generic::Binary(scalar.real_type()),
                | _ => {
                    integer = true;
                    continue;
                },
            };
            real = Some(match real {
                | None => ty,
                | Some(known) => wider(known, ty, long_double_class),
            });
        }
        let substitute = if decimal {
            Generic::Decimal(DecimalFormat::Decimal64)
        } else {
            Generic::Binary(Scalar::Double)
        };
        let real = match real {
            | None if integer => substitute,
            | None => return None,
            | Some(real)
                if integer
                    && precision(substitute, long_double_class)
                        > precision(real, long_double_class) =>
                substitute,
            | Some(real) => real,
        };
        let selected = match real {
            | Generic::Binary(scalar) if complex => Generic::Binary(scalar.complex_type()),
            | real => real,
        };
        let found = generic.iter().position(|&ty| ty == selected).or_else(|| {
            narrowing
                .then(|| {
                    generic.iter().position(|&ty| {
                        ty.complex() == complex
                            && matches!(ty, Generic::Decimal(_))
                                == matches!(real, Generic::Decimal(_))
                            && wider(ty.real(), real, long_double_class) == ty.real()
                    })
                })
                .flatten()
        });
        if found.is_none() {
            self.compiler_refusal(
                "no matching function for type-generic call",
                expression.source_vectors,
            );
        }
        found
    }

    /// The floating type `ty` is, if it is one `__builtin_tgmath` takes.
    fn generic_type(&self, ty: TypeId) -> Option<Generic> {
        match self.types.nodes[ty.index] {
            | TypeKind::Decimal(format) => Some(Generic::Decimal(format)),
            | TypeKind::Scalar(scalar) if scalar.floating() => Some(Generic::Binary(scalar)),
            | _ => None,
        }
    }
}

/// The precision class of a real type: its decimal precision, or its
/// binary floating rank without the preference among types of one format.
fn precision(ty: Generic, long_double_class: u8) -> u32 {
    match ty {
        | Generic::Binary(scalar) => u32::from(scalar.floating_rank(long_double_class) / 4),
        | Generic::Decimal(format) => format.precision(),
    }
}

/// The common real type of two real types of one kind under the usual
/// arithmetic conversions: the greater floating rank, or the greater
/// decimal precision.
/// C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57. C23: §6.3.1.8
/// paragraph 1, pp. 48-49; PDF pp. 61-62.
fn wider(a: Generic, b: Generic, long_double_class: u8) -> Generic {
    match (a, b) {
        | (Generic::Binary(x), Generic::Binary(y)) =>
            if y.floating_rank(long_double_class) > x.floating_rank(long_double_class) {
                b
            } else {
                a
            },
        | (Generic::Decimal(x), Generic::Decimal(y)) =>
            if y.precision() > x.precision() {
                b
            } else {
                a
            },
        // Mixed kinds were refused; the decimal one wins as in C23.
        | (Generic::Decimal(_), _) => a,
        | (_, Generic::Decimal(_)) => b,
    }
}
