//! Comparison rules of `combine`: what two comparisons of one operand pair
//! decide together, and what one comparison decides from its operand's
//! definition.
//!
//! A comparison of `x` with `y` asks which of the mutually exclusive
//! relations holds between them: less, equal or greater, and for floating
//! operands also unordered (one of them is a NaN). Each condition is the set
//! of relations it accepts ([`Relations`]), so the conjunction of two
//! conditions on one pair is the intersection of their sets and the
//! disjunction the union:
//!
//! ```text
//! x < y && x > y      {lt} & {gt} = {}            false
//! x <= y || y < x     {lt, eq} | {gt} = all       true
//! x <= y && x != y    {lt, eq} & {lt, gt} = {lt}  x < y
//! x == y && x != y    {eq} & {lt, gt, un} = {}    false   (floating)
//! x < y || x >= y     {lt} | {gt, eq}             fcmp ord x, y
//! ```
//!
//! The floating sets need no case for NaN or signed zero: a NaN operand is
//! the relation `un`, which the ordered conditions leave out and the
//! unordered ones include, and both comparisons see the same two operands,
//! for which -0 and +0 are equal in each. `x < y || x >= y` is therefore
//! not `true` but `fcmp ord`, false for a NaN.
//!
//! **Poison.** A comparison is poison exactly when an operand is. The two
//! comparisons of a pair share their operands, so `select a, b, false` is
//! poison exactly when either operand is, as the single comparison that
//! replaces it is; a constant refines it.
//!
//! **Floating exceptions.** A floating rule removes comparisons, and with
//! them the invalid exception an ordered comparison raises for a NaN. The
//! IR does not model the exception flags (as LLVM's default floating
//! environment does not), except in a module that keeps them
//! (`-fsignaling-nans`), where no floating rule applies.
//!
//! C99: §6.5.8 paragraph 6, p. 86; PDF p. 98 and §6.5.9 paragraph 3, p. 86;
//! PDF p. 98 (each comparison yields 1 if the relation holds and 0 if not);
//! §7.12.14 paragraph 1, p. 240; PDF p. 252 (exactly one of less, greater,
//! equal and unordered holds between two floating values, and a relational
//! operator may raise the invalid exception for a NaN); §F.8.3, p. 453; PDF
//! p. 465 (the relational rewrites IEC 60559 forbids: `x != x` is not false,
//! and the sense of a relational operator is kept for unordered operands);
//! §7.12.7.2 paragraph 2, p. 228; PDF p. 240 and §F.9.4.2, p. 460; PDF
//! p. 472 (`fabs` returns the absolute value, so it is never less than zero,
//! and `fabs (-0)` is +0).

use super::{
    Rewrite,
    constant_operand,
    definition,
    swapped,
};
use crate::{
    configuration::LibraryBuiltins,
    ir::{
        Entity,
        FloatCC,
        FuncId,
        InstData,
        IntCC,
        Module,
        Opcode,
        Type,
        Value,
        ValueDef,
    },
    optimizer::draft::{
        Constant,
        Draft,
    },
};

/// What the comparison rules read besides the draft.
#[derive(Clone, Copy)]
pub(super) struct Facts<'m, 'ir> {
    pub(super) module: &'m Module<'ir>,
    /// The function being combined, whose body the module does not hold
    /// while it is.
    pub(super) func:   FuncId,
    /// How many times each value was used when the pass began
    /// (`Draft::use_counts`).
    pub(super) uses:   &'m [u32],
}

impl Facts<'_, '_> {
    /// Whether the floating rules apply: not where the floating
    /// environment is observable (`Module::floating_environment_access`),
    /// since each rule removes or replaces a comparison and with it the
    /// invalid exception it raises for a NaN. An ordered comparison raises
    /// it for a quiet NaN too and `isless` and its kin only for a signaling
    /// one, but the IR's `fcmp` does not say which the source wrote, so no
    /// rule is kept for the quiet ones.
    /// C99: §7.12.14 paragraph 1, p. 240; PDF p. 252; §F.8.3, p. 464;
    /// PDF p. 476.
    pub(super) const fn floats(&self) -> bool {
        !self.module.floating_environment_access()
    }

