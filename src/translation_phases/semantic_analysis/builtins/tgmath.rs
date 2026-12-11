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
//! positions decide the type `u` of the call by the usual arithmetic
//! conversions, an integer argument standing for `_Float32x` when an
//! argument has a `_FloatNx` type, else for `_Decimal64` when the functions
//! are all decimal or an argument is, else for `double`; any complex
//! argument makes `u` complex. The call is to the function whose `t` is
//! `u`; failing that, when every function has one real floating result
//! type (a TS 18661 function that rounds to a narrower type, such as
//! `f32addf64`), to the first whose `t` has a format with at least the
//! range and precision of `u`'s.
//!
//! For `__builtin_tgmath (sinf, sin, sinl, x)` with a `float x`, `u` is
//! `float` and the call is `sinf (x)`; with an `int x` it is `sin (x)`. A
//! builtin among the functions is called as a direct call of it would be,
//! so the call folds and lowers as that one does.
//!
//! GNU extension: GCC manual, "Other Builtins" (`__builtin_tgmath`);
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>; GCC's
//! `c_parser_postfix_expression` (`RID_BUILTIN_TGMATH`) words the errors.
//! The rules are C99's for `<tgmath.h>`, §7.22 paragraphs 2-3, pp. 335-336;
//! PDF pp. 347-348, with C23's decimal ones, §7.27 paragraphs 3-5,
//! pp. 368-369; PDF pp. 381-382 (N3220).

