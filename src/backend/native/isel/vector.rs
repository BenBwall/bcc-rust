//! The named x86 instructions of the IR (`ir/intrinsics.rs`): each becomes
//! the instruction itself.
//!
//! A vector operand is the address of its bytes and a vector result goes
//! through a destination address, so the sequence loads each vector operand
//! into a precolored SSE register (`movups`, any alignment), runs the
//! instruction on the registers, and stores the result: no virtual register
//! holds a vector. The first operand goes to `%xmm0` and the second to
//! `%xmm1`, both caller-saved under either convention; a string comparison
//! takes `%xmm1` and `%xmm2`, since its mask arrives in `%xmm0`. A function
//! whose features include AVX gets the VEX forms, as GCC and Clang emit
//! there; a 32-byte vector needs them, and a `vzeroupper` follows, since
//! nothing else here keeps a value in the YMM registers' upper halves and
//! the SSE code after it would otherwise pay for the transition; a function
//! without AVX takes a 32-byte square root as two `sqrtps` on its halves.
//! The scalar square roots compute on the values' own registers, the scalar
//! conversions (`cvtss2si`) read lane 0 of the loaded vector into an integer
//! register, and `xgetbv` reads its index from `%ecx` and its result from
//! `%edx:%eax`; `rdrand` and `rdseed` write a general register, which is
//! stored through their operand, and their carry flag is the result.
//! `powi` calls the runtime, as LLVM's code generator does.
//!
//! Intel SDM Vol. 2A and 2B name each instruction ("AESENC", "PCLMULQDQ",
//! "ROUNDPS", "CVTPS2DQ", "CVTSS2SI", "RCPPS", "SQRTPS", "SQRTSS",
//! "PCMPISTRI", "VZEROUPPER", "XGETBV", "RDRAND", "RDSEED").

use super::{
    Selector,
    ValueKind,
    calls::{
        LibArg,
        LibResult,
    },
};
use crate::{
    backend::native::mir::{
        AluOp,
        Cond,
        MInst,
        Mem,
        Operand,
        PReg,
        Reg,
        ShiftOp,
        StringOp,
        VectorForm,
        VectorOp,
        Width,
    },
    ir::{
        FixedRegisters,
        Intrinsic,
        Type,
        Value,
    },
};

