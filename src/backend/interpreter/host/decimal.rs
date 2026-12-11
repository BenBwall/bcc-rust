//! libgcc's decimal floating routines, `__bid_adddd3` and its kin, which
//! lowering calls for every operation on `_Decimal32`, `_Decimal64` and
//! `_Decimal128` (`lowering/decimal.rs`). They compute with
//! [`crate::decimal_float`], bit for bit as libgcc's BID routines do on
//! x86-64 in the default rounding mode, so a program interpreted gives what
//! the same program linked with libgcc gives.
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
};
use crate::{
    decimal_float::{
        BinaryFormat,
        Decimal,
        DecimalFormat,
    },
    x87::X87,
};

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
    routine(name).is_some()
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

/// Runs the routine `call` names, or `None` for another name. A call whose
/// types are not the routine's is undefined.
pub(super) fn call(call: HostCall<'_>) -> Option<Result<HostReturn, Fault>> {
    let routine = routine(call.name)?;
    let (params, result) = routine.signature();
    if call.result != Some(result) || call.arg_types != params || call.args.len() != params.len() {
        return Some(Err(UbKind::SignatureMismatch.into()));
    }
    if call.args.iter().any(|value| value.is_poison()) {
        return Some(Err(UbKind::PoisonInHostCall.into()));
    }
    let mismatch = || Some(Err(UbKind::SignatureMismatch.into()));
    let value = match routine {
        | Routine::Arithmetic(operation, format) => {
            let (Some(a), Some(b)) = (decimal(call.args[0], format), decimal(call.args[1], format))
            else {
                return mismatch();
            };
            carried(match operation {
                | Arithmetic::Add => a.add(b),
                | Arithmetic::Sub => a.sub(b),
                | Arithmetic::Mul => a.mul(b),
                | Arithmetic::Div => a.div(b),
            })
        },
        | Routine::Compare(name, format) => {
            let (Some(a), Some(b)) = (decimal(call.args[0], format), decimal(call.args[1], format))
            else {
                return mismatch();
            };
            let order = a.libgcc_compare(COMPARISONS[usize::from(name)], b);
            RuntimeValue::int(Type::I64, i128::from(order).cast_unsigned())
        },
        | Routine::Decimal(from, to) => {
            let Some(value) = decimal(call.args[0], from) else {
                return mismatch();
            };
            carried(value.convert(to))
        },
        | Routine::ToInteger {
            format,
            signed,
            bits,
        } => {
            let Some(value) = decimal(call.args[0], format) else {
                return mismatch();
            };
            RuntimeValue::int(integer_type(bits), value.libgcc_fix(signed, bits))
        },
        | Routine::FromInteger {
            format,
            signed,
            bits,
        } => {
            let Some(value) = call.args[0].as_int() else {
                return mismatch();
            };
            carried(Decimal::libgcc_float(format, signed, bits, value))
        },
        | Routine::ToBinary(format, binary) => {
            let Some(value) = decimal(call.args[0], format) else {
                return mismatch();
            };
            binary_value(binary, value.to_binary(binary_format(binary)))
        },
        | Routine::FromBinary(_, format) => {
            let Some((binary, bits)) = binary_bits(call.args[0]) else {
                return mismatch();
            };
            carried(Decimal::from_binary(
                format,
                binary,
                bits,
                crate::decimal_float::Cohort::Library,
            ))
        },
    };
    Some(Ok(HostReturn::Value(Some(value))))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