    /// Whether `value` has at most one use. A value the pass added has no
    /// count: the only one that is not a constant is a range check's
    /// offset, which its comparison alone uses. Rewrites change the counts
    /// as they go, so this is a heuristic, which no rewrite's soundness
    /// rests on.
    fn single_use(&self, value: Value) -> bool {
        self.uses.get(value.index()).is_none_or(|&count| count <= 1)
    }
}

/// `a and b` (`both`) or `a or b` of two comparisons of one operand pair:
/// the comparison that accepts the intersection or union of their
/// relations, or a constant when that is none or all of them.
pub(super) fn relation_pair(
    draft: &Draft<'_, '_>,
    facts: Facts<'_, '_>,
    a: Value,
    b: Value,
    both: bool,
) -> Option<Rewrite> {
    let join = |first: Relations, second: Relations| {
        if both {
            first.0 & second.0
        } else {
            first.0 | second.0
        }
    };
    match (definition(draft, a)?, definition(draft, b)?) {
        | (
            InstData::IntCompare {
                cond: first,
                ty,
                args: [x, y],
            },
            InstData::IntCompare {
                cond: second,
                ty: second_ty,
                args: [left, right],
            },
        ) if ty == second_ty && ty.is_int() => {
            let (first, first_order) = Relations::of_int(first);
            let (second, second_order) = Relations::of_int(second);
            let second = if same_integer(draft, x, left) && same_integer(draft, y, right) {
                second
            } else if same_integer(draft, x, right) && same_integer(draft, y, left) {
                second.swapped()
            } else {
                return None;
            };
            // `eq` and `ne` mean the same in both orders; two ordering
            // conditions must agree on theirs.
            let order = match (first_order, second_order) {
                | (None, order) | (order, None) => order,
                | (Some(first), Some(second)) if first == second => Some(first),
                | _ => return None,
            };
            Some(match Relations(join(first, second)).int_condition(order) {
                | Decided::Constant(value) => Rewrite::Constant(u128::from(value)),
                | Decided::Condition(cond) => Rewrite::Inst(InstData::IntCompare {
                    cond,
                    ty,
                    args: [x, y],
                }),
            })
        },
        | (
            InstData::FloatCompare {
                cond: first,
                flags,
                ty,
                args: [x, y],
            },
            InstData::FloatCompare {
                cond: second,
                flags: second_flags,
                ty: second_ty,
                args: [left, right],
            },
        ) if ty == second_ty && facts.floats() => {
            let same = |one: Value, other: Value| draft.resolve(one) == draft.resolve(other);
            let (first, second) = (Relations::of_float(first), Relations::of_float(second));
            let second = if same(x, left) && same(y, right) {
                second
            } else if same(x, right) && same(y, left) {
                second.swapped()
            } else {
                return None;
            };
            Some(match Relations(join(first, second)).float_condition() {
                | Decided::Constant(value) => Rewrite::Constant(u128::from(value)),
                // Both comparisons ran, so the one that replaces them
                // signals if either did.
                | Decided::Condition(cond) => Rewrite::Inst(InstData::FloatCompare {
                    cond,
                    flags: flags | second_flags,
                    ty,
                    args: [x, y],
                }),
            })
        },
        | _ => None,
    }
}