impl Selector<'_, '_, '_> {
    /// `intrinsic` with `immediate` on `args`, the destination first when
    /// the result is a vector, defining `result` when it is a scalar.
    pub(super) fn intrinsic(
        &mut self,
        intrinsic: Intrinsic,
        immediate: u8,
        args: &[Value],
        result: Option<Value>,
    ) {
        let signature = intrinsic.signature();
        let bytes = signature
            .operands
            .iter()
            .chain(&signature.result)
            .filter_map(|operand| operand.vector_bytes())
            .max()
            .unwrap_or(0);
        let form = if bytes > 16 {
            VectorForm::Vex256
        } else if self.avx {
            VectorForm::Vex128
        } else {
            VectorForm::Sse
        };
        let (destination, operands) = if signature.has_destination() {
            let (&destination, operands) =
                args.split_first().expect("the verifier checked the arity");
            (Some(destination), operands)
        } else {
            (None, args)
        };
        match intrinsic {
            | Intrinsic::PowiF32
            | Intrinsic::PowiF64
            | Intrinsic::PowiF80
            | Intrinsic::PowiF128 => return self.powi(intrinsic, operands, result),
            | Intrinsic::SqrtF32 | Intrinsic::SqrtF64 => {
                let op = if intrinsic == Intrinsic::SqrtF32 {
                    VectorOp::SqrtSs
                } else {
                    VectorOp::SqrtSd
                };
                let src = self.reg(operands[0]);
                let dst = self.result_reg(result);
                self.emit(MInst::Vector {
                    op,
                    form: VectorForm::Sse,
                    imm: 0,
                    dst,
                    src,
                });
            },
            // A global register variable: a copy from or to its register,
            // which the allocator gives no other value.
            // A register variable in `%rsp`, which reads as `stack_save`
            // does: the entry `%rsp` in a naked function.
            | Intrinsic::ReadRegister if immediate == FixedRegisters::STACK_POINTER => {
                let dst = self.result_reg(result);
                self.stack_save(dst);
            },
            | Intrinsic::ReadRegister => {
                let dst = self.result_reg(result);
                self.emit(MInst::Mov {
                    width: Width::B64,
                    dst,
                    src: Operand::Reg(Reg::Phys(PReg::ALL[usize::from(immediate & 15)])),
                });
            },
            | Intrinsic::WriteRegister => {
                let src = self.reg(operands[0]);
                self.emit(MInst::Mov {
                    width: Width::B64,
                    dst:   Reg::Phys(PReg::ALL[usize::from(immediate & 15)]),
                    src:   Operand::Reg(src),
                });
            },
            | Intrinsic::Vzeroupper | Intrinsic::Vzeroall => self.emit(MInst::VZero {
                all: intrinsic == Intrinsic::Vzeroall,
            }),
            | Intrinsic::Xgetbv => self.xgetbv(operands[0], result),
            | Intrinsic::FmaF32 | Intrinsic::FmaF64 => self.fma(intrinsic, operands, result),
            | Intrinsic::Rdrand16
            | Intrinsic::Rdrand32
            | Intrinsic::Rdrand64
            | Intrinsic::Rdseed16
            | Intrinsic::Rdseed32
            | Intrinsic::Rdseed64 => self.random(intrinsic, operands[0], result),
            | Intrinsic::CvtSs2si
            | Intrinsic::CvtSs2si64
            | Intrinsic::CvtSd2si
            | Intrinsic::CvtSd2si64
            | Intrinsic::CvttSs2si
            | Intrinsic::CvttSs2si64
            | Intrinsic::CvttSd2si
            | Intrinsic::CvttSd2si64 => self.scalar_conversion(intrinsic, form, operands, result),
            // `sqrtss` and `sqrtsd` have no VEX form here: the SSE one on
            // the operand's own register keeps its other lanes.
            | Intrinsic::SqrtSsStrict | Intrinsic::SqrtSdStrict => {
                let op = vector_op(intrinsic);
                self.vector_operation(op, VectorForm::Sse, 0, operands, destination);
            },
            // Without AVX, a 32-byte square root is one on each half, as
            // LLVM legalizes `llvm.sqrt.v8f32` for SSE.
            | Intrinsic::SqrtPs256 | Intrinsic::SqrtPd256 if !self.avx => {
                let destination = destination.expect("a square root has a vector result");
                return self.halved(vector_op(intrinsic), operands[0], destination);
            },
            | _ => match string_comparison(intrinsic) {
                | Some((op, flag)) =>
                    self.string_comparison(op, flag, form, immediate, operands, destination, result),
                | None => {
                    let op = vector_op(intrinsic);
                    self.vector_operation(op, form, immediate, operands, destination);
                },
            },
        }
        if form == VectorForm::Vex256 {
            self.emit(MInst::VZero { all: false });
        }
    }

    /// `powi`: a call of the runtime's `__powidf2` or its relative, as
    /// LLVM's code generator lowers `llvm.powi`, with the base in `%xmm0`
    /// (or, for `f80` and `f128`, passed as the routine takes it) and the
    /// exponent in the first integer register.
    fn powi(&mut self, intrinsic: Intrinsic, operands: &[Value], result: Option<Value>) {
        let (name, ty) = intrinsic.powi_routine().expect("a powi intrinsic");
        let exponent = LibArg::Gpr(self.reg(operands[1]));
        let result = result.expect("powi has a result");
        if matches!(ty, Type::F80 | Type::F128) {
            let base = LibArg::Wide(ty, self.pair(operands[0]));
            let ValueKind::Pair(low, high) = self.kind(result) else {
                unreachable!("an f80 or f128 result is a pair")
            };
            let dst = (Reg::Virt(low), Reg::Virt(high));
            self.libcall(name, &[base, exponent], LibResult::Wide(ty, dst));
        } else {
            let base = LibArg::Xmm(self.reg(operands[0]));
            let dst = self.result_reg(Some(result));
            self.libcall(name, &[base, exponent], LibResult::Xmm(dst));
        }
    }

    /// `op` on the vectors `operands` address, the result stored through
    /// `destination`.
    fn vector_operation(
        &mut self,
        op: VectorOp,
        form: VectorForm,
        immediate: u8,
        operands: &[Value],
        destination: Option<Value>,
    ) {
        let first = Reg::Phys(PReg::Xmm0);
        let second = Reg::Phys(PReg::Xmm1);
        // F16C's instructions have only VEX forms, which its features
        // (AVX among them) allow.
        let form = if op.vex_only() && form == VectorForm::Sse {
            VectorForm::Vex128
        } else {
            form
        };
        let source = if op.widens() && form == VectorForm::Vex256 {
            VectorForm::Vex128
        } else {
            form
        };
        self.load_vector(source, first, operands[0]);
        let src = if op.reads_destination() {
            self.load_vector(form, second, operands[1]);
            second
        } else {
            first
        };
        self.emit(MInst::Vector {
            op,
            form,
            imm: immediate,
            dst: first,
            src,
        });
        let stored = if op.narrows() && form == VectorForm::Vex256 {
            VectorForm::Vex128
        } else {
            form
        };
        let destination = destination.expect("a vector operation has a vector result");
        self.store_vector(stored, first, destination);
    }

    /// `op` without AVX on each 16-byte half of the 32-byte vector `source`
    /// addresses, the results stored through `destination`.
    fn halved(&mut self, op: VectorOp, source: Value, destination: Value) {
        let register = Reg::Phys(PReg::Xmm0);
        let from = self.address(source);
        let to = self.address(destination);
        for half in [0, 16] {
            let at = |mem: Mem| Mem {
                disp: mem.disp + half,
                ..mem
            };
            self.emit(MInst::VectorMove {
                form: VectorForm::Sse,
                load: true,
                reg:  register,
                mem:  at(from),
            });
            self.emit(MInst::Vector {
                op,
                form: VectorForm::Sse,
                imm: 0,
                dst: register,
                src: register,
            });
            self.emit(MInst::VectorMove {
                form: VectorForm::Sse,
                load: false,
                reg:  register,
                mem:  at(to),
            });
        }
    }

    /// Lane 0 of the vector `operands[0]` addresses converted to an integer
    /// (`cvtss2si` and its kin) as `result`.
    fn scalar_conversion(
        &mut self,
        intrinsic: Intrinsic,
        form: VectorForm,
        operands: &[Value],
        result: Option<Value>,
    ) {
        let (float, int, truncate) = match intrinsic {
            | Intrinsic::CvtSs2si => (Width::B32, Width::B32, false),
            | Intrinsic::CvtSs2si64 => (Width::B32, Width::B64, false),
            | Intrinsic::CvtSd2si => (Width::B64, Width::B32, false),
            | Intrinsic::CvtSd2si64 => (Width::B64, Width::B64, false),
            | Intrinsic::CvttSs2si => (Width::B32, Width::B32, true),
            | Intrinsic::CvttSs2si64 => (Width::B32, Width::B64, true),
            | Intrinsic::CvttSd2si => (Width::B64, Width::B32, true),
            | _ => (Width::B64, Width::B64, true),
        };
        let src = Reg::Phys(PReg::Xmm0);
        self.load_vector(form, src, operands[0]);
        let dst = self.result_reg(result);
        self.emit(MInst::FloatToInt {
            float,
            int,
            truncate,
            dst,
            src,
        });
    }

    /// A string comparison of the vectors `operands` address (with the
    /// lengths after each, for the explicit forms): the mask stored through
    /// `destination`, or the index or the flag `flag` names as `result`.
    #[expect(
        clippy::too_many_arguments,
        reason = "The instruction's operands, immediate and both kinds of result."
    )]
    fn string_comparison(
        &mut self,
        op: StringOp,
        flag: Option<Cond>,
        form: VectorForm,
        immediate: u8,
        operands: &[Value],
        destination: Option<Value>,
        result: Option<Value>,
    ) {
        let lhs = Reg::Phys(PReg::Xmm1);
        let rhs = Reg::Phys(PReg::Xmm2);
        let (left, right) = if op.explicit() {
            (operands[0], operands[2])
        } else {
            (operands[0], operands[1])
        };
        self.load_vector(form, lhs, left);
        self.load_vector(form, rhs, right);
        if op.explicit() {
            for (length, register) in [(operands[1], PReg::Rax), (operands[3], PReg::Rdx)] {
                let src = self.operand(length, Width::B32);
                self.emit(MInst::Mov {
                    width: Width::B32,
                    dst: Reg::Phys(register),
                    src,
                });
            }
        }
        self.emit(MInst::StringCompare {
            op,
            form,
            imm: immediate,
            lhs,
            rhs,
        });
        if op.mask() {
            let destination = destination.expect("a mask comparison has a vector result");
            self.store_vector(form, Reg::Phys(PReg::Xmm0), destination);
            return;
        }
        let dst = self.result_reg(result);
        match flag {
            | Some(cond) => self.set_condition(cond, dst),
            | None => self.emit(MInst::Mov {
                width: Width::B32,
                dst,
                src: Operand::Reg(Reg::Phys(PReg::Rcx)),
            }),
        }
    }

    /// `result ←` the extended control register `index` selects, from
    /// `%edx:%eax`, whose 32-bit writes clear the upper halves.
    fn xgetbv(&mut self, index: Value, result: Option<Value>) {
        let src = self.operand(index, Width::B32);
        self.emit(MInst::Mov {
            width: Width::B32,
            dst: Reg::Phys(PReg::Rcx),
            src,
        });
        self.emit(MInst::Xgetbv);
        let high = self.vreg();
        self.copy(high, Reg::Phys(PReg::Rdx));
        let dst = self.result_reg(result);
        self.copy(dst, Reg::Phys(PReg::Rax));
        self.shift_imm(ShiftOp::Shl, Width::B64, high, 32);
        self.emit(MInst::Alu {
            op: AluOp::Or,
            width: Width::B64,
            dst,
            src: Operand::Reg(high),
        });
    }

    /// `x * y + z` rounded once: `vfmadd213ss` where the function has FMA,
    /// else a call of the C library's `fmaf` or `fma`, as LLVM's code
    /// generator calls it there.
    fn fma(&mut self, intrinsic: Intrinsic, operands: &[Value], result: Option<Value>) {
        let double = intrinsic == Intrinsic::FmaF64;
        let dst = self.result_reg(result);
        if self.fma {
            let x = self.reg(operands[0]);
            let a = self.reg(operands[1]);
            let b = self.reg(operands[2]);
            self.copy(dst, x);
            self.emit(MInst::Fma { double, dst, a, b });
        } else {
            let args = [0, 1, 2].map(|index| LibArg::Xmm(self.reg(operands[index])));
            let name = if double { "fma" } else { "fmaf" };
            self.libcall(name, &args, LibResult::Xmm(dst));
        }
    }

    /// `rdrand` or `rdseed` into a register, stored at `address`; the
    /// result is the carry flag, set when the number is valid.
    fn random(&mut self, intrinsic: Intrinsic, address: Value, result: Option<Value>) {
        let (bits, seed) = intrinsic.random().expect("a random-number intrinsic");
        let width = match bits {
            | 16 => Width::B16,
            | 32 => Width::B32,
            | _ => Width::B64,
        };
        let mem = self.address(address);
        let number = self.vreg();
        self.emit(MInst::Random {
            seed,
            width,
            dst: number,
        });
        let dst = self.result_reg(result);
        self.set_condition(Cond::B, dst);
        self.emit(MInst::Store {
            width,
            dst: mem,
            src: Operand::Reg(number),
        });
    }

    /// `reg ←` the vector `address` points to.
    fn load_vector(&mut self, form: VectorForm, reg: Reg, address: Value) {
        let mem = self.address(address);
        self.emit(MInst::VectorMove {
            form,
            load: true,
            reg,
            mem,
        });
    }

    /// The vector in `reg` stored where `address` points.
    fn store_vector(&mut self, form: VectorForm, reg: Reg, address: Value) {
        let mem = self.address(address);
        self.emit(MInst::VectorMove {
            form,
            load: false,
            reg,
            mem,
        });
    }
}