use crate::{
    decimal_float::DecimalFormat,
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
            UnaryOperator,
        },
        semantic_analysis::{
            Analyzer,
            ExpressionInfo,
            Scalar,
            TypeId,
            TypeKind,
        },
    },
    util::{
        arena_list::ArenaList,
        bump::ArenaVec,
    },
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
/// functions, as GCC's `tgmath_parm_kind` says: not at all, as each
/// function's real type, or, where some function has a complex type in the
/// position, as each function's `t` itself.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Position {
    Fixed,
    Real,
    Complex,
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Types `__builtin_tgmath (functions..., arguments...)` as the call of
    /// the function it selects, whose arguments convert to its parameters
    /// as a prototyped call's do, and a builtin's as a direct call of it;
    /// [`Self::retain_call`] retains that call. An invalid use is GCC's
    /// error.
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
        let function = self.builtin_named(args[selected]).unwrap_or(args[selected]);
        self.resolved.select_tgmath(expression, function, count);
        // A builtin types, checks and folds its operands as when called.
        let designator = self.selected_designator(function);
        if self.builtin_named(function).is_some() {
            let list = ArenaList::copy_from_slice(self.types.tu, arguments);
            if let Some(info) = self.common_builtin_call(expression, function, list) {
                return info;
            }
        }
        let TypeKind::Function {
            result, parameters, ..
        } = self.types.nodes[functions[selected].index]
        else {
            return unknown;
        };
        for (&argument, &parameter) in arguments.iter().zip(parameters) {
            _ = self.common_argument(argument, parameter.unqualified());
        }
        let mut info = Self::expression_result(expression, result.unqualified());
        self.fold_absolute_value(&mut info, designator, arguments);
        info
    }

    /// Each function's floating type `t` and how each position (the
    /// result, then the parameters) varies with it, or `None` once GCC's
    /// error about the functions is reported. The checks and their order
    /// are GCC's: the positions that vary, each function against the first
    /// one; then `t`, each function's type in the first parameter that
    /// varies as the most varying position does; then every varying
    /// position against `t`.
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
        let complex_type = |this: &Self, ty: TypeId| matches!(this.types.nodes[ty.index], TypeKind::Scalar(scalar) if scalar.complex());
        let mut varies = ArenaVec::with_capacity_in(positions, self.scratch);
        let mut complex = ArenaVec::with_capacity_in(positions, self.scratch);
        for position in 0..positions {
            varies.push(false);
            complex.push(complex_type(self, at(self, 0, position)));
        }
        for function in 1..count {
            for position in 0..positions {
                let first = at(self, 0, position);
                let ty = at(self, function, position);
                complex[position] |= complex_type(self, ty);
                if ty == first {
                    continue;
                }
                varies[position] = true;
                for (culprit, checked) in [(0, first), (function, ty)] {
                    if self.generic_type(checked).is_some() {
                        continue;
                    }
                    let text = if position == 0 {
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "invalid type-generic return type for argument {} of \
                             '__builtin_tgmath'",
                            culprit + 1
                        )
                    } else {
                        crate::diagnostics::format_in!(
                            self.scratch,
                            "invalid type-generic type for argument {position} of argument {} of \
                             '__builtin_tgmath'",
                            culprit + 1
                        )
                    };
                    self.compiler_refusal(text, args[culprit].source_vectors);
                    return None;
                }
            }
        }
        let mut kinds = ArenaVec::with_capacity_in(positions, self.scratch);
        kinds.extend(
            (0..positions).map(|position| match (varies[position], complex[position]) {
                | (false, _) => Position::Fixed,
                | (true, false) => Position::Real,
                | (true, true) => Position::Complex,
            }),
        );
        let most = kinds.iter().copied().max().unwrap_or(Position::Fixed);
        if most == Position::Fixed {
            self.compiler_refusal(
                "function arguments of '__builtin_tgmath' all have the same type",
                expression.source_vectors,
            );
            return None;
        }
        // The parameter that gives each function's `t`.
        let Some(parameter) = (1..positions).find(|&position| kinds[position] == most) else {
            self.compiler_refusal(
                "function arguments of '__builtin_tgmath' lack type-generic parameter",
                expression.source_vectors,
            );
            return None;
        };
        let mut generic = ArenaVec::with_capacity_in(count, self.scratch);
        for function in 0..count {
            let ty = self.generic_type(at(self, function, parameter))?;
            if generic.contains(&ty) {
                let text = crate::diagnostics::format_in!(
                    self.scratch,
                    "duplicate type-generic parameter type for function argument {} of \
                     '__builtin_tgmath'",
                    function + 1
                );
                self.compiler_refusal(text, args[function].source_vectors);
                return None;
            }
            generic.push(ty);
        }
        // A varying position is each function's `t`, or its real type.
        for function in 0..count {
            for position in 0..positions {
                let expected = match kinds[position] {
                    | Position::Fixed => continue,
                    | Position::Real => generic[function].real(),
                    | Position::Complex => generic[function],
                };
                if self.generic_type(at(self, function, position)) == Some(expected) {
                    continue;
                }
                let text = if position == 0 {
                    crate::diagnostics::format_in!(
                        self.scratch,
                        "bad return type for function argument {} of '__builtin_tgmath'",
                        function + 1
                    )
                } else {
                    crate::diagnostics::format_in!(
                        self.scratch,
                        "bad type for argument {position} of function argument {} of \
                         '__builtin_tgmath'",
                        function + 1
                    )
                };
                self.compiler_refusal(text, args[function].source_vectors);
                return None;
            }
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
            // A builtin may be named here, as in a call; GCC's error about
            // the function is the only one.
            self.resolved.note_tgmath_function(argument);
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
        let mut floating_nx = false;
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
                    floating_nx |=
                        matches!(scalar.real_type(), Scalar::Float32x | Scalar::Float64x);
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
        // conversions, an integer (or a complex integer's real part)
        // standing for `_Float32x` beside a `_FloatNx` argument, else for
        // `_Decimal64` among decimal functions or arguments, else for
        // `double`: GCC calls the `_Float32x` function for a `_Float32x`
        // and an `int` argument (`builtin-tgmath-3.c`), where C23 §7.27
        // paragraph 7 would regard the `int` as `double`, which the usual
        // arithmetic conversions choose.
        let integer = if floating_nx {
            Generic::Binary(Scalar::Float32x)
        } else if decimal {
            Generic::Decimal(DecimalFormat::Decimal64)
        } else {
            Generic::Binary(Scalar::Double)
        };
        let long_double_class = self.types.target.long_double_class();
        let mut real: Option<Generic> = None;
        for (index, &ty) in types.iter().enumerate() {
            if kinds[index + 1] == Position::Fixed {
                continue;
            }
            let ty = match self.types.nodes[ty.index] {
                | TypeKind::Decimal(format) => Generic::Decimal(format),
                | TypeKind::Scalar(scalar) if scalar.floating() =>
                    Generic::Binary(scalar.real_type()),
                | _ => integer,
            };
            real = Some(real.map_or(ty, |known| wider(known, ty, long_double_class)));
        }
        let real = real?;
        let selected = match real {
            | Generic::Binary(scalar) if complex => Generic::Binary(scalar.complex_type()),
            | real => real,
        };
        // The function of the selected type; else a narrowing function's
        // first whose format holds every value of the selected one.
        let found = generic.iter().position(|&ty| ty == selected).or_else(|| {
            narrowing
                .then(|| {
                    generic.iter().position(|&ty| {
                        ty.complex() == complex && holds(ty.real(), real, long_double_class)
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

    /// The builtin's designator `function` names, within parentheses and
    /// an `&`, as GCC takes `&__builtin_fabsd32` for the builtin.
    fn builtin_named(&self, mut function: &'tu Expression<'tu>) -> Option<&'tu Expression<'tu>> {
        let mut address = false;
        loop {
            function = match function.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } if !address => {
                    address = true;
                    operand_expression
                },
                | _ => break,
            };
        }
        self.expression_info(self.selected_designator(function))
            .binding
            .is_some_and(|binding| self.bindings[binding].origin.is_intrinsic())
            .then_some(function)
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

/// Whether the format of the real type `wide` has at least the range and
/// precision of `narrow`'s, as GCC compares their `real_format`s: the same
/// radix, at least the precision and the greatest exponent, and at most
/// the least exponent of a subnormal.
fn holds(wide: Generic, narrow: Generic, long_double_class: u8) -> bool {
    match (wide, narrow) {
        | (Generic::Binary(wide), Generic::Binary(narrow)) => {
            let (wide, narrow) = (
                binary_format(wide, long_double_class),
                binary_format(narrow, long_double_class),
            );
            narrow.0 <= wide.0 && narrow.1 <= wide.1 && narrow.2 - narrow.0 >= wide.2 - wide.0
        },
        // Each wider decimal format holds the narrower ones.
        | (Generic::Decimal(wide), Generic::Decimal(narrow)) =>
            wide.precision() >= narrow.precision(),
        | _ => false,
    }
}

/// The precision, greatest and least exponent of a real binary type's
/// format, as GCC's `real_format` gives them (a value is below
/// `2^emax` and normal from `2^(emin - 1)`).
/// C99: §5.2.4.2.2 paragraphs 8-9, pp. 24-25; PDF pp. 36-37.
const fn binary_format(scalar: Scalar, long_double_class: u8) -> (i32, i32, i32) {
    let (precision, max) = match scalar.real_type().representation() {
        | Scalar::Float16 | Scalar::Fp16 => (11, 16),
        | Scalar::BFloat16 => (8, 128),
        | Scalar::Float => (24, 128),
        | Scalar::LongDouble if long_double_class == 3 => (64, 16384),
        | Scalar::LongDouble if long_double_class == 4 => (113, 16384),
        | Scalar::Float128 => (113, 16384),
        | _ => (53, 1024),
    };
    (precision, max, 3 - max)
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