/// An integer comparison with a constant that its operand's definition
/// simplifies: a zero extension ([`narrow_extended`]), an addition or
/// subtraction of a constant under `eq` or `ne` that the comparison alone
/// uses, or a bound at the end of
/// the type's range ([`limit`]).
pub(super) fn integer(
    draft: &Draft<'_, '_>,
    facts: Facts<'_, '_>,
    cond: IntCC,
    ty: Type,
    a: Value,
    b: Value,
) -> Option<Rewrite> {
    if !ty.is_int() || ty == Type::I1 {
        return None;
    }
    let (subject, constant, cond) = match (draft.constant(a), draft.constant(b)) {
        | (None, Some(Constant::Int(_, bits))) => (draft.resolve(a), bits, cond),
        | (Some(Constant::Int(_, bits)), None) => (draft.resolve(b), bits, swapped(cond)),
        | _ => return None,
    };
    let mask = ty.mask();
    match definition(draft, subject) {
        // The extension is in `0..=from.mask()`, so the comparison is one
        // of the narrow operand or is decided.
        | Some(InstData::Unary {
            opcode: Opcode::Zext,
            arg,
            ..
        }) => {
            let narrow = draft.resolve(arg);
            let from = draft.value_type(narrow);
            if from == Type::I1 || !from.is_int() || from.bits() >= ty.bits() {
                return None;
            }
            return Some(match narrow_extended(cond, from, ty, constant) {
                | Narrowed::Constant(value) => Rewrite::Constant(u128::from(value)),
                | Narrowed::Compare(cond, bits) => Rewrite::CompareConstant {
                    cond,
                    value: narrow,
                    bits,
                },
            });
        },
        // `x + c1 == c2` is `x == c2 - c1` in wrapping arithmetic, where
        // adding a constant is a bijection. With `nsw` or `nuw` the sum is
        // poison where it wraps, which the rewritten comparison refines.
        // Only where the comparison is the sum's one use, as in LLVM's
        // `InstCombine`: otherwise both `x` and the sum stay live, and a
        // loop that tests its incremented counter (`j++; if (j == 2)`)
        // keeps the old counter in a register beside the new one.
        | Some(InstData::Binary {
            opcode: opcode @ (Opcode::Iadd | Opcode::Isub),
            ty: inner_ty,
            args: [x, c],
            ..
        }) if matches!(cond, IntCC::Eq | IntCC::Ne)
            && inner_ty == ty
            && facts.single_use(subject) =>
        {
            let (x, c) = if opcode == Opcode::Iadd {
                constant_operand(draft, x, c)?
            } else {
                match (draft.constant(x), draft.constant(c)) {
                    | (None, Some(Constant::Int(_, bits))) => (draft.resolve(x), bits),
                    | _ => return None,
                }
            };
            let bits = if opcode == Opcode::Iadd {
                constant.wrapping_sub(c)
            } else {
                constant.wrapping_add(c)
            };
            return Some(Rewrite::CompareConstant {
                cond,
                value: x,
                bits: bits & mask,
            });
        },
        | _ => {},
    }
    // `i128` bounds do not fit the arithmetic below.
    if ty == Type::I128 {
        return None;
    }
    Some(match limit(cond, ty, constant)? {
        | Narrowed::Constant(value) => Rewrite::Constant(u128::from(value)),
        | Narrowed::Compare(cond, bits) => Rewrite::CompareConstant {
            cond,
            value: subject,
            bits,
        },
    })
}

/// A comparison with a constant, in a type possibly narrower than the
/// original's, or its value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(
    variant_size_differences,
    reason = "The value is a pair of words at most and lives on the stack."
)]
pub(in crate::optimizer) enum Narrowed {
    Constant(bool),
    Compare(IntCC, u128),
}

