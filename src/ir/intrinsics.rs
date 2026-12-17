//! Named target instructions: the x86 SIMD instructions whose result no
//! generic IR computes exactly, or computes only at great length. Lowering
//! expands most `__builtin_ia32_*` builtins into scalar lane code
//! (`lowering/x86.rs`); the rest become one `intrinsic` instruction naming
//! the instruction, as Clang's `CGBuiltin.cpp` emits an LLVM intrinsic for
//! them. `powi`, a power with an `int` exponent, is one too, which the
//! runtime's `__powidf2` and its relatives compute; lowering emits it off
//! Windows, where LLVM calls `pow` for it instead.
//!
//! An intrinsic reads each vector operand from memory, through a `ptr`
//! operand, and writes a vector result through a destination `ptr`, its
//! first operand, since vectors have no IR type and live in memory
//! (`lowering/vectors.rs`); a scalar operand or result is a value. An
//! immediate operand is a constant in the record, as the instruction
//! encodes it. The textual form writes the name, the immediate if the
//! intrinsic has one, then the operands:
//!
//! ```text
//! intrinsic x86.pclmulqdq 17, v0, v1, v2
//! v5 = intrinsic x86.pcmpistri128 12, v3, v4
//! ```
//!
//! The LLVM back end calls the LLVM intrinsic of [`IntrinsicSignature::llvm`]
//! on the loaded vectors; the interpreter computes the instructions it
//! models (`backend/interpreter/intrinsics.rs`); the native back end emits
//! each instruction (`backend/native/isel/vector.rs`), and calls the runtime
//! for `powi`; the WebAssembly back end calls the runtime for `powi` and
//! refuses the others by name.

use super::types::Type;

/// An operand or result of an intrinsic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntrinsicOperand {
    /// A vector of `count` lanes of type `lane`, in memory: a `ptr`
    /// operand.
    Vector(Type, u8),
    /// A value of this type.
    Scalar(Type),
}

impl IntrinsicOperand {
    /// The IR type of the operand's value: a vector's address.
    pub(crate) const fn value_type(self) -> Type {
        match self {
            | Self::Vector(..) => Type::Ptr,
            | Self::Scalar(ty) => ty,
        }
    }

    /// The bytes a vector operand reads or a vector result writes.
    pub(crate) const fn vector_bytes(self) -> Option<u32> {
        match self {
            | Self::Vector(lane, count) => Some(lane.bytes() * count as u32),
            | Self::Scalar(_) => None,
        }
    }
}

/// What an intrinsic takes and gives, and the LLVM intrinsic it is.
#[derive(Clone, Copy, Debug)]
pub(crate) struct IntrinsicSignature {
    /// `None` for an instruction with no result.
    pub(crate) result:             Option<IntrinsicOperand>,
    pub(crate) operands:           &'static [IntrinsicOperand],
    /// The type of the immediate operand LLVM's intrinsic takes last, if
    /// the instruction has one.
    pub(crate) immediate:          Option<Type>,
    pub(crate) llvm:               &'static str,
    /// Whether the LLVM intrinsic is overloaded on its result type.
    pub(crate) overloaded:         bool,
    /// Whether it is also overloaded on its last operand's type, as
    /// `llvm.powi.f64.i32` is.
    pub(crate) overloaded_operand: bool,
}

impl Intrinsic {
    /// The width in bits of the number a `rdrand` or `rdseed` stores, and
    /// whether it is `rdseed`.
    pub(crate) const fn random(self) -> Option<(u8, bool)> {
        match self {
            | Self::Rdrand16 => Some((16, false)),
            | Self::Rdrand32 => Some((32, false)),
            | Self::Rdrand64 => Some((64, false)),
            | Self::Rdseed16 => Some((16, true)),
            | Self::Rdseed32 => Some((32, true)),
            | Self::Rdseed64 => Some((64, true)),
            | _ => None,
        }
    }

    /// The runtime routine that computes a `powi`, and its base's type.
    pub(crate) const fn powi_routine(self) -> Option<(&'static str, Type)> {
        match self {
            | Self::PowiF32 => Some(("__powisf2", Type::F32)),
            | Self::PowiF64 => Some(("__powidf2", Type::F64)),
            | Self::PowiF80 => Some(("__powixf2", Type::F80)),
            | Self::PowiF128 => Some(("__powitf2", Type::F128)),
            | _ => None,
        }
    }
}

