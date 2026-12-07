//! Complex arithmetic helpers, component extraction and the `<complex.h>`
//! basics (`conj`, `cproj`, `cabs`, `carg`) for the default host.
//! Compiler helpers use the retained guest return area, even for a target
//! register result. Native C sees only real scalars and host output
//! temporaries; the binary128 helpers compute in software (`complex/quad.rs`).
//! C99: §6.2.5p13, p. 34; PDF p. 46; §7.3.9.2p2, p. 179; PDF p.
//! 191; §7.3.9.5p2, p. 180; PDF p. 192.

mod quad;

use super::{
    Fault,
    HostCall,
    HostReturn,
    Memory,
    RuntimeValue,
    Type,
    UbKind,
};
use crate::{
    float_parsing::{
        complex_f32,
        complex_f64,
    },
    ir::Align,
    target::Target,
};

pub(super) fn provides(name: &str) -> bool {
    matches!(
        name,
        "__mulsc3"
            | "__divsc3"
            | "__muldc3"
            | "__divdc3"
            | "__mulxc3"
            | "__divxc3"
            | "__multc3"
            | "__divtc3"
            | "crealf"
            | "creal"
            | "creall"
            | "cimagf"
            | "cimag"
            | "cimagl"
    )
}

/// Runs a complex function the host provides: what it returns and the
/// `errno` it sets, or zero. Only `cabs` and `carg` set one.
pub(super) fn call(
    call: HostCall<'_>,
    memory: &mut Memory<'_>,
    target: Target,
    long_double: Type,
) -> Option<Result<(HostReturn, i32), Fault>> {
    if let Some(operation) = basic(call.name, long_double) {
        return Some(evaluate_basic(call, memory, operation));
    }
    provides(call.name)
        .then(|| evaluate(call, memory, target, long_double).map(|returned| (returned, 0)))
}

/// A `<complex.h>` function of one complex argument.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Basic {
    Conj,
    Proj,
    Abs,
    Arg,
}

/// The operation and component type of a basic complex function.
pub(super) fn basic_provides(name: &str) -> bool {
    basic(name, Type::F80).is_some()
}

fn basic(name: &str, long_double: Type) -> Option<(Basic, Type)> {
    let (stem, precision) = match name.strip_suffix('f') {
        | Some(stem) => (stem, Type::F32),
        | _ => match name.strip_suffix('l') {
            | Some(stem) => (stem, long_double),
            | None => (name, Type::F64),
        },
    };
    let operation = match stem {
        | "conj" => Basic::Conj,
        | "cproj" => Basic::Proj,
        | "cabs" => Basic::Abs,
        | "carg" => Basic::Arg,
        | _ => return None,
    };
    Some((operation, precision))
}