/// `icmp cond (zext x), constant`, where `x` has type `from` and the
/// extension type `to`, as a comparison of `x`.
///
/// The extension `z` satisfies `0 <= z <= from.mask()` in both orders of
/// `to`, since `to` is wider. A constant above that range, or negative in a
/// signed condition, decides the comparison; any other constant fits `from`
/// and compares in its unsigned order.
pub(in crate::optimizer) fn narrow_extended(
    cond: IntCC,
    from: Type,
    to: Type,
    constant: u128,
) -> Narrowed {
    let constant = constant & to.mask();
    let negative = constant >> (to.bits() - 1) != 0;
    let (cond, below) = match cond {
        | IntCC::Eq | IntCC::Ne | IntCC::Ult | IntCC::Ule | IntCC::Ugt | IntCC::Uge =>
            (cond, false),
        | IntCC::Slt => (IntCC::Ult, negative),
        | IntCC::Sle => (IntCC::Ule, negative),
        | IntCC::Sgt => (IntCC::Ugt, negative),
        | IntCC::Sge => (IntCC::Uge, negative),
    };
    if below {
        // Every extension is greater than a negative constant.
        return Narrowed::Constant(matches!(cond, IntCC::Ugt | IntCC::Uge));
    }
    if constant > from.mask() {
        // Every extension is less than the constant.
        return Narrowed::Constant(matches!(cond, IntCC::Ne | IntCC::Ult | IntCC::Ule));
    }
    Narrowed::Compare(cond, constant)
}

/// `icmp cond x, constant` by an ordering condition whose accepted values
/// are all of the type's, none, one, or all but one: a constant, `eq` or
/// `ne`. `None` for any other bound, and for `eq` and `ne`.
pub(in crate::optimizer) fn limit(cond: IntCC, ty: Type, constant: u128) -> Option<Narrowed> {
    let mask = ty.mask();
    let (min, max) = match cond {
        | IntCC::Eq | IntCC::Ne => return None,
        | IntCC::Slt | IntCC::Sle | IntCC::Sgt | IntCC::Sge => (1 << (ty.bits() - 1), mask >> 1),
        | IntCC::Ult | IntCC::Ule | IntCC::Ugt | IntCC::Uge => (0, mask),
    };
    // The accepted values as an inclusive interval of the order.
    let (low, high) = match cond {
        | IntCC::Sge | IntCC::Uge => (constant, max),
        | IntCC::Sle | IntCC::Ule => (min, constant),
        | IntCC::Sgt | IntCC::Ugt if constant == max => return Some(Narrowed::Constant(false)),
        | IntCC::Sgt | IntCC::Ugt => ((constant + 1) & mask, max),
        | IntCC::Slt | IntCC::Ult if constant == min => return Some(Narrowed::Constant(false)),
        | _ => (min, constant.wrapping_sub(1) & mask),
    };
    let above = |bits: u128| (bits + 1) & mask;
    let below = |bits: u128| bits.wrapping_sub(1) & mask;
    if low == min && high == max {
        Some(Narrowed::Constant(true))
    } else if low == high {
        Some(Narrowed::Compare(IntCC::Eq, low))
    } else if high == max && low == above(min) {
        Some(Narrowed::Compare(IntCC::Ne, min))
    } else if low == min && high == below(max) {
        Some(Narrowed::Compare(IntCC::Ne, max))
    } else {
        None
    }
}

/// A floating comparison that an operand's definition decides: a NaN
/// constant, which is unordered with everything, an infinity, which nothing
/// lies beyond, or the result of `fabs` compared with zero, which is never
/// less.
pub(super) fn float(
    draft: &Draft<'_, '_>,
    facts: Facts<'_, '_>,
    compare: InstData,
) -> Option<Rewrite> {
    let InstData::FloatCompare {
        cond,
        flags,
        ty,
        args: [a, b],
    } = compare
    else {
        return None;
    };
    if !facts.floats() {
        return None;
    }
    let accepted = Relations::of_float(cond);
    let (left, right) = (float_constant(draft, a), float_constant(draft, b));
    if left.is_some_and(is_nan) || right.is_some_and(is_nan) {
        // The only relation a NaN has. A poison other operand makes the
        // comparison poison, which the constant refines.
        return Some(Rewrite::Constant(u128::from(
            accepted.0 & Relations::UNORDERED != 0,
        )));
    }
    if let (Some(left), Some(right)) = (left, right)
        && let Some(relation) = constant_relation(left, right)
    {
        return Some(Rewrite::Constant(u128::from(accepted.0 & relation != 0)));
    }
    if let Some(rewrite) = beyond_infinity(draft, compare, cond, flags, ty, [a, b]) {
        return Some(rewrite);
    }
    // `fabs (x)` against zero of either sign: less is impossible, so the
    // condition decides if it accepts nothing else, or everything else.
    let accepted = if right.is_some_and(is_zero) && is_absolute_value(draft, facts, a) {
        accepted
    } else if left.is_some_and(is_zero) && is_absolute_value(draft, facts, b) {
        accepted.swapped()
    } else {
        return None;
    };
    let possible = Relations::ALL_FLOAT & !Relations::LESS;
    match accepted.0 & possible {
        | 0 => Some(Rewrite::Constant(0)),
        | bits if bits == possible => Some(Rewrite::Constant(1)),
        | _ => None,
    }
}