/// The instruction of a vector intrinsic other than a string comparison.
fn vector_op(intrinsic: Intrinsic) -> VectorOp {
    match intrinsic {
        | Intrinsic::AesEnc => VectorOp::AesEnc,
        | Intrinsic::AesEncLast => VectorOp::AesEncLast,
        | Intrinsic::AesDec => VectorOp::AesDec,
        | Intrinsic::AesDecLast => VectorOp::AesDecLast,
        | Intrinsic::AesImc => VectorOp::AesImc,
        | Intrinsic::AesKeygenAssist => VectorOp::AesKeygenAssist,
        | Intrinsic::Pclmulqdq => VectorOp::Pclmulqdq,
        | Intrinsic::RcpPs256 => VectorOp::RcpPs,
        | Intrinsic::RsqrtPs256 => VectorOp::RsqrtPs,
        | Intrinsic::RoundPs | Intrinsic::RoundPs256 => VectorOp::RoundPs,
        | Intrinsic::RoundPd | Intrinsic::RoundPd256 => VectorOp::RoundPd,
        | Intrinsic::RoundSs => VectorOp::RoundSs,
        | Intrinsic::RoundSd => VectorOp::RoundSd,
        | Intrinsic::CvtPs2dq | Intrinsic::CvtPs2dq256 => VectorOp::CvtPs2dq,
        | Intrinsic::CvtPd2dq | Intrinsic::CvtPd2dq256 => VectorOp::CvtPd2dq,
        | Intrinsic::CvttPs2dq | Intrinsic::CvttPs2dq256 => VectorOp::CvttPs2dq,
        | Intrinsic::CvttPd2dq | Intrinsic::CvttPd2dq256 => VectorOp::CvttPd2dq,
        | Intrinsic::SqrtPs | Intrinsic::SqrtPs256 | Intrinsic::SqrtPsStrict => VectorOp::SqrtPs,
        | Intrinsic::SqrtPd | Intrinsic::SqrtPd256 | Intrinsic::SqrtPdStrict => VectorOp::SqrtPd,
        | Intrinsic::SqrtSsStrict => VectorOp::SqrtSs,
        | Intrinsic::SqrtSdStrict => VectorOp::SqrtSd,
        | Intrinsic::Vcvtps2ph | Intrinsic::Vcvtps2ph256 => VectorOp::CvtPs2Ph,
        | Intrinsic::Vcvtph2ps | Intrinsic::Vcvtph2ps256 => VectorOp::CvtPh2Ps,
        | other => unreachable!("{other} is no vector operation"),
    }
}

