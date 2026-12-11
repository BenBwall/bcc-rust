//! libgcc's decimal floating routines, `__bid_adddd3` and its kin, which
//! lowering calls for every operation on `_Decimal32`, `_Decimal64` and
//! `_Decimal128` (`lowering/decimal.rs`). They compute with
//! [`crate::decimal_float`], bit for bit as libgcc's BID routines do on
//! x86-64, so a program interpreted gives what the same program linked with
//! libgcc gives.
//!
//! libgcc keeps a decimal rounding mode and exception flags for its
//! routines (`bid_decimal_globals.c`), which a program reaches through
//! `__dfp_set_round`, `__dfp_get_round`, `__dfp_clear_except`,
//! `__dfp_test_except` and `__dfp_raise_except`, as GCC's own tests do
//! (`gcc.dg/dfp/dfp-round.h`, `dfp-except.h`). The host keeps them in
//! [`State`]: each routine rounds in the mode and raises its flags there,
//! as libgcc's do. A mode libgcc does not define is stored, as libgcc
//! stores it, but a routine that would round in it is refused, since
//! libgcc's would read past its rounding tables. C23's `fe_dec_setround`
//! and `fe_dec_getround` are not libgcc's and glibc has none, so a program
//! calling them links with neither compiler; the host refuses them by name
//! with the rest of `<fenv.h>`.
//!
//! A decimal value arrives in the binary floating type of its width, whose
//! bits are its encoding: `f32`, `f64` or `f128`. A comparison routine gives
//! a `long` the caller tests against zero (`__bid_ltdd2` is negative when
//! the first operand is less), as libgcc's `CMPtype` is on x86-64.
//! C23: §6.2.5 paragraph 13, p. 39; PDF p. 52. libgcc: `config/libbid`,
//! `dfp-bit.h`.

use super::{
    Fault,
    HostCall,
    HostReturn,
    RuntimeValue,
    Type,
    UbKind,
    Unsupported,
};
use crate::{
    decimal_float::{
        BinaryFormat,
        Decimal,
        DecimalFormat,
        Environment,
        Flags,
        Rounding,
    },
    x87::X87,
};

/// libgcc's decimal environment as the program left it: the mode
/// `__dfp_set_round` last stored, which may be one libgcc does not define,
/// and the flags raised since they were last cleared. The program starts
/// rounding to nearest with no flags raised.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) struct State {
    mode:  i32,
    flags: Flags,
}

/// libgcc's functions that read and write [`State`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Access {
    SetRound,
    GetRound,
    ClearExcept,
    TestExcept,
    RaiseExcept,
}

fn access(name: &str) -> Option<Access> {
    Some(match name {
        | "__dfp_set_round" => Access::SetRound,
        | "__dfp_get_round" => Access::GetRound,
        | "__dfp_clear_except" => Access::ClearExcept,
        | "__dfp_test_except" => Access::TestExcept,
        | "__dfp_raise_except" => Access::RaiseExcept,
        | _ => return None,
    })
}

/// Runs one of [`Access`]'s functions. libgcc defines them as
/// `void __dfp_set_round (int)`, `int __dfp_get_round (void)`,
/// `void __dfp_clear_except (void)`, `int __dfp_test_except (int)` and
/// `void __dfp_raise_except (int)`; `__dfp_clear_except` clears every flag
/// and also accepts the `int` mask GCC's tests pass it, which libgcc
/// ignores. The masks are `<fenv.h>`'s `FE_*` bits, which on x86-64 are
/// libgcc's own.
fn access_call(access: Access, call: HostCall<'_>, state: &mut State) -> Result<HostReturn, Fault> {
    let (params, result): (&[Type], _) = match access {
        | Access::ClearExcept if call.arg_types.is_empty() => (&[], None),
        | Access::SetRound | Access::RaiseExcept | Access::ClearExcept => (&[Type::I32], None),
        | Access::GetRound => (&[], Some(Type::I32)),
        | Access::TestExcept => (&[Type::I32], Some(Type::I32)),
    };
    if call.result != result || call.arg_types != params || call.args.len() != params.len() {
        return Err(UbKind::SignatureMismatch.into());
    }
    if call.args.iter().any(|value| value.is_poison()) {
        return Err(UbKind::PoisonInHostCall.into());
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "An `int` argument is the low 32 bits."
    )]
    let argument = call
        .args
        .first()
        .and_then(|value| value.as_int())
        .map_or(0, |value| value as u32);
    let int = |value: u32| Some(RuntimeValue::int(Type::I32, u128::from(value)));
    Ok(HostReturn::Value(match access {
        | Access::SetRound => {
            state.mode = argument.cast_signed();
            None
        },
        | Access::GetRound => int(state.mode.cast_unsigned()),
        | Access::ClearExcept => {
            state.flags = Flags::empty();
            None
        },
        | Access::TestExcept => int(state.flags.intersection(Flags::from_bits(argument)).bits()),
        | Access::RaiseExcept => {
            state.flags = state.flags | Flags::from_bits(argument);
            None
        },
    }))
}