/// `conj`, `cproj`, `cabs` and `carg` in each precision. The value arrives
/// behind a pointer or as the target's scalar parts after the result area;
/// a complex result is written to that area in memory order. glibc's
/// `cabs` is its `hypot` and its `carg` its `atan2`, wrappers included, so
/// they set `errno` as those do: `ERANGE` for a result that overflows, or
/// an argument that underflows to zero.
/// C99: §7.3.8.1, p. 178; PDF p. 190 (`cabs`); §7.3.9.1, p. 179; PDF p. 191
/// (`carg`); §7.3.9.3-§7.3.9.4, pp. 179-180; PDF pp. 191-192 (`conj`,
/// `cproj`).
fn evaluate_basic(
    call: HostCall<'_>,
    memory: &mut Memory<'_>,
    (operation, precision): (Basic, Type),
) -> Result<(HostReturn, i32), Fault> {
    if call.args.iter().any(|value| value.is_poison()) {
        return Err(UbKind::PoisonInHostCall.into());
    }
    let complex_result = matches!(operation, Basic::Conj | Basic::Proj);
    let (result, operands) = if complex_result {
        match call.args.split_first() {
            | Some((&result, operands))
                if call.arg_types.first() == Some(&Type::Ptr) && call.result.is_none() =>
                (Some(result), operands),
            | _ => return Err(UbKind::SignatureMismatch.into()),
        }
    } else {
        if call.result != Some(precision) {
            return Err(UbKind::SignatureMismatch.into());
        }
        (None, call.args)
    };
    let types = &call.arg_types[usize::from(complex_result)..];
    // The imaginary part's offset in memory: x87 parts are 16 bytes apart.
    let stride = if precision == Type::F80 {
        16
    } else {
        u128::from(precision.bytes())
    };
    let split = |bits: u128| {
        let part = |shift: u32| {
            RuntimeValue::F32(f32::from_bits(
                u32::try_from((bits >> shift) & 0xFFFF_FFFF).expect("masked"),
            ))
        };
        (part(0), part(32))
    };
    let (real, imaginary) = match (types, operands) {
        | ([Type::Ptr], [address]) => {
            let imaginary = memory.ptr_add(*address, RuntimeValue::Int(stride), false);
            (
                memory.load(precision, *address, Align::BYTE)?,
                memory.load(precision, imaginary, Align::BYTE)?,
            )
        },
        | ([first, second], [real, imaginary]) if *first == precision && *second == precision =>
            (*real, *imaginary),
        | ([Type::F64], [RuntimeValue::F64(bits)]) if precision == Type::F32 =>
            split(u128::from(bits.to_bits())),
        | ([Type::I64], [RuntimeValue::Int(bits)]) if precision == Type::F32 => split(*bits),
        | _ => return Err(UbKind::SignatureMismatch.into()),
    };
    let (value, errno) = match (operation, real, imaginary) {
        | (Basic::Abs, RuntimeValue::F80(x), RuntimeValue::F80(y)) =>
            super::math::extended_hypot(x, y, memory)?,
        | (Basic::Arg, RuntimeValue::F80(x), RuntimeValue::F80(y)) =>
            super::math::extended_atan2(y, x, memory)?,
        | (Basic::Abs, RuntimeValue::F32(x), RuntimeValue::F32(y)) => {
            let (value, errno) =
                super::math::native::with_errno(|| super::math::native::hypotf(x, y));
            (RuntimeValue::F32(value), errno)
        },
        | (Basic::Abs, RuntimeValue::F64(x), RuntimeValue::F64(y)) => {
            let (value, errno) =
                super::math::native::with_errno(|| super::math::native::hypot(x, y));
            (RuntimeValue::F64(value), errno)
        },
        | (Basic::Arg, RuntimeValue::F32(x), RuntimeValue::F32(y)) => {
            let (value, errno) =
                super::math::native::with_errno(|| super::math::native::atan2f(y, x));
            (RuntimeValue::F32(value), errno)
        },
        | (Basic::Arg, RuntimeValue::F64(x), RuntimeValue::F64(y)) => {
            let (value, errno) =
                super::math::native::with_errno(|| super::math::native::atan2(y, x));
            (RuntimeValue::F64(value), errno)
        },
        | (Basic::Abs | Basic::Arg, ..) => return Err(UbKind::SignatureMismatch.into()),
        | (Basic::Conj | Basic::Proj, real, imaginary) => {
            let infinite = |value: RuntimeValue| match value {
                | RuntimeValue::F32(value) => value.is_infinite(),
                | RuntimeValue::F64(value) => value.is_infinite(),
                | RuntimeValue::F80(value) => value.class() == crate::x87::Class::Infinite,
                | _ => false,
            };
            let negative = |value: RuntimeValue| match value {
                | RuntimeValue::F32(value) => RuntimeValue::F32(-value),
                | RuntimeValue::F64(value) => RuntimeValue::F64(-value),
                | RuntimeValue::F80(value) => RuntimeValue::F80(value.negate()),
                | value => value,
            };
            let (real, imaginary) = if operation == Basic::Conj {
                (real, negative(imaginary))
            } else if infinite(real) || infinite(imaginary) {
                // C99 §7.3.9.4p2: an infinite part projects to positive
                // infinity with the imaginary part's sign on zero.
                let sign = match imaginary {
                    | RuntimeValue::F32(value) => value.is_sign_negative(),
                    | RuntimeValue::F64(value) => value.is_sign_negative(),
                    | RuntimeValue::F80(value) => value.is_negative(),
                    | _ => false,
                };
                match precision {
                    | Type::F32 => (
                        RuntimeValue::F32(f32::INFINITY),
                        RuntimeValue::F32(if sign { -0.0 } else { 0.0 }),
                    ),
                    | Type::F64 => (
                        RuntimeValue::F64(f64::INFINITY),
                        RuntimeValue::F64(if sign { -0.0 } else { 0.0 }),
                    ),
                    | _ => (
                        RuntimeValue::F80(crate::x87::X87::infinity(false)),
                        RuntimeValue::F80(crate::x87::X87::zero(sign)),
                    ),
                }
            } else {
                (real, imaginary)
            };
            let result = result.expect("a complex result has an area");
            memory.store(precision, real, result, Align::BYTE)?;
            let second = memory.ptr_add(result, RuntimeValue::Int(stride), false);
            memory.store(precision, imaginary, second, Align::BYTE)?;
            return Ok((HostReturn::Value(None), 0));
        },
    };
    Ok((HostReturn::Value(Some(value)), errno))
}