/// The comparison of a string intrinsic, and the flag it returns, if any:
/// `a` above (CF and ZF clear), `c` CF, `o` OF, `s` SF and `z` ZF.
const fn string_comparison(intrinsic: Intrinsic) -> Option<(StringOp, Option<Cond>)> {
    use StringOp::{
        ExplicitIndex,
        ExplicitMask,
        ImplicitIndex,
        ImplicitMask,
    };
    Some(match intrinsic {
        | Intrinsic::Pcmpistri128 => (ImplicitIndex, None),
        | Intrinsic::Pcmpistrm128 => (ImplicitMask, None),
        | Intrinsic::Pcmpistria128 => (ImplicitIndex, Some(Cond::A)),
        | Intrinsic::Pcmpistric128 => (ImplicitIndex, Some(Cond::B)),
        | Intrinsic::Pcmpistrio128 => (ImplicitIndex, Some(Cond::O)),
        | Intrinsic::Pcmpistris128 => (ImplicitIndex, Some(Cond::S)),
        | Intrinsic::Pcmpistriz128 => (ImplicitIndex, Some(Cond::E)),
        | Intrinsic::Pcmpestri128 => (ExplicitIndex, None),
        | Intrinsic::Pcmpestrm128 => (ExplicitMask, None),
        | Intrinsic::Pcmpestria128 => (ExplicitIndex, Some(Cond::A)),
        | Intrinsic::Pcmpestric128 => (ExplicitIndex, Some(Cond::B)),
        | Intrinsic::Pcmpestrio128 => (ExplicitIndex, Some(Cond::O)),
        | Intrinsic::Pcmpestris128 => (ExplicitIndex, Some(Cond::S)),
        | Intrinsic::Pcmpestriz128 => (ExplicitIndex, Some(Cond::E)),
        | _ => return None,
    })
}