/// What one routine computes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Routine {
    /// `add`, `sub`, `mul` or `div` of two values of the format.
    Arithmetic(Arithmetic, DecimalFormat),
    /// `eq`, `ne`, `lt`, `le`, `gt`, `ge` or `unord`, by its index in
    /// [`COMPARISONS`].
    Compare(u8, DecimalFormat),
    /// From the first decimal format to the second.
    Decimal(DecimalFormat, DecimalFormat),
    /// To an integer of `bits` bits.
    ToInteger {
        format: DecimalFormat,
        signed: bool,
        bits:   u32,
    },
    /// From an integer of `bits` bits.
    FromInteger {
        format: DecimalFormat,
        signed: bool,
        bits:   u32,
    },
    /// To the binary floating type.
    ToBinary(DecimalFormat, Type),
    /// From the binary floating type.
    FromBinary(Type, DecimalFormat),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arithmetic {
    Add,
    Sub,
    Mul,
    Div,
}

/// The comparison routines' names, `unord` before the two-letter ones.
const COMPARISONS: [&str; 7] = ["unord", "eq", "ne", "lt", "le", "gt", "ge"];

/// libgcc's mode name of a decimal format.
fn decimal_mode(mode: &str) -> Option<DecimalFormat> {
    Some(match mode {
        | "sd" => DecimalFormat::Decimal32,
        | "dd" => DecimalFormat::Decimal64,
        | "td" => DecimalFormat::Decimal128,
        | _ => return None,
    })
}

/// libgcc's mode name of a binary floating type.
fn binary_mode(mode: &str) -> Option<Type> {
    Some(match mode {
        | "hf" => Type::F16,
        | "sf" => Type::F32,
        | "df" => Type::F64,
        | "xf" => Type::F80,
        | "tf" => Type::F128,
        | _ => return None,
    })
}

/// libgcc's mode name of an integer: its width. libgcc has no `ti`
/// routines (`__bid_fixddti`, `__bid_floattidd`), which GCC's code for
/// `__int128` calls, so such a program links with neither GCC nor bcc and
/// the host does not provide them.
fn integer_mode(mode: &str) -> Option<u32> {
    Some(match mode {
        | "si" => 32,
        | "di" => 64,
        | _ => return None,
    })
}

/// The routine `name` names, if it is one of libgcc's BID routines.
fn routine(name: &str) -> Option<Routine> {
    let body = name.strip_prefix("__bid_")?;
    for (prefix, operation) in [
        ("add", Arithmetic::Add),
        ("sub", Arithmetic::Sub),
        ("mul", Arithmetic::Mul),
        ("div", Arithmetic::Div),
    ] {
        if let Some(mode) = body
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix('3'))
        {
            return Some(Routine::Arithmetic(operation, decimal_mode(mode)?));
        }
    }
    for (index, comparison) in (0..).zip(COMPARISONS) {
        if let Some(mode) = body
            .strip_prefix(comparison)
            .and_then(|rest| rest.strip_suffix('2'))
        {
            return Some(Routine::Compare(index, decimal_mode(mode)?));
        }
    }
    if let Some(rest) = body
        .strip_prefix("extend")
        .or_else(|| body.strip_prefix("trunc"))
    {
        let (from, to) = (rest.get(..2)?, rest.get(2..4)?);
        return match (rest.get(4..)?, decimal_mode(from), decimal_mode(to)) {
            | ("2", Some(from), Some(to)) if from != to => Some(Routine::Decimal(from, to)),
            | ("", Some(from), None) => Some(Routine::ToBinary(from, binary_mode(to)?)),
            | ("", None, Some(to)) => Some(Routine::FromBinary(binary_mode(from)?, to)),
            | _ => None,
        };
    }
    if let Some(rest) = body.strip_prefix("fix") {
        let (signed, rest) = match rest.strip_prefix("uns") {
            | Some(rest) => (false, rest),
            | None => (true, rest),
        };
        return Some(Routine::ToInteger {
            format: decimal_mode(rest.get(..2)?)?,
            signed,
            bits: integer_mode(rest.get(2..)?)?,
        });
    }
    let rest = body.strip_prefix("float")?;
    let (signed, rest) = match rest.strip_prefix("uns") {
        | Some(rest) => (false, rest),
        | None => (true, rest),
    };
    Some(Routine::FromInteger {
        bits: integer_mode(rest.get(..2)?)?,
        signed,
        format: decimal_mode(rest.get(2..)?)?,
    })
}