impl IntrinsicSignature {
    /// The value the instruction defines: a scalar result. A vector result
    /// is written through the destination operand.
    pub(crate) const fn result_type(&self) -> Option<Type> {
        match self.result {
            | Some(IntrinsicOperand::Scalar(ty)) => Some(ty),
            | _ => None,
        }
    }

    /// The vector result's destination, which comes first in the operand
    /// list.
    pub(crate) const fn has_destination(&self) -> bool {
        matches!(self.result, Some(IntrinsicOperand::Vector(..)))
    }

    /// The number of IR operands: the destination, if any, and the
    /// operands.
    pub(crate) const fn arity(&self) -> usize {
        self.operands.len() + self.has_destination() as usize
    }
}

use IntrinsicOperand::{
    Scalar as S,
    Vector as V,
};

const I8X16: IntrinsicOperand = V(Type::I8, 16);
const I16X8: IntrinsicOperand = V(Type::I16, 8);
const I32X4: IntrinsicOperand = V(Type::I32, 4);
const I32X8: IntrinsicOperand = V(Type::I32, 8);
const I64X2: IntrinsicOperand = V(Type::I64, 2);
const F32X4: IntrinsicOperand = V(Type::F32, 4);
const F32X8: IntrinsicOperand = V(Type::F32, 8);
const F64X2: IntrinsicOperand = V(Type::F64, 2);
const F64X4: IntrinsicOperand = V(Type::F64, 4);
const I32: IntrinsicOperand = S(Type::I32);
const I64: IntrinsicOperand = S(Type::I64);
const PTR: IntrinsicOperand = S(Type::Ptr);

const fn sig(
    result: Option<IntrinsicOperand>,
    operands: &'static [IntrinsicOperand],
    immediate: Option<Type>,
    llvm: &'static str,
) -> IntrinsicSignature {
    IntrinsicSignature {
        result,
        operands,
        immediate,
        llvm,
        overloaded: false,
        overloaded_operand: false,
    }
}

/// An intrinsic whose LLVM intrinsic is overloaded on its result type.
const fn overloaded(signature: IntrinsicSignature) -> IntrinsicSignature {
    IntrinsicSignature {
        overloaded: true,
        ..signature
    }
}

/// `powi` of the base and the `i32` exponent `operands`: `llvm.powi`,
/// overloaded on the base, which is the result's type, and on the exponent.
const fn powi(operands: &'static [IntrinsicOperand]) -> IntrinsicSignature {
    IntrinsicSignature {
        overloaded_operand: true,
        ..overloaded(sig(Some(operands[0]), operands, None, "llvm.powi"))
    }
}