/// A comparison of `x` with an infinity of its type. No value is greater
/// than +Inf or less than -Inf, so `x` has three relations with +Inf (less,
/// equal, unordered) and three with -Inf. A condition that accepts none of
/// them is false and one that accepts all of them true, for every `x`, a NaN
/// included: `x > +Inf` and `x < -Inf` are false, `!(x > +Inf)` true. One
/// that accepts the two ordered ones is `fcmp ord x, x` (`x <= +Inf`,
/// `x >= -Inf`), and one that accepts only the unordered one `fcmp uno x,
/// x` (`!(x <= +Inf)`): those keep the comparison's flags, since a
/// comparison of `x` with itself raises the invalid exception for exactly
/// the NaNs a comparison of `x` with an infinity raises it for, signaling
/// or quiet.
///
/// A constant removes the comparison and with it the exception a signaling
/// one raises for a NaN `x`, so it is taken only where the comparison may
/// be removed from a path (`Draft::raises_where_moved`): a quiet comparison,
/// or a signaling one under `-fno-trapping-math` or `-ffinite-math-only`.
/// With traps kept, `x > __builtin_inf ()` stays and raises "invalid" for a
/// NaN as GCC's `torture/inf-compare-*` tests expect.
/// C99: §F.3 paragraph 1, p. 446; PDF p. 458 (the relational operators are
/// IEC 60559's comparisons, which order every number below +Inf and above
/// -Inf); §7.12.14 paragraph 1, p. 240; PDF p. 252.
fn beyond_infinity(
    draft: &Draft<'_, '_>,
    compare: InstData,
    cond: FloatCC,
    flags: crate::ir::InstFlags,
    ty: Type,
    [a, b]: [Value; 2],
) -> Option<Rewrite> {
    let infinity = |value| float_constant(draft, value).and_then(infinity_sign);
    let (x, positive, accepted) = if let Some(positive) = infinity(b) {
        (a, positive, Relations::of_float(cond))
    } else {
        (b, infinity(a)?, Relations::of_float(cond).swapped())
    };
    let beyond = if positive {
        Relations::GREATER
    } else {
        Relations::LESS
    };
    let possible = Relations::ALL_FLOAT & !beyond;
    let removable = !draft.raises_where_moved(&compare);
    let itself = |cond| {
        Some(Rewrite::Inst(InstData::FloatCompare {
            cond,
            flags,
            ty,
            args: [x, x],
        }))
    };
    match accepted.0 & possible {
        | 0 if removable => Some(Rewrite::Constant(0)),
        | bits if bits == possible && removable => Some(Rewrite::Constant(1)),
        | bits if bits == possible & !Relations::UNORDERED => itself(FloatCC::Ord),
        | Relations::UNORDERED => itself(FloatCC::Uno),
        | _ => None,
    }
}

/// Whether the constant is +Inf (`true`) or -Inf (`false`), if it is an
/// infinity: an all-ones exponent with a zero significand.
fn infinity_sign((ty, bits): (Type, u128)) -> Option<bool> {
    let (exponent, significand) = interchange_format(ty)?;
    let exponent_mask = (1_u128 << exponent) - 1;
    ((bits >> significand) & exponent_mask == exponent_mask
        && bits & ((1_u128 << significand) - 1) == 0)
        .then_some(bits >> (exponent + significand) & 1 == 0)
}