#[expect(
    clippy::many_single_char_names,
    reason = "The helpers' operands are `a + ib` and `c + id`, as libgcc names them."
)]
fn evaluate(
    call: HostCall<'_>,
    memory: &mut Memory<'_>,
    target: Target,
    long_double: Type,
) -> Result<HostReturn, Fault> {
    let helper = call.name.starts_with("__");
    let precision = match call.name {
        | "__mulsc3" | "__divsc3" | "crealf" | "cimagf" => Type::F32,
        | "__muldc3" | "__divdc3" | "creal" | "cimag" => Type::F64,
        | "__multc3" | "__divtc3" => Type::F128,
        | _ => long_double,
    };
    if call.args.iter().any(|value| value.is_poison()) {
        return Err(UbKind::PoisonInHostCall.into());
    }
    let result = if helper {
        if call.result.is_some()
            || call.arg_types != [Type::Ptr, precision, precision, precision, precision]
            || call.args.len() != 5
        {
            return Err(UbKind::SignatureMismatch.into());
        }
        let pair = match (&call.args[1..], precision) {
            | (
                [
                    RuntimeValue::F32(a),
                    RuntimeValue::F32(b),
                    RuntimeValue::F32(c),
                    RuntimeValue::F32(d),
                ],
                Type::F32,
            ) => {
                let pair = complex_f32(
                    [*a, *b],
                    [*c, *d],
                    if call.name.starts_with("__div") { 3 } else { 2 },
                );
                [RuntimeValue::F32(pair[0]), RuntimeValue::F32(pair[1])]
            },
            | (
                [
                    RuntimeValue::F64(a),
                    RuntimeValue::F64(b),
                    RuntimeValue::F64(c),
                    RuntimeValue::F64(d),
                ],
                Type::F64,
            ) => {
                let pair = complex_f64(
                    [*a, *b],
                    [*c, *d],
                    if call.name.starts_with("__div") { 3 } else { 2 },
                );
                [RuntimeValue::F64(pair[0]), RuntimeValue::F64(pair[1])]
            },
            // libgcc's `__mulxc3` and `__divxc3`, as the software library
            // folds a `long double _Complex` constant.
            | (
                [
                    RuntimeValue::F80(a),
                    RuntimeValue::F80(b),
                    RuntimeValue::F80(c),
                    RuntimeValue::F80(d),
                ],
                Type::F80,
            ) => {
                let part = crate::float_parsing::LongDouble::from_x87;
                let pair = crate::float_parsing::LongDouble::complex_arithmetic(
                    [part(*a), part(*b)],
                    [part(*c), part(*d)],
                    if call.name.starts_with("__div") { 3 } else { 2 },
                    3,
                );
                pair.map(|part| RuntimeValue::F80(part.to_x87()))
            },
            | (
                [
                    RuntimeValue::F128(a),
                    RuntimeValue::F128(b),
                    RuntimeValue::F128(c),
                    RuntimeValue::F128(d),
                ],
                Type::F128,
            ) => {
                let part = crate::binary128::Binary128::from_bits;
                let (z, w) = ([part(*a), part(*b)], [part(*c), part(*d)]);
                let pair = if call.name.starts_with("__div") {
                    quad::divide(z, w)
                } else {
                    quad::multiply(z, w)
                };
                pair.map(|part| RuntimeValue::F128(part.to_bits()))
            },
            | _ => return Err(UbKind::SignatureMismatch.into()),
        };
        for (index, value) in pair.into_iter().enumerate() {
            // x87 parts are 16 bytes apart in memory.
            let stride = if precision == Type::F80 {
                16
            } else {
                u128::from(precision.bytes())
            };
            let address = memory.ptr_add(
                call.args[0],
                RuntimeValue::Int(index as u128 * stride),
                false,
            );
            memory.store(precision, value, address, Align::BYTE)?;
        }
        None
    } else {
        if call.result != Some(precision) {
            return Err(UbKind::SignatureMismatch.into());
        }
        let imaginary = call.name.starts_with("cimag");
        let value = match (call.arg_types, call.args) {
            | ([Type::Ptr], [address]) => {
                let at = memory.ptr_add(
                    *address,
                    RuntimeValue::Int(if imaginary {
                        u128::from(precision.bytes())
                    } else {
                        0
                    }),
                    false,
                );
                memory.load(precision, at, Align::BYTE)?
            },
            | ([Type::F64, Type::F64], [a, b])
                if precision == Type::F64
                    && matches!(target, Target::LinuxGnu | Target::LinuxMusl) =>
                if imaginary {
                    *b
                } else {
                    *a
                },
            | ([Type::F64], [RuntimeValue::F64(bits)])
                if precision == Type::F32
                    && matches!(target, Target::LinuxGnu | Target::LinuxMusl) =>
            {
                let bits = bits.to_bits() >> if imaginary { 32 } else { 0 };
                RuntimeValue::F32(f32::from_bits(
                    u32::try_from(bits & u64::from(u32::MAX)).expect("masked f32 bits"),
                ))
            },
            | ([Type::I64], [RuntimeValue::Int(bits)])
                if precision == Type::F32
                    && matches!(target, Target::WindowsGnu | Target::WindowsMsvc) =>
                RuntimeValue::F32(f32::from_bits(
                    u32::try_from((bits >> if imaginary { 32 } else { 0 }) & u128::from(u32::MAX))
                        .expect("masked f32 bits"),
                )),
            | _ => return Err(UbKind::SignatureMismatch.into()),
        };
        if value.is_poison() {
            return Err(UbKind::PoisonInHostCall.into());
        }
        Some(value)
    };
    Ok(HostReturn::Value(result))
}