pub(super) fn provides(name: &str) -> bool {
    routine(name).is_some() || access(name).is_some()
}

/// The IR type that carries a value of `format`.
const fn carrier(format: DecimalFormat) -> Type {
    match format {
        | DecimalFormat::Decimal32 => Type::F32,
        | DecimalFormat::Decimal64 => Type::F64,
        | DecimalFormat::Decimal128 => Type::F128,
    }
}

const fn integer_type(bits: u32) -> Type {
    match bits {
        | 32 => Type::I32,
        | 64 => Type::I64,
        | _ => Type::I128,
    }
}

impl Routine {
    /// Whether the routine may round, and so reads the rounding mode:
    /// comparisons, conversions to an integer, which truncate, conversions
    /// to a wider decimal format, and conversions from an integer whose
    /// every value the format holds (`__bid64_from_int32`,
    /// `__bid128_from_int64` and their kin take no mode) do not.
    const fn rounds(self) -> bool {
        match self {
            | Self::Compare(..) | Self::ToInteger { .. } => false,
            | Self::Decimal(from, to) => from.precision() > to.precision(),
            // An `int` has at most 10 digits and a `long` 20.
            | Self::FromInteger { format, bits, .. } => format.precision() < bits / 32 * 10,
            | Self::Arithmetic(..) | Self::ToBinary(..) | Self::FromBinary(..) => true,
        }
    }

    /// The routine's parameter types and result type.
    fn signature(self) -> (&'static [Type], Type) {
        const fn pair(ty: Type) -> &'static [Type] {
            match ty {
                | Type::F32 => &[Type::F32, Type::F32],
                | Type::F64 => &[Type::F64, Type::F64],
                | _ => &[Type::F128, Type::F128],
            }
        }
        const fn one(ty: Type) -> &'static [Type] {
            match ty {
                | Type::F16 => &[Type::F16],
                | Type::F32 => &[Type::F32],
                | Type::F64 => &[Type::F64],
                | Type::F80 => &[Type::F80],
                | Type::F128 => &[Type::F128],
                | Type::I32 => &[Type::I32],
                | Type::I64 => &[Type::I64],
                | _ => &[Type::I128],
            }
        }
        match self {
            | Self::Arithmetic(_, format) => (pair(carrier(format)), carrier(format)),
            | Self::Compare(_, format) => (pair(carrier(format)), Type::I64),
            | Self::Decimal(from, to) => (one(carrier(from)), carrier(to)),
            | Self::ToInteger { format, bits, .. } => (one(carrier(format)), integer_type(bits)),
            | Self::FromInteger { format, bits, .. } => (one(integer_type(bits)), carrier(format)),
            | Self::ToBinary(format, binary) => (one(carrier(format)), binary),
            | Self::FromBinary(binary, format) => (one(binary), carrier(format)),
        }
    }
}

/// The encoding a decimal operand carries.
fn decimal(value: RuntimeValue, format: DecimalFormat) -> Option<Decimal> {
    let bits = match value {
        | RuntimeValue::F32(value) => u128::from(value.to_bits()),
        | RuntimeValue::F64(value) => u128::from(value.to_bits()),
        | RuntimeValue::F128(bits) => bits,
        | _ => return None,
    };
    Some(Decimal::from_bits(bits, format))
}

/// A decimal result in its carrier type.
#[expect(
    clippy::cast_possible_truncation,
    reason = "A decimal32 or decimal64 encoding is in the low bits."
)]
fn carried(value: Decimal) -> RuntimeValue {
    match value.format {
        | DecimalFormat::Decimal32 => RuntimeValue::F32(f32::from_bits(value.bits as u32)),
        | DecimalFormat::Decimal64 => RuntimeValue::F64(f64::from_bits(value.bits as u64)),
        | DecimalFormat::Decimal128 => RuntimeValue::F128(value.bits),
    }
}