/// The inverse of a floating condition: the one that accepts exactly the
/// relations `cond` rejects, NaN operands included (`olt` and `uge`).
pub(in crate::optimizer) fn inverse_float(cond: FloatCC) -> FloatCC {
    // No condition accepts none or all of the relations, so the complement
    // of one is always a condition.
    match Relations(Relations::ALL_FLOAT & !Relations::of_float(cond).0).float_condition() {
        | Decided::Condition(inverse) => inverse,
        | Decided::Constant(_) => unreachable!("a condition accepts some relations and not all"),
    }
}

/// Whether `value` is the result of a call of the C library's `fabs`,
/// `fabsf` or `fabsl`: an external function of that name and type that the
/// module does not define and may treat as the library's (not under
/// `-fno-builtin`, `-fno-builtin-fabs` or `-ffreestanding`, where the
/// program may supply its own).
fn is_absolute_value(draft: &Draft<'_, '_>, facts: Facts<'_, '_>, value: Value) -> bool {
    let Some(InstData::Call { func, .. }) = definition(draft, value) else {
        return false;
    };
    let function = facts.module.function(func);
    let name = function.name;
    let ty = draft.value_type(draft.resolve(value));
    let expected = match name {
        | "fabs" => ty == Type::F64,
        | "fabsf" => ty == Type::F32,
        | "fabsl" => matches!(ty, Type::F64 | Type::F80 | Type::F128),
        | _ => false,
    };
    let signature = facts.module.function_signature(func);
    let library = match facts.module.library_builtins() {
        | LibraryBuiltins::All => true,
        | LibraryBuiltins::None => false,
        | LibraryBuiltins::Except(names) => !names.contains(&name),
    };
    expected
        && library
        && func != facts.func
        && function.body.is_none()
        && facts.module.function_definition(func) == func
        && !signature.variadic
        && signature.params == [ty]
        && signature.result == Some(ty)
}

/// The type and bits of `value` if a floating constant defines it.
fn float_constant(draft: &Draft<'_, '_>, value: Value) -> Option<(Type, u128)> {
    let ValueDef::Result(inst) = draft.value_def(draft.resolve(value)) else {
        return None;
    };
    if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
        return None;
    }
    match *draft.inst(inst) {
        | InstData::Const {
            opcode: Opcode::Fconst,
            ty,
            ..
        }
        | InstData::WideConst {
            opcode: Opcode::Fconst,
            ty,
            ..
        } => Some((ty, draft.const_bits(inst)?)),
        | _ => None,
    }
}

/// The relation between two `f32` or two `f64` constants. A comparison is
/// exact in IEC 60559 (no rounding, and -0 equals +0), so the host's
/// comparison of the same encodings is the target's.
#[expect(
    clippy::cast_possible_truncation,
    reason = "A constant of the type holds no more bits than the type."
)]
fn constant_relation((ty, left): (Type, u128), (right_ty, right): (Type, u128)) -> Option<u8> {
    if ty != right_ty {
        return None;
    }
    let ordering = match ty {
        | Type::F32 => f32::from_bits(left as u32).partial_cmp(&f32::from_bits(right as u32)),
        | Type::F64 => f64::from_bits(left as u64).partial_cmp(&f64::from_bits(right as u64)),
        | _ => return None,
    };
    Some(match ordering {
        | Some(std::cmp::Ordering::Less) => Relations::LESS,
        | Some(std::cmp::Ordering::Equal) => Relations::EQUAL,
        | Some(std::cmp::Ordering::Greater) => Relations::GREATER,
        | None => Relations::UNORDERED,
    })
}

/// The exponent and significand field widths of the IEC 60559 interchange
/// formats. The x87 format, with its explicit integer bit and the encodings
/// the processor rejects, is left alone.
const fn interchange_format(ty: Type) -> Option<(u32, u32)> {
    match ty {
        | Type::F16 => Some((5, 10)),
        | Type::F32 => Some((8, 23)),
        | Type::F64 => Some((11, 52)),
        | Type::F128 => Some((15, 112)),
        | _ => None,
    }
}