/// Defines [`Intrinsic`] with each variant's text name and signature.
macro_rules! intrinsics {
    ($($(#[$meta:meta])* $variant:ident = $text:literal => $signature:expr,)+) => {
        /// A named target instruction.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        #[repr(u8)]
        pub(crate) enum Intrinsic {
            $($(#[$meta])* $variant,)+
        }

        impl Intrinsic {
            /// Every intrinsic, in declaration order.
            pub(crate) const ALL: &[Self] = &[$(Self::$variant,)+];

            /// The name the textual form uses.
            pub(crate) const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)+
                }
            }

            pub(crate) const fn signature(self) -> IntrinsicSignature {
                match self {
                    $(Self::$variant => $signature,)+
                }
            }
        }
    };
}

intrinsics! {
    /// The correctly rounded square root (`sqrtss`, `sqrtsd`), lane by lane
    /// for Clang's `__builtin_elementwise_sqrt`. Intel SDM Vol. 2B,
    /// "SQRTSS"; IEEE 754-2008 §5.4.1.
    SqrtF32 = "x86.sqrtss"
        => overloaded(sig(Some(S(Type::F32)), &[S(Type::F32)], None, "llvm.sqrt")),
    SqrtF64 = "x86.sqrtsd"
        => overloaded(sig(Some(S(Type::F64)), &[S(Type::F64)], None, "llvm.sqrt")),
    /// `x * y + z` rounded once (`vfmadd213ss`, `vfmadd213sd`), lane by lane
    /// for Clang's `__builtin_elementwise_fma`, as C's `fma` computes it.
    /// Intel SDM Vol. 2A, "VFMADD132SS/VFMADD213SS/VFMADD231SS"; C99
    /// §7.12.13.1, p. 239; PDF p. 251.
    FmaF32 = "fma.f32" => overloaded(sig(
        Some(S(Type::F32)),
        &[S(Type::F32), S(Type::F32), S(Type::F32)],
        None,
        "llvm.fma",
    )),
    FmaF64 = "fma.f64" => overloaded(sig(
        Some(S(Type::F64)),
        &[S(Type::F64), S(Type::F64), S(Type::F64)],
        None,
        "llvm.fma",
    )),
    /// The correctly rounded square root of each lane (`sqrtps`,
    /// `sqrtpd`), for `__builtin_elementwise_sqrt` on a whole SSE or AVX
    /// vector: a negative lane gives the default NaN and leaves `errno`
    /// alone. Intel SDM Vol. 2B, "SQRTPS", "SQRTPD".
    SqrtPs = "x86.sqrtps" => overloaded(sig(Some(F32X4), &[F32X4], None, "llvm.sqrt")),
    SqrtPd = "x86.sqrtpd" => overloaded(sig(Some(F64X2), &[F64X2], None, "llvm.sqrt")),
    SqrtPs256 = "x86.sqrtps256" => overloaded(sig(Some(F32X8), &[F32X8], None, "llvm.sqrt")),
    SqrtPd256 = "x86.sqrtpd256" => overloaded(sig(Some(F64X4), &[F64X4], None, "llvm.sqrt")),
    /// The square roots of GCC's `__builtin_ia32_sqrtps` and its kin, which
    /// `<xmmintrin.h>` and `<emmintrin.h>` call: the instruction itself,
    /// raising the invalid-operation and precision exceptions where the
    /// program runs it, even for a lane nothing reads, as GCC keeps it
    /// under its default `-ftrapping-math`. `sqrtss` and `sqrtsd` take lane
    /// 0's root and keep the other lanes. The LLVM back end emits the
    /// instruction as assembly with side effects rather than the `llvm.sqrt`
    /// named here, which LLVM deletes with its unused lanes. Intel SDM Vol.
    /// 2B, "SQRTPS", "SQRTPD", "SQRTSS", "SQRTSD".
    SqrtPsStrict = "x86.sqrtps_strict" => sig(Some(F32X4), &[F32X4], None, "llvm.sqrt"),
    SqrtPdStrict = "x86.sqrtpd_strict" => sig(Some(F64X2), &[F64X2], None, "llvm.sqrt"),
    SqrtSsStrict = "x86.sqrtss_strict" => sig(Some(F32X4), &[F32X4], None, "llvm.sqrt"),
    SqrtSdStrict = "x86.sqrtsd_strict" => sig(Some(F64X2), &[F64X2], None, "llvm.sqrt"),
    /// The base raised to the `i32` exponent by repeated squaring, the
    /// reciprocal for a negative one, as libgcc's and compiler-rt's
    /// `__powisf2`, `__powidf2`, `__powixf2` and `__powitf2` compute it:
    /// GCC's and Clang's `__builtin_powi`. GCC manual, "Other Builtins";
    /// LLVM Language Reference, "`llvm.powi.*` Intrinsic".
    PowiF32 = "powi.f32" => powi(&[S(Type::F32), I32]),
    PowiF64 = "powi.f64" => powi(&[S(Type::F64), I32]),
    PowiF80 = "powi.f80" => powi(&[S(Type::F80), I32]),
    PowiF128 = "powi.f128" => powi(&[S(Type::F128), I32]),
    /// One AES encryption round (`aesenc`): `ShiftRows`, `SubBytes`,
    /// `MixColumns`, then the round key added by exclusive or. Intel SDM
    /// Vol. 2A, "AESENC"; Clang `BuiltinsX86.td`, `__builtin_ia32_aesenc128`.
    AesEnc = "x86.aesenc" => sig(Some(I64X2), &[I64X2, I64X2], None, "llvm.x86.aesni.aesenc"),
    /// The last AES encryption round, without `MixColumns` (`aesenclast`).
    AesEncLast = "x86.aesenclast"
        => sig(Some(I64X2), &[I64X2, I64X2], None, "llvm.x86.aesni.aesenclast"),
    /// One AES decryption round (`aesdec`): `InvShiftRows`, `InvSubBytes`,
    /// `InvMixColumns`, then the round key added by exclusive or.
    AesDec = "x86.aesdec" => sig(Some(I64X2), &[I64X2, I64X2], None, "llvm.x86.aesni.aesdec"),
    /// The last AES decryption round, without `InvMixColumns` (`aesdeclast`).
    AesDecLast = "x86.aesdeclast"
        => sig(Some(I64X2), &[I64X2, I64X2], None, "llvm.x86.aesni.aesdeclast"),
    /// `InvMixColumns` of a round key (`aesimc`).
    AesImc = "x86.aesimc" => sig(Some(I64X2), &[I64X2], None, "llvm.x86.aesni.aesimc"),
    /// The AES key-schedule step (`aeskeygenassist`), with the round
    /// constant as its immediate.
    AesKeygenAssist = "x86.aeskeygenassist"
        => sig(Some(I64X2), &[I64X2], Some(Type::I8), "llvm.x86.aesni.aeskeygenassist"),
    /// The carry-less product of one quadword of each operand, which bits 0
    /// and 4 of the immediate select (`pclmulqdq`). Intel SDM Vol. 2B,
    /// "PCLMULQDQ".
    Pclmulqdq = "x86.pclmulqdq"
        => sig(Some(I64X2), &[I64X2, I64X2], Some(Type::I8), "llvm.x86.pclmulqdq"),
    /// Approximate reciprocals, with a relative error of at most
    /// 1.5 * 2^-12 that the processor chooses (`vrcpps`). Intel SDM
    /// Vol. 2B, "RCPPS".
    RcpPs256 = "x86.rcpps256" => sig(Some(F32X8), &[F32X8], None, "llvm.x86.avx.rcp.ps.256"),
    /// Approximate reciprocal square roots, as `vrcpps` approximates
    /// (`vrsqrtps`). Intel SDM Vol. 2B, "RSQRTPS".
    RsqrtPs256 = "x86.rsqrtps256"
        => sig(Some(F32X8), &[F32X8], None, "llvm.x86.avx.rsqrt.ps.256"),
    /// Each lane rounded to an integral value in the mode the immediate's
    /// bits 0-2 select (`roundps`). Intel SDM Vol. 2B, "ROUNDPS".
    RoundPs = "x86.roundps" => sig(Some(F32X4), &[F32X4], Some(Type::I32), "llvm.x86.sse41.round.ps"),
    RoundPd = "x86.roundpd" => sig(Some(F64X2), &[F64X2], Some(Type::I32), "llvm.x86.sse41.round.pd"),
    RoundPs256 = "x86.roundps256"
        => sig(Some(F32X8), &[F32X8], Some(Type::I32), "llvm.x86.avx.round.ps.256"),
    RoundPd256 = "x86.roundpd256"
        => sig(Some(F64X4), &[F64X4], Some(Type::I32), "llvm.x86.avx.round.pd.256"),
    /// The first operand with lane 0 replaced by the second's rounded
    /// (`roundss`).
    RoundSs = "x86.roundss"
        => sig(Some(F32X4), &[F32X4, F32X4], Some(Type::I32), "llvm.x86.sse41.round.ss"),
    RoundSd = "x86.roundsd"
        => sig(Some(F64X2), &[F64X2, F64X2], Some(Type::I32), "llvm.x86.sse41.round.sd"),
    /// Each lane converted to `i32` in the rounding mode of MXCSR, which is
    /// to nearest, ties to even; a lane out of range or NaN gives
    /// `0x80000000` and raises the invalid-operation exception, and an
    /// inexact lane the precision one (`cvtps2dq`). `cvtpd2dq` writes its
    /// two results to the low lanes and zeroes the upper two. Intel SDM
    /// Vol. 2A, "CVTPS2DQ", "CVTPD2DQ".
    CvtPs2dq = "x86.cvtps2dq" => sig(Some(I32X4), &[F32X4], None, "llvm.x86.sse2.cvtps2dq"),
    CvtPd2dq = "x86.cvtpd2dq" => sig(Some(I32X4), &[F64X2], None, "llvm.x86.sse2.cvtpd2dq"),
    /// As `cvtps2dq`, truncating (`cvttps2dq`). Intel SDM Vol. 2A,
    /// "CVTTPS2DQ", "CVTTPD2DQ".
    CvttPs2dq = "x86.cvttps2dq" => sig(Some(I32X4), &[F32X4], None, "llvm.x86.sse2.cvttps2dq"),
    CvttPd2dq = "x86.cvttpd2dq" => sig(Some(I32X4), &[F64X2], None, "llvm.x86.sse2.cvttpd2dq"),
    /// The 32-byte forms (`vcvtps2dq`); `vcvtpd2dq` narrows four doubles
    /// to a 16-byte vector.
    CvtPs2dq256 = "x86.cvtps2dq256"
        => sig(Some(I32X8), &[F32X8], None, "llvm.x86.avx.cvt.ps2dq.256"),
    CvtPd2dq256 = "x86.cvtpd2dq256"
        => sig(Some(I32X4), &[F64X4], None, "llvm.x86.avx.cvt.pd2dq.256"),
    /// As `cvtps2dq256`, truncating (`vcvttps2dq`). Intel SDM Vol. 2A,
    /// "CVTTPS2DQ".
    CvttPs2dq256 = "x86.cvttps2dq256"
        => sig(Some(I32X8), &[F32X8], None, "llvm.x86.avx.cvtt.ps2dq.256"),
    CvttPd2dq256 = "x86.cvttpd2dq256"
        => sig(Some(I32X4), &[F64X4], None, "llvm.x86.avx.cvtt.pd2dq.256"),
    /// Lane 0 converted to a 32- or 64-bit integer as `cvtps2dq` converts
    /// a lane, the integer indefinite being the integer's minimum
    /// (`cvtss2si`, `cvtsd2si`). Intel SDM Vol. 2A, "CVTSS2SI", "CVTSD2SI".
    CvtSs2si = "x86.cvtss2si" => sig(Some(I32), &[F32X4], None, "llvm.x86.sse.cvtss2si"),
    CvtSs2si64 = "x86.cvtss2si64" => sig(Some(I64), &[F32X4], None, "llvm.x86.sse.cvtss2si64"),
    CvtSd2si = "x86.cvtsd2si" => sig(Some(I32), &[F64X2], None, "llvm.x86.sse2.cvtsd2si"),
    CvtSd2si64 = "x86.cvtsd2si64" => sig(Some(I64), &[F64X2], None, "llvm.x86.sse2.cvtsd2si64"),
    /// As `cvtss2si`, truncating (`cvttss2si`, `cvttsd2si`). Intel SDM
    /// Vol. 2A, "CVTTSS2SI", "CVTTSD2SI".
    CvttSs2si = "x86.cvttss2si" => sig(Some(I32), &[F32X4], None, "llvm.x86.sse.cvttss2si"),
    CvttSs2si64 = "x86.cvttss2si64"
        => sig(Some(I64), &[F32X4], None, "llvm.x86.sse.cvttss2si64"),
    CvttSd2si = "x86.cvttsd2si" => sig(Some(I32), &[F64X2], None, "llvm.x86.sse2.cvttsd2si"),
    CvttSd2si64 = "x86.cvttsd2si64"
        => sig(Some(I64), &[F64X2], None, "llvm.x86.sse2.cvttsd2si64"),
    /// Zeroes the upper halves of the YMM registers (`vzeroupper`), which
    /// holds no value of the program. Intel SDM Vol. 2C, "VZEROUPPER".
    Vzeroupper = "x86.vzeroupper" => sig(None, &[], None, "llvm.x86.avx.vzeroupper"),
    /// Zeroes the YMM registers (`vzeroall`).
    Vzeroall = "x86.vzeroall" => sig(None, &[], None, "llvm.x86.avx.vzeroall"),
    /// The extended control register its operand selects (`xgetbv`):
    /// XCR0, the state components the operating system manages, for 0.
    /// Intel SDM Vol. 2C, "XGETBV"; Clang `BuiltinsX86.td`,
    /// `__builtin_ia32_xgetbv`.
    Xgetbv = "x86.xgetbv" => sig(Some(I64), &[I32], None, "llvm.x86.xgetbv"),
    /// Each `float` lane narrowed to half precision in the rounding mode of
    /// the immediate's bits 1:0, or MXCSR's when its bit 2 is set; the
    /// 16-byte form writes four halves and zeroes the upper eight bytes
    /// (`vcvtps2ph`). Intel SDM Vol. 2C, "VCVTPS2PH".
    Vcvtps2ph = "x86.vcvtps2ph"
        => sig(Some(I16X8), &[F32X4], Some(Type::I32), "llvm.x86.vcvtps2ph.128"),
    Vcvtps2ph256 = "x86.vcvtps2ph256"
        => sig(Some(I16X8), &[F32X8], Some(Type::I32), "llvm.x86.vcvtps2ph.256"),
    /// The low four (eight) half-precision lanes widened exactly to `float`,
    /// a signaling NaN quieted (`vcvtph2ps`). Intel SDM Vol. 2A,
    /// "VCVTPH2PS". LLVM has no intrinsic for it: the back end extends
    /// `half` lanes, which LLVM selects as the instruction.
    Vcvtph2ps = "x86.vcvtph2ps" => sig(Some(F32X4), &[I16X8], None, "fpext"),
    Vcvtph2ps256 = "x86.vcvtph2ps256" => sig(Some(F32X8), &[I16X8], None, "fpext"),
    /// A random number from the processor's generator (`rdrand`), of 16,
    /// 32 or 64 bits, stored through the operand; the result is the carry
    /// flag, 1 when the number is valid. When the generator had none ready
    /// the instruction clears the carry flag and the destination, and so 0 is
    /// stored. Intel SDM Vol. 2B, "RDRAND"; Clang `BuiltinsX86.td`,
    /// `__builtin_ia32_rdrand32_step`, which stores the number and returns
    /// the flag, as LLVM's `llvm.x86.rdrand.32` returns both.
    Rdrand16 = "x86.rdrand16" => sig(Some(I32), &[PTR], None, "llvm.x86.rdrand.16"),
    Rdrand32 = "x86.rdrand32" => sig(Some(I32), &[PTR], None, "llvm.x86.rdrand.32"),
    Rdrand64 = "x86.rdrand64" => sig(Some(I32), &[PTR], None, "llvm.x86.rdrand.64"),
    /// A seed from the processor's entropy source (`rdseed`), stored and
    /// flagged as `rdrand`'s number is. Intel SDM Vol. 2B, "RDSEED".
    Rdseed16 = "x86.rdseed16" => sig(Some(I32), &[PTR], None, "llvm.x86.rdseed.16"),
    Rdseed32 = "x86.rdseed32" => sig(Some(I32), &[PTR], None, "llvm.x86.rdseed.32"),
    Rdseed64 = "x86.rdseed64" => sig(Some(I32), &[PTR], None, "llvm.x86.rdseed.64"),
    /// SSE4.2 string comparisons of implicit length, which end at the first
    /// zero element (`pcmpistri`, `pcmpistrm`): the immediate selects the
    /// element type, the aggregation and the polarity, and each builtin
    /// returns the index, the mask or one flag. Intel SDM Vol. 1, §12.10.2,
    /// "Implicit Length and Explicit Length String Instructions", and
    /// Vol. 2B, "PCMPISTRI".
    Pcmpistri128 = "x86.pcmpistri128"
        => sig(Some(I32), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistri128"),
    Pcmpistrm128 = "x86.pcmpistrm128"
        => sig(Some(I8X16), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistrm128"),
    Pcmpistria128 = "x86.pcmpistria128"
        => sig(Some(I32), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistria128"),
    Pcmpistric128 = "x86.pcmpistric128"
        => sig(Some(I32), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistric128"),
    Pcmpistrio128 = "x86.pcmpistrio128"
        => sig(Some(I32), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistrio128"),
    Pcmpistris128 = "x86.pcmpistris128"
        => sig(Some(I32), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistris128"),
    Pcmpistriz128 = "x86.pcmpistriz128"
        => sig(Some(I32), &[I8X16, I8X16], Some(Type::I8), "llvm.x86.sse42.pcmpistriz128"),
    /// The explicit-length forms, whose lengths are the `i32` operands
    /// (`pcmpestri`, `pcmpestrm`).
    Pcmpestri128 = "x86.pcmpestri128"
        => sig(Some(I32), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestri128"),
    Pcmpestrm128 = "x86.pcmpestrm128"
        => sig(Some(I8X16), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestrm128"),
    Pcmpestria128 = "x86.pcmpestria128"
        => sig(Some(I32), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestria128"),
    Pcmpestric128 = "x86.pcmpestric128"
        => sig(Some(I32), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestric128"),
    Pcmpestrio128 = "x86.pcmpestrio128"
        => sig(Some(I32), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestrio128"),
    Pcmpestris128 = "x86.pcmpestris128"
        => sig(Some(I32), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestris128"),
    Pcmpestriz128 = "x86.pcmpestriz128"
        => sig(Some(I32), &[I8X16, I32, I8X16, I32], Some(Type::I8), "llvm.x86.sse42.pcmpestriz128"),
    /// The 64 bits of a general register the module fixes
    /// ([`FixedRegisters`]), which the immediate names by its hardware
    /// encoding: a read of a GNU global register variable. A call may
    /// change the register, since the callee may assign the variable. The
    /// stack pointer (encoding 4) can be read in any module, for a register
    /// variable in it: an address in the function's frame, at or below
    /// every object of the frame on a machine, and in a naked function
    /// the value the function was entered with. The
    /// LLVM back end emits a `mov` in assembly, not the `llvm.read_register`
    /// named here, which LLVM takes from the register too late.
    /// GNU extension: GCC manual, "Global Register Variables"; LLVM
    /// Language Reference, "`llvm.read_register`".
    ReadRegister = "x86.read_register"
        => overloaded(sig(Some(I64), &[], Some(Type::I8), "llvm.read_register")),
    /// Writes the 64 bits of a fixed general register: an assignment to a
    /// GNU global register variable, which every function called
    /// afterwards may read.
    WriteRegister = "x86.write_register"
        => overloaded(sig(None, &[I64], Some(Type::I8), "llvm.write_register")),
}

/// The general registers a module takes from its functions for the whole
/// program: each holds a GNU global register variable, so no function of
/// the module may keep another value in it, save it or restore it, as
/// under GCC's `-ffixed-reg`. A set of hardware encodings (`%rax` is 0,
/// `%rbx` 3, `%r15` 15). The textual form lists them by name:
///
/// ```text
/// fixed registers rbx, r12
/// ```
///
/// GNU extension: GCC manual, "Global Register Variables".
/// <https://gcc.gnu.org/onlinedocs/gcc/Global-Register-Variables.html>
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct FixedRegisters(u16);

impl FixedRegisters {
    /// The 64-bit names of the general registers, by hardware encoding.
    pub(crate) const NAMES: [&'static str; 16] = [
        "rax", "rcx", "rdx", "rbx", "rsp", "rbp", "rsi", "rdi", "r8", "r9", "r10", "r11", "r12",
        "r13", "r14", "r15",
    ];
    /// The hardware encoding of `%rsp`, which `x86.read_register` reads
    /// without the module fixing it.
    pub(crate) const STACK_POINTER: u8 = 4;

    pub(crate) const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether the set holds the register with this hardware encoding.
    pub(crate) const fn contains(self, register: u8) -> bool {
        register < 16 && self.0 & (1 << register) != 0
    }

    /// Adds the register with this hardware encoding, which is below 16.
    pub(crate) const fn insert(&mut self, register: u8) {
        debug_assert!(register < 16, "sixteen general registers");
        self.0 |= 1 << (register & 15);
    }

    /// The registers of the set, by rising hardware encoding.
    pub(crate) fn iter(self) -> impl Iterator<Item = u8> {
        (0..16).filter(move |&register| self.contains(register))
    }

    /// The register the textual form names `name`.
    pub(crate) fn from_name(name: &str) -> Option<u8> {
        Self::NAMES
            .iter()
            .position(|&register| register == name)
            .and_then(|register| u8::try_from(register).ok())
    }
}

impl Intrinsic {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|item| item.name() == name)
    }
}

impl core::fmt::Display for Intrinsic {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}