/// The binary format of an IR floating type, and a value's encoding in it.
fn binary_bits(value: RuntimeValue) -> Option<(BinaryFormat, u128)> {
    Some(match value {
        | RuntimeValue::F16(bits) => (BinaryFormat::Binary16, u128::from(bits)),
        | RuntimeValue::F32(value) => (BinaryFormat::Binary32, u128::from(value.to_bits())),
        | RuntimeValue::F64(value) => (BinaryFormat::Binary64, u128::from(value.to_bits())),
        | RuntimeValue::F80(value) => (BinaryFormat::X87, value.to_bits()),
        | RuntimeValue::F128(bits) => (BinaryFormat::Binary128, bits),
        | _ => return None,
    })
}

/// The value of the binary floating type `ty` with encoding `bits`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "A narrower format's encoding is in the low bits."
)]
fn binary_value(ty: Type, bits: u128) -> RuntimeValue {
    match ty {
        | Type::F16 => RuntimeValue::F16(bits as u16),
        | Type::F32 => RuntimeValue::F32(f32::from_bits(bits as u32)),
        | Type::F64 => RuntimeValue::F64(f64::from_bits(bits as u64)),
        | Type::F80 => RuntimeValue::F80(X87::from_bits(bits)),
        | _ => RuntimeValue::F128(bits),
    }
}

const fn binary_format(ty: Type) -> BinaryFormat {
    match ty {
        | Type::F16 => BinaryFormat::Binary16,
        | Type::F32 => BinaryFormat::Binary32,
        | Type::F64 => BinaryFormat::Binary64,
        | Type::F80 => BinaryFormat::X87,
        | _ => BinaryFormat::Binary128,
    }
}

/// Runs the routine `call` names in the environment `state`, or `None` for
/// another name. A call whose types are not the routine's is undefined.
pub(super) fn call(call: HostCall<'_>, state: &mut State) -> Option<Result<HostReturn, Fault>> {
    if let Some(access) = access(call.name) {
        return Some(access_call(access, call, state));
    }
    let routine = routine(call.name)?;
    let (params, result) = routine.signature();
    if call.result != Some(result) || call.arg_types != params || call.args.len() != params.len() {
        return Some(Err(UbKind::SignatureMismatch.into()));
    }
    if call.args.iter().any(|value| value.is_poison()) {
        return Some(Err(UbKind::PoisonInHostCall.into()));
    }
    let rounding = match Rounding::from_libgcc(state.mode) {
        | Some(rounding) => rounding,
        | None if routine.rounds() =>
            return Some(Err(Fault::Unsupported(Unsupported::DecimalRounding))),
        // A routine that does not round does not read the mode.
        | None => Rounding::default(),
    };
    let mut environment = Environment {
        rounding,
        flags: state.flags,
    };
    let value = evaluate(routine, call.args, &mut environment);
    state.flags = environment.flags;
    Some(match value {
        | Some(value) => Ok(HostReturn::Value(Some(value))),
        | None => Err(UbKind::SignatureMismatch.into()),
    })
}