/// Whether `value` is a floating constant of an interchange format that is
/// not a NaN, which no comparison raises an exception for.
pub(in crate::optimizer) fn is_number(draft: &Draft<'_, '_>, value: Value) -> bool {
    float_constant(draft, value)
        .is_some_and(|constant| interchange_format(constant.0).is_some() && !is_nan(constant))
}

/// Whether the constant is a NaN, quiet or signaling: an all-ones exponent
/// with a nonzero significand.
fn is_nan((ty, bits): (Type, u128)) -> bool {
    interchange_format(ty).is_some_and(|(exponent, significand)| {
        let exponent_mask = (1_u128 << exponent) - 1;
        (bits >> significand) & exponent_mask == exponent_mask
            && bits & ((1_u128 << significand) - 1) != 0
    })
}

/// Whether the constant is a zero of either sign.
fn is_zero((ty, bits): (Type, u128)) -> bool {
    interchange_format(ty).is_some_and(|(exponent, significand)| {
        bits & ((1_u128 << (exponent + significand)) - 1) == 0
    })
}

/// Whether two operands are one value, or integer constants with the same
/// bits.
fn same_integer(draft: &Draft<'_, '_>, a: Value, b: Value) -> bool {
    draft.resolve(a) == draft.resolve(b)
        || matches!(
            (draft.constant(a), draft.constant(b)),
            (Some(Constant::Int(_, x)), Some(Constant::Int(_, y))) if x == y
        )
}

/// A set of the relations two operands can have, as the condition that
/// accepts exactly them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::optimizer) struct Relations(pub(in crate::optimizer) u8);

/// A set of relations as a condition, or as the constant that none or all
/// of them is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::optimizer) enum Decided<C> {
    Constant(bool),
    Condition(C),
}

impl Relations {
    pub(in crate::optimizer) const ALL_FLOAT: u8 =
        Self::LESS | Self::EQUAL | Self::GREATER | Self::UNORDERED;
    pub(in crate::optimizer) const ALL_INT: u8 = Self::LESS | Self::EQUAL | Self::GREATER;
    pub(in crate::optimizer) const EQUAL: u8 = 2;
    pub(in crate::optimizer) const GREATER: u8 = 4;
    pub(in crate::optimizer) const LESS: u8 = 1;
    pub(in crate::optimizer) const UNORDERED: u8 = 8;

    /// The relations an integer condition accepts, and whether its order is
    /// signed (`None` for `eq` and `ne`, which have none).
    pub(in crate::optimizer) const fn of_int(cond: IntCC) -> (Self, Option<bool>) {
        let (bits, signed) = match cond {
            | IntCC::Eq => (Self::EQUAL, None),
            | IntCC::Ne => (Self::LESS | Self::GREATER, None),
            | IntCC::Slt => (Self::LESS, Some(true)),
            | IntCC::Sle => (Self::LESS | Self::EQUAL, Some(true)),
            | IntCC::Sgt => (Self::GREATER, Some(true)),
            | IntCC::Sge => (Self::GREATER | Self::EQUAL, Some(true)),
            | IntCC::Ult => (Self::LESS, Some(false)),
            | IntCC::Ule => (Self::LESS | Self::EQUAL, Some(false)),
            | IntCC::Ugt => (Self::GREATER, Some(false)),
            | IntCC::Uge => (Self::GREATER | Self::EQUAL, Some(false)),
        };
        (Self(bits), signed)
    }