/// What `routine` gives for `args` in `environment`; `None` when an
/// argument is not of the routine's type.
fn evaluate(
    routine: Routine,
    args: &[RuntimeValue],
    environment: &mut Environment,
) -> Option<RuntimeValue> {
    Some(match routine {
        | Routine::Arithmetic(operation, format) => {
            let (a, b) = (decimal(args[0], format)?, decimal(args[1], format)?);
            carried(match operation {
                | Arithmetic::Add => a.add_in(b, environment),
                | Arithmetic::Sub => a.sub_in(b, environment),
                | Arithmetic::Mul => a.mul_in(b, environment),
                | Arithmetic::Div => a.div_in(b, environment),
            })
        },
        | Routine::Compare(name, format) => {
            let (a, b) = (decimal(args[0], format)?, decimal(args[1], format)?);
            let order = a.libgcc_compare_in(COMPARISONS[usize::from(name)], b, environment);
            RuntimeValue::int(Type::I64, i128::from(order).cast_unsigned())
        },
        | Routine::Decimal(from, to) =>
            carried(decimal(args[0], from)?.convert_in(to, environment)),
        | Routine::ToInteger {
            format,
            signed,
            bits,
        } => RuntimeValue::int(
            integer_type(bits),
            decimal(args[0], format)?.libgcc_fix_in(signed, bits, environment),
        ),
        | Routine::FromInteger {
            format,
            signed,
            bits,
        } => carried(Decimal::libgcc_float_in(
            format,
            signed,
            bits,
            args[0].as_int()?,
            environment,
        )),
        | Routine::ToBinary(format, binary) => binary_value(
            binary,
            decimal(args[0], format)?.libgcc_to_binary_in(binary_format(binary), environment),
        ),
        | Routine::FromBinary(_, format) => {
            let (binary, bits) = binary_bits(args[0])?;
            carried(Decimal::libgcc_from_binary_in(
                format,
                binary,
                bits,
                environment,
            ))
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::interpreter::host::HostVaList;

    /// Runs `name` on `args` (of types `types`) in `state`.
    fn run(
        state: &mut State,
        name: &str,
        args: &[RuntimeValue],
        types: &[Type],
        result: Option<Type>,
    ) -> Result<HostReturn, Fault> {
        call(
            HostCall {
                name,
                args,
                arg_types: types,
                result,
                va_list: HostVaList::None,
            },
            state,
        )
        .expect("a decimal routine")
    }

    fn int(value: i32) -> RuntimeValue {
        RuntimeValue::int(Type::I32, u128::from(value.cast_unsigned()))
    }

    fn returned_int(result: Result<HostReturn, Fault>) -> i32 {
        match result {
            | Ok(HostReturn::Value(Some(value))) =>
                u32::try_from(value.as_int().unwrap() & 0xFFFF_FFFF)
                    .unwrap()
                    .cast_signed(),
            | other => panic!("{other:?}"),
        }
    }

    const ONE: u64 = 0x31C0_0000_0000_0001;
    const THREE: u64 = 0x31C0_0000_0000_0003;

    /// `1 / 3` of `_Decimal64` in `state`, as its encoding.
    fn third(state: &mut State) -> Result<u64, Fault> {
        let operand = |bits| RuntimeValue::F64(f64::from_bits(bits));
        match run(
            state,
            "__bid_divdd3",
            &[operand(ONE), operand(THREE)],
            &[Type::F64, Type::F64],
            Some(Type::F64),
        )? {
            | HostReturn::Value(Some(RuntimeValue::F64(value))) => Ok(value.to_bits()),
            | other => panic!("{other:?}"),
        }
    }

    /// `__dfp_set_round` stores any `int` and `__dfp_get_round` reads it
    /// back; the routines round in the mode stored.
    #[test]
    fn the_rounding_mode_is_libgccs() {
        let mut state = State::default();
        let get = |state: &mut State| {
            returned_int(run(state, "__dfp_get_round", &[], &[], Some(Type::I32)))
        };
        assert_eq!(get(&mut state), 0);
        assert_eq!(third(&mut state), Ok(0x2FCB_D7A6_2540_5555));
        for mode in [-7, 2, 5, 4] {
            let set = run(
                &mut state,
                "__dfp_set_round",
                &[int(mode)],
                &[Type::I32],
                None,
            );
            assert_eq!(set, Ok(HostReturn::Value(None)));
            assert_eq!(get(&mut state), mode);
        }
        state.mode = 2;
        assert_eq!(third(&mut state), Ok(0x2FCB_D7A6_2540_5556));
        state.mode = 1;
        assert_eq!(third(&mut state), Ok(0x2FCB_D7A6_2540_5555));
    }

    /// libgcc's integer conversions that take no mode run in any mode:
    /// `int` to decimal64 and decimal128 and `long` to decimal128; those
    /// that round do not.
    #[test]
    fn an_undefined_mode_lets_exact_conversions_run() {
        let mut state = State {
            mode:  -1,
            flags: Flags::empty(),
        };
        for (name, from, to) in [
            ("__bid_floatsidd", Type::I32, Type::F64),
            ("__bid_floatunssitd", Type::I32, Type::F128),
            ("__bid_floatditd", Type::I64, Type::F128),
            ("__bid_floatsisd", Type::I32, Type::F32),
            ("__bid_floatdidd", Type::I64, Type::F64),
        ] {
            let result = run(
                &mut state,
                name,
                &[RuntimeValue::int(from, 42)],
                &[from],
                Some(to),
            );
            let exact = to != Type::F32 && !(from == Type::I64 && to == Type::F64);
            assert_eq!(result.is_ok(), exact, "{name}: {result:?}");
        }
    }

    /// A routine that rounds is refused in a mode libgcc does not define;
    /// a comparison, which does not, still runs.
    #[test]
    fn an_undefined_mode_refuses_routines_that_round() {
        let mut state = State {
            mode:  5,
            flags: Flags::empty(),
        };
        assert_eq!(
            third(&mut state),
            Err(Fault::Unsupported(Unsupported::DecimalRounding))
        );
        let operand = |bits| RuntimeValue::F64(f64::from_bits(bits));
        let less = run(
            &mut state,
            "__bid_ltdd2",
            &[operand(ONE), operand(THREE)],
            &[Type::F64, Type::F64],
            Some(Type::I64),
        );
        assert_eq!(
            less,
            Ok(HostReturn::Value(Some(RuntimeValue::int(
                Type::I64,
                u128::MAX >> 64
            ))))
        );
    }

    /// The routines raise flags, which accumulate until
    /// `__dfp_clear_except` clears all of them, with or without the mask
    /// GCC's tests pass; `__dfp_test_except` reads the masked ones and
    /// `__dfp_raise_except` raises `<fenv.h>`'s bits.
    #[test]
    fn the_exception_flags_are_libgccs() {
        let mut state = State::default();
        let test = |state: &mut State, mask: i32| {
            returned_int(run(
                state,
                "__dfp_test_except",
                &[int(mask)],
                &[Type::I32],
                Some(Type::I32),
            ))
        };
        _ = third(&mut state);
        assert_eq!(test(&mut state, 0x3D), 0x20);
        assert_eq!(test(&mut state, 0x01), 0);
        let raised = run(
            &mut state,
            "__dfp_raise_except",
            &[int(0x7FFF_FFC9)],
            &[Type::I32],
            None,
        );
        assert_eq!(raised, Ok(HostReturn::Value(None)));
        assert_eq!(test(&mut state, -1), 0x29);
        let cleared = run(
            &mut state,
            "__dfp_clear_except",
            &[int(0x20)],
            &[Type::I32],
            None,
        );
        assert_eq!(cleared, Ok(HostReturn::Value(None)));
        assert_eq!(test(&mut state, -1), 0);
        _ = third(&mut state);
        let cleared = run(&mut state, "__dfp_clear_except", &[], &[], None);
        assert_eq!(cleared, Ok(HostReturn::Value(None)));
        assert_eq!(test(&mut state, -1), 0);
    }

    /// A call through a declaration of other types is undefined.
    #[test]
    fn the_environment_functions_check_their_types() {
        let mut state = State::default();
        for (name, types, result) in [
            ("__dfp_set_round", &[][..], None),
            ("__dfp_get_round", &[Type::I32][..], Some(Type::I32)),
            ("__dfp_test_except", &[Type::I32][..], None),
            ("__dfp_raise_except", &[Type::I64][..], None),
            ("__dfp_clear_except", &[Type::I32, Type::I32][..], None),
        ] {
            let args = [int(0), int(0)];
            let result = run(&mut state, name, &args[..types.len()], types, result);
            assert_eq!(result, Err(UbKind::SignatureMismatch.into()), "{name}");
        }
        let poison = run(
            &mut state,
            "__dfp_set_round",
            &[RuntimeValue::Poison],
            &[Type::I32],
            None,
        );
        assert_eq!(poison, Err(UbKind::PoisonInHostCall.into()));
        assert_eq!(state, State::default());
    }

    /// Every routine lowering calls is one the host runs.
    #[test]
    fn the_host_provides_every_routine_lowering_calls() {
        // libgcc has no `__int128` or `__bf16` conversions, so neither does
        // the host.
        for name in crate::lowering::decimal_routines() {
            let missing = name.ends_with("ti")
                || name.ends_with("bf")
                || name.starts_with("__bid_floatti")
                || name.starts_with("__bid_floatunsti");
            assert_eq!(provides(name), !missing, "{name}");
        }
        assert!(!provides("__bid_addxd3"));
        assert!(!provides("__bid_extendsdsd2"));
        for name in [
            "__dfp_set_round",
            "__dfp_get_round",
            "__dfp_clear_except",
            "__dfp_test_except",
            "__dfp_raise_except",
        ] {
            assert!(provides(name), "{name}");
        }
        assert!(!provides("fe_dec_setround"));
    }
}