    /// The relations a floating condition accepts: the ordered ones leave
    /// out `UNORDERED` and the unordered ones include it.
    pub(in crate::optimizer) const fn of_float(cond: FloatCC) -> Self {
        Self(match cond {
            | FloatCC::Oeq => Self::EQUAL,
            | FloatCC::One => Self::LESS | Self::GREATER,
            | FloatCC::Olt => Self::LESS,
            | FloatCC::Ole => Self::LESS | Self::EQUAL,
            | FloatCC::Ogt => Self::GREATER,
            | FloatCC::Oge => Self::GREATER | Self::EQUAL,
            | FloatCC::Ord => Self::ALL_INT,
            | FloatCC::Ueq => Self::UNORDERED | Self::EQUAL,
            | FloatCC::Une => Self::UNORDERED | Self::LESS | Self::GREATER,
            | FloatCC::Ult => Self::UNORDERED | Self::LESS,
            | FloatCC::Ule => Self::UNORDERED | Self::LESS | Self::EQUAL,
            | FloatCC::Ugt => Self::UNORDERED | Self::GREATER,
            | FloatCC::Uge => Self::UNORDERED | Self::GREATER | Self::EQUAL,
            | FloatCC::Uno => Self::UNORDERED,
        })
    }

    /// The relations of the operands in the other order: less and greater
    /// exchanged.
    pub(in crate::optimizer) const fn swapped(self) -> Self {
        let Self(bits) = self;
        let kept = bits & (Self::EQUAL | Self::UNORDERED);
        let less = if bits & Self::GREATER != 0 {
            Self::LESS
        } else {
            0
        };
        let greater = if bits & Self::LESS != 0 {
            Self::GREATER
        } else {
            0
        };
        Self(kept | less | greater)
    }

    /// The integer condition accepting exactly these relations in the
    /// signed or unsigned order. Without an order (`None`) the set came
    /// from `eq` and `ne` alone, so it is one of theirs or decided.
    pub(in crate::optimizer) fn int_condition(self, signed: Option<bool>) -> Decided<IntCC> {
        let signed = signed.unwrap_or(false);
        let pick = |signed_cond, unsigned_cond| {
            Decided::Condition(if signed { signed_cond } else { unsigned_cond })
        };
        match self.0 & Self::ALL_INT {
            | 0 => Decided::Constant(false),
            | Self::ALL_INT => Decided::Constant(true),
            | Self::EQUAL => Decided::Condition(IntCC::Eq),
            | bits if bits == Self::LESS | Self::GREATER => Decided::Condition(IntCC::Ne),
            | Self::LESS => pick(IntCC::Slt, IntCC::Ult),
            | Self::GREATER => pick(IntCC::Sgt, IntCC::Ugt),
            | bits if bits == Self::LESS | Self::EQUAL => pick(IntCC::Sle, IntCC::Ule),
            | _ => pick(IntCC::Sge, IntCC::Uge),
        }
    }

    /// The floating condition accepting exactly these relations.
    pub(in crate::optimizer) fn float_condition(self) -> Decided<FloatCC> {
        let ordered = match self.0 & Self::ALL_INT {
            | 0 => None,
            | Self::EQUAL => Some((FloatCC::Oeq, FloatCC::Ueq)),
            | Self::LESS => Some((FloatCC::Olt, FloatCC::Ult)),
            | Self::GREATER => Some((FloatCC::Ogt, FloatCC::Ugt)),
            | bits if bits == Self::LESS | Self::GREATER => Some((FloatCC::One, FloatCC::Une)),
            | bits if bits == Self::LESS | Self::EQUAL => Some((FloatCC::Ole, FloatCC::Ule)),
            | bits if bits == Self::GREATER | Self::EQUAL => Some((FloatCC::Oge, FloatCC::Uge)),
            // All three: `ord`, or everything.
            | _ => Some((FloatCC::Ord, FloatCC::Ord)),
        };
        let unordered = self.0 & Self::UNORDERED != 0;
        match ordered {
            | None if unordered => Decided::Condition(FloatCC::Uno),
            | None => Decided::Constant(false),
            | Some((FloatCC::Ord, _)) if unordered => Decided::Constant(true),
            | Some((ordered, with_nan)) =>
                Decided::Condition(if unordered { with_nan } else { ordered }),
        }
    }
}
