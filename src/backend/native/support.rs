//! The support check: whether the native back end implements everything a
//! module uses. It runs before anything is emitted, so a module is either
//! compiled whole or refused with the first construct it lacks, never
//! compiled in part or wrongly.
//!
//! The back end (see `docs/design/native-backend.md`) compiles integer,
//! pointer, `i128`, `f32`, `f64`, `f80` and `f128` code, variadic
//! definitions and dynamic stack allocation. It refuses `i128` bit counts
//! and byte swaps, `i128` values where Win64 passes them only by
//! reference, structure results in register combinations other than the
//! ones System V and Win64 define, stack arguments aligned above 16 bytes,
//! stack argument areas whose offsets would leave a 32-bit displacement,
//! thread-local globals in named sections, floating and `i128` atomic
//! minimum and maximum, and atomic accesses aligned below their size.

use std::fmt;

use super::{
    RUNTIME_SYMBOLS,
    mir::{
        PReg,
        PRegSet,
        Width,
    },
};
use crate::{
    ir::{
        AtomicOp,
        Body,
        EntryConvention,
        Function,
        GlobalId,
        GlobalInit,
        InstData,
        Linkage,
        Module,
        Opcode,
        ParamAbi,
        Profile,
        RelocationTarget,
        Signature,
        Symbol,
        Type,
    },
    target::Target,
    util::bump::{
        ArenaSet,
        Bump,
    },
};

/// The largest frame the back end lays out: offsets stay well inside the
/// signed 32-bit displacements of `%rsp`-relative operands.
pub(crate) const MAX_FRAME_BYTES: u64 = 1 << 30;

/// The general registers a module may fix for its global register
/// variables: those a call preserves in both conventions and that no
/// instruction, argument, result, spill or frame needs. `%rax`, `%rcx` and
/// `%rdx` hold division, shift and wide operands, `%rsi` and `%rdi` those
/// of `rep movs` and `rep stos`, `%r10` and `%r11` are the spill scratch
/// registers, and the others carry arguments in one convention or the
/// other.
/// GNU extension: GCC manual, "Global Register Variables".
pub(crate) const FIXABLE: PRegSet =
    PRegSet::of(&[PReg::Rbx, PReg::R12, PReg::R13, PReg::R14, PReg::R15]);

/// The registers `module` fixes ([`crate::ir::FixedRegisters`]).
pub(crate) fn fixed_registers(module: &Module<'_>) -> PRegSet {
    module
        .fixed_registers()
        .iter()
        .fold(PRegSet::EMPTY, |set, register| {
            set.with(PReg::ALL[usize::from(register)])
        })
}

/// Checks the whole module against its incoming references.
pub(super) fn check_module<'m>(
    module: &'m Module<'_>,
    target: Target,
    references: &GlobalReferences<'_>,
    (avx, avx512): (bool, bool),
) -> Result<(), Unsupported<'m>> {
    let refuse = |function: Option<&'m str>, construct| Unsupported {
        function,
        construct,
    };
    if module.profile() != Profile::PostAbi {
        return Err(refuse(None, Construct::NotAbiLowered));
    }
    if let Some(register) = module
        .fixed_registers()
        .iter()
        .find(|&register| !FIXABLE.contains(PReg::ALL[usize::from(register)]))
    {
        return Err(refuse(
            None,
            Construct::FixedRegister(PReg::ALL[usize::from(register)]),
        ));
    }
    for (_, function) in module.functions() {
        if !plain_symbol(function.name) {
            return Err(refuse(Some(function.name), Construct::SymbolName));
        }
        // Windows unwinds through SEH tables, whose handler (MinGW's
        // `__gcc_personality_seh0`) the back end does not write; without it
        // the unwinder would pass the frame and skip its cleanups.
        if function.body.as_ref().is_some_and(Body::has_landing_pads) {
            if !matches!(target, Target::LinuxGnu | Target::LinuxMusl) {
                return Err(refuse(Some(function.name), Construct::LandingPads));
            }
            // An interrupt handler has no call-frame information to name a
            // personality in.
            if function.entry == EntryConvention::Interrupt {
                return Err(refuse(Some(function.name), Construct::HandlerLandingPads));
            }
        }
        if function.linkage == Linkage::Internal
            && let Some(name) = runtime_symbol(function.name)
        {
            return Err(refuse(Some(function.name), Construct::RuntimeName(name)));
        }
        // COFF has no symbol the loader resolves by calling a function.
        if function.attributes.ifunc.is_some()
            && matches!(target, Target::WindowsGnu | Target::WindowsMsvc)
        {
            return Err(refuse(Some(function.name), Construct::IndirectFunction));
        }
    }
    for (id, global) in module.globals() {
        if !plain_symbol(global.name) {
            return Err(refuse(Some(global.name), Construct::SymbolName));
        }
        if let Some(name) = runtime_symbol(global.name) {
            return Err(refuse(Some(global.name), Construct::RuntimeName(name)));
        }
        // A thread-local definition belongs in the thread-local data that
        // the TLS offsets count from, not in a named section.
        if global.thread_local
            && global.attributes.section.is_some()
            && !references.unused_internal_global(module, id)
        {
            return Err(refuse(Some(global.name), Construct::ThreadLocalSection));
        }
    }
    for (_, function) in module.functions() {
        let Some(body) = &function.body else { continue };
        let checker = Checker {
            module,
            win64: matches!(target, Target::WindowsGnu | Target::WindowsMsvc),
            avx: function.target.map_or(avx, |features| features.avx()),
            avx512: function.target.map_or(avx512, |features| features.avx512()),
        };
        checker
            .function(function, body)
            .map_err(|construct| refuse(Some(function.name), construct))?;
    }
    Ok(())
}

/// Incoming global references, collected once for support and emission.
/// C99: §6.9p5, p. 140; PDF p. 152. Optional retention follows Clang.
pub(super) struct GlobalReferences<'a> {
    observed:          ArenaSet<'a, GlobalId>,
    #[cfg(test)]
    pub(super) visits: usize,
}

impl<'a> GlobalReferences<'a> {
    pub(super) fn collect(module: &Module<'_>, arena: &'a Bump) -> Self {
        let mut result = Self {
            observed:            ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, arena),
            #[cfg(test)]
            visits:              0,
        };
        for (_, global) in module.globals() {
            #[cfg(test)]
            {
                result.visits += 1;
            }
            if let Some(Symbol::Global(id)) = global.attributes.alias {
                _ = result.observed.insert(id);
            }
            if let Some(GlobalInit::Bytes { relocations, .. }) = global.init {
                for relocation in relocations {
                    #[cfg(test)]
                    {
                        result.visits += 1;
                    }
                    if let RelocationTarget::Symbol(Symbol::Global(id)) = relocation.target {
                        _ = result.observed.insert(id);
                    }
                }
            }
        }
        for (_, function) in module.functions() {
            if let Some(Symbol::Global(id)) = function.attributes.alias {
                _ = result.observed.insert(id);
            }
            if let Some(body) = &function.body {
                for block in body.blocks() {
                    for &inst in body.block_insts(block) {
                        #[cfg(test)]
                        {
                            result.visits += 1;
                        }
                        if let InstData::GlobalAddr { global } = body.inst(inst) {
                            _ = result.observed.insert(*global);
                        }
                    }
                }
            }
        }
        result
    }

    /// An address is unobserved only when neither code, data, aliases nor
    /// linker retention requests require it. Membership is constant-time.
    pub(super) fn unused_internal_global(&self, module: &Module<'_>, id: GlobalId) -> bool {
        let global = module.global(id);
        global.linkage == Linkage::Internal
            && !global.attributes.used
            && !self.observed.contains(&id)
    }
}

/// The per-function checks and what they need of the module and target.
struct Checker<'c, 'ir> {
    module: &'c Module<'ir>,
    /// Win64 passes `__int128` arguments and results only by reference or
    /// in `%xmm0` (`registers(i128)`), never as plain `i128` positions.
    win64:  bool,
    /// The function has AVX, so a Win64 vector of 32 bytes is one YMM
    /// register's worth, passed by one reference.
    avx:    bool,
    /// The function has AVX512F, so its 64-byte vectors travel whole in ZMM
    /// registers, which the back end does not allocate
    /// (`docs/design/avx512.md`, phase 2).
    avx512: bool,
}

impl Checker<'_, '_> {
    /// Checks one defined function: its signature, its values, its stack
    /// slots, and every instruction and call signature.
    fn function(&self, function: &Function<'_>, body: &Body<'_>) -> Result<(), Construct> {
        self.signature(self.module.signature(function.signature))?;
        let mut frame = 0_u64;
        for (_, slot) in body.stack_slots() {
            // An over-aligned object takes `align - 16` spare bytes.
            let align = slot.align.bytes();
            let spare = align.saturating_sub(16);
            frame = frame
                .saturating_add((u64::from(slot.size) + spare).next_multiple_of(align.min(16)));
        }
        if frame > MAX_FRAME_BYTES {
            return Err(Construct::FrameSize(frame));
        }
        for block in body.blocks() {
            for &inst in body.block_insts(block) {
                self.instruction(body, body.inst(inst))?;
            }
        }
        Ok(())
    }

    /// Checks one instruction's opcode and types and, for calls, the
    /// callee's signature and the types of extra variadic arguments.
    fn instruction(&self, body: &Body<'_>, data: &InstData) -> Result<(), Construct> {
        let opcode = data.opcode();
        match *data {
            | InstData::Binary { ty: Type::I1, .. }
                if matches!(
                    opcode,
                    Opcode::Sdiv | Opcode::Udiv | Opcode::Srem | Opcode::Urem
                ) =>
                Err(Construct::Opcode(opcode)),
            | InstData::Unary { ty: Type::I1, .. } if opcode.is_bit_unary() =>
                Err(Construct::Opcode(opcode)),
            // Of the `i128` bit operations, the counts are selected from
            // their halves' counts; a byte swap is not.
            | InstData::Unary { ty: Type::I128, .. } if opcode == Opcode::Bswap =>
                Err(Construct::Opcode(opcode)),
            | InstData::Unary { .. } if opcode == Opcode::VaArg => Err(Construct::Opcode(opcode)),
            | InstData::Atomic { op, ty, align, .. } => atomic(op, ty, align.bytes()),
            | InstData::VaArgAggregate { .. } => Err(Construct::Opcode(opcode)),
            | InstData::Load { ty: Type::I1, .. } | InstData::Store { ty: Type::I1, .. } =>
                Err(Construct::Type(Type::I1)),
            | InstData::Call { func, args, .. } => {
                let signature = self.module.function_signature(func);
                self.signature(signature)?;
                self.variadic_arguments(body, signature, body.value_list(args))
            },
            | InstData::CallIndirect { sig, args, .. } => {
                let signature = self.module.signature(sig);
                self.signature(signature)?;
                let values = body.value_list(args);
                self.variadic_arguments(body, signature, values.get(1..).unwrap_or_default())
            },
            | InstData::Intrinsic { intrinsic, .. } => match intrinsic.powi_routine() {
                | Some((name, _)) => self.routine(name),
                | None => Ok(()),
            },
            | _ => Ok(()),
        }
    }

    /// Checks the runtime routine the back end calls for one instruction
    /// (`__powidf2` for `powi`) as [`check_module`] checks the names it
    /// calls for any module: the call would bind to a function of that name
    /// with internal linkage, or to an object. A module that names the
    /// routine but has no such instruction compiles as any other; the name
    /// is reserved for the implementation. C99: §7.1.3p1, p. 166; PDF
    /// p. 178.
    fn routine(&self, name: &'static str) -> Result<(), Construct> {
        match self.module.symbol(name) {
            | Some(Symbol::Function(func))
                if self.module.function(func).linkage == Linkage::Internal =>
                Err(Construct::RuntimeName(name)),
            | Some(Symbol::Global(_)) => Err(Construct::RuntimeName(name)),
            | _ => Ok(()),
        }
    }

    /// Checks a signature's parameter and result types and its aggregate
    /// passing kinds. The structures it copies to the stack (`byval`) must
    /// leave the argument area addressable with the 32-bit displacements of
    /// the copies, as [`MAX_FRAME_BYTES`] keeps a frame.
    fn signature(&self, signature: Signature<'_>) -> Result<(), Construct> {
        for &ty in signature.params.iter().chain(signature.result.iter()) {
            if ty == Type::I128 && self.win64 {
                return Err(Construct::WideByValue);
            }
        }
        let mut area = 8 * signature.params.len() as u64;
        for param in signature.aggregates {
            if let ParamAbi::ByVal(layout) = param.abi {
                area = area.saturating_add(layout.size.next_multiple_of(8));
            }
        }
        if area > MAX_FRAME_BYTES {
            return Err(Construct::ArgumentArea(area));
        }
        for param in signature.aggregates {
            match param.abi {
                // The prologue realigns `%rsp` for a copy aligned above 16
                // bytes, up to a page.
                | ParamAbi::ByVal(layout) if layout.align.bytes() > 4096 =>
                    return Err(Construct::SlotAlignment(layout.align.bytes())),
                | ParamAbi::Sret(_) | ParamAbi::ByVal(_) | ParamAbi::Indirect(_) => {},
                // Win64 passes a whole vector as a reference to each piece
                // the function's registers hold: one reference, the
                // selector's pointer, when its features hold it whole, and
                // otherwise several, which the selector does not split.
                | ParamAbi::VectorRegister(layout) if self.win64 => {
                    let width = if self.avx512 {
                        64
                    } else if self.avx {
                        32
                    } else {
                        16
                    };
                    let whole = layout.size <= width;
                    if !whole {
                        return Err(Construct::Win64VectorPieces(layout.size));
                    }
                },
                // One YMM register.
                | ParamAbi::VectorRegister(layout) if layout.size == 32 => {},
                // One ZMM register, under AVX512F.
                | ParamAbi::VectorRegister(layout) if layout.size == 64 =>
                    return Err(Construct::ZmmVector),
                | ParamAbi::VectorRegister(layout) =>
                    return Err(Construct::VectorRegister(layout.size)),
                // `%zmm0` and on with AVX512F.
                | ParamAbi::Registers(registers) if registers.whole >= 64 && self.avx512 =>
                    return Err(Construct::ZmmVector),
                // `%ymm0` and on, up to `%ymm3`; without AVX, `%xmm0` to
                // `%xmm3`.
                | ParamAbi::Registers(registers)
                    if registers.whole != 0 && !matches!(registers.whole, 32 | 64 | 128) =>
                    return Err(Construct::VectorRegister(u64::from(registers.whole))),
                | ParamAbi::Registers(registers) if registers.whole != 0 => {},
                // Win64's `__int128` result and System V's `__float128` one
                // in `%xmm0`, and System V's `long double` in `%st0`, or a
                // complex one in `%st0` and `%st1`.
                | ParamAbi::Registers(registers)
                    if matches!(registers.first, Type::I128 | Type::F128 | Type::F80)
                        && registers.second.is_none() => {},
                // A 32-byte GNU vector in `%xmm0` and `%xmm1`.
                | ParamAbi::Registers(registers)
                    if matches!(
                        (registers.first, registers.second),
                        (Type::F128, Some(Type::F128)) | (Type::I128, Some(Type::I128))
                    ) => {},
                | ParamAbi::Registers(registers)
                    if registers.first == Type::F80 && registers.second == Some(Type::F80) => {},
                | ParamAbi::Registers(registers) =>
                    for ty in registers.types() {
                        if !matches!(
                            ty,
                            Type::I8
                                | Type::I16
                                | Type::I32
                                | Type::I64
                                | Type::Ptr
                                | Type::F16
                                | Type::BF16
                                | Type::F32
                                | Type::F64
                        ) {
                            return Err(Construct::RegisterResult(ty));
                        }
                    },
                | ParamAbi::Aggregate(_) | ParamAbi::Result(_) =>
                    return Err(Construct::NotAbiLowered),
            }
        }
        Ok(())
    }

    /// Checks the arguments a call passes beyond its signature's parameters.
    fn variadic_arguments(
        &self,
        body: &Body<'_>,
        signature: Signature<'_>,
        args: &[crate::ir::Value],
    ) -> Result<(), Construct> {
        for &arg in args.get(signature.params.len()..).unwrap_or_default() {
            let ty = body.value_type(arg);
            if ty == Type::I128 && self.win64 {
                return Err(Construct::WideByValue);
            }
        }
        Ok(())
    }
}

/// Checks an atomic operation: the selector covers every one but floating
/// minimum and maximum, which need IEEE `minNum`/`maxNum` NaN handling, and
/// `i128` minimum and maximum, which libatomic has no routine for; and only
/// objects aligned to their size, since a locked access that straddles a
/// cache line is slow or traps (Intel SDM Volume 3A, "Software Controlled
/// Bus Locking") and a plain one is not atomic. C11: §7.17.7, pp. 282-285;
/// PDF pp. 300-303. Minimum and maximum are GNU extensions.
fn atomic(op: AtomicOp, ty: Type, align: u64) -> Result<(), Construct> {
    let unsupported = matches!(op, AtomicOp::Fmin | AtomicOp::Fmax)
        || (ty == Type::I128
            && matches!(
                op,
                AtomicOp::Min | AtomicOp::Max | AtomicOp::Umin | AtomicOp::Umax
            ));
    if unsupported {
        return Err(Construct::Atomic(op, ty));
    }
    let size = u64::from(ty.bits() / 8);
    if !op.is_fence() && !op.is_bytes() && align < size {
        return Err(Construct::UnderAlignedAtomic { size, align });
    }
    Ok(())
}

/// The runtime symbol spelled `name`, if it is one.
fn runtime_symbol(name: &str) -> Option<&'static str> {
    RUNTIME_SYMBOLS
        .iter()
        .copied()
        .find(|&symbol| symbol == name)
}

/// Whether the assembler can take `name` quoted: no quote, backslash or
/// control character. The IR already forbids NUL.
fn plain_symbol(name: &str) -> bool {
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c == '"' || c == '\\' || c.is_control())
}

/// A construct the native back end does not compile, and where.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Unsupported<'m> {
    pub(crate) function:  Option<&'m str>,
    pub(crate) construct: Construct,
}

/// What is not supported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Construct {
    /// Memory accesses of this type (`i1`).
    Type(Type),
    Opcode(Opcode),
    /// A Win64 `i128` passed by value.
    WideByValue,
    /// A vector of this many bytes in YMM registers other than one argument
    /// of 32 bytes or a result of 32 or 64.
    VectorRegister(u64),
    /// A 64-byte vector argument or result in a ZMM register, as a function
    /// with AVX512F passes it.
    ZmmVector,
    /// A Win64 vector argument of this many bytes, which LLVM and Clang pass
    /// as a reference to each XMM, YMM or ZMM register's worth.
    Win64VectorPieces(u64),
    /// `__builtin_return_address` or `__builtin_frame_address` in a handler
    /// or a naked function, neither of which has a return address and frame
    /// at a fixed place.
    MachineEntryFrameQuery,
    /// What a naked function's body would need its missing prologue for: a
    /// moving stack, a register save area, stack arguments or an object
    /// aligned above 16 bytes.
    NakedFrame,
    /// SSE or x87 code under `-mgeneral-regs-only`.
    FloatingRegisters,
    /// `-fcf-protection` (other than `=none`): the back end places no
    /// `endbr64` and marks no object for shadow stacks.
    ControlFlowProtection,
    /// A structure result returned in registers of this type.
    RegisterResult(Type),
    /// A stack argument or return area aligned above 16 bytes, which the
    /// caller's 16-byte-aligned stack cannot place without realigning it.
    SlotAlignment(u64),
    FrameSize(u64),
    /// Stack arguments, chiefly `byval` structures, of this many bytes.
    ArgumentArea(u64),
    /// A symbol the assembler cannot spell.
    SymbolName,
    /// The module defines, or makes internal, a name the back end calls
    /// itself (`memmove`, `__main`, `___chkstk_ms`, `fmod`, `__divti3`).
    RuntimeName(&'static str),
    /// The module was not lowered for the ABI.
    NotAbiLowered,
    /// A global register variable in a register outside [`FIXABLE`].
    FixedRegister(PReg),
    /// A thread-local global placed in a named section.
    ThreadLocalSection,
    /// Inline assembly the back end cannot place, named by the reason.
    /// GNU extension: GCC manual, "Extended Asm".
    InlineAsm(&'static str),
    /// An atomic operation the back end has no sequence for.
    Atomic(AtomicOp, Type),
    /// An atomic access of `size` bytes aligned to fewer.
    UnderAlignedAtomic {
        size:  u64,
        align: u64,
    },
    /// A GNU nested function's static chain on `x86_64-pc-windows-msvc`,
    /// whose stack probe `__chkstk` clobbers the `%r10` it arrives in.
    StaticChain,
    /// A GNU indirect function (`ifunc`) on a target whose object format
    /// has none (COFF).
    /// GNU extension: GCC manual, "Common Function Attributes", ifunc.
    IndirectFunction,
    /// A landing block, which runs cleanups while an exception unwinds
    /// (`-fexceptions`), on Windows: the back end writes landing pads into
    /// ELF's `.gcc_except_table` only, not an SEH handler.
    LandingPads,
    /// A landing block in an interrupt handler, which has no call-frame
    /// information for the unwinder to find the pad by.
    HandlerLandingPads,
    /// A landing block in IR compiled without unwind tables, which only a
    /// library caller can ask for: `-fexceptions` keeps the tables.
    LandingPadsWithoutTables,
    /// A `musttail` call that cannot reuse the caller's frame, which must
    /// not become an ordinary call (`isel/sibling.rs`).
    /// Clang extension: Clang Attributes Reference, `musttail`.
    MustTail(super::isel::SiblingRefusal),
    /// A function that cannot run on split stacks under `-fsplit-stack`
    /// ([`crate::ir::split_stack`]), which without the stack-limit check
    /// would overflow a stack segment.
    SplitStack(crate::ir::SplitStackRefusal),
    /// `-fsplit-stack` for a target other than `x86_64-unknown-linux-gnu`,
    /// which has no stack limit for the check to read or no `__morestack`.
    SplitStackTarget,
}

impl fmt::Display for Unsupported<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.construct == Construct::LandingPads {
            f.write_str(
                "the native back end does not emit landing pads for Windows (an SEH handler that \
                 runs cleanups while an exception unwinds, -fexceptions); use the LLVM back end",
            )?;
            if let Some(function) = self.function {
                write!(f, " (in @{function})")?;
            }
            return Ok(());
        }
        if let Construct::SplitStack(refusal) = self.construct {
            write!(
                f,
                "-fsplit-stack cannot be given to {refusal} with the native back end"
            )?;
            if let Some(function) = self.function {
                write!(f, " (in @{function})")?;
            }
            return Ok(());
        }
        if let Construct::MustTail(refusal) = self.construct {
            write!(
                f,
                "the native back end cannot make the tail call 'musttail' requires: {}",
                refusal.description()
            )?;
            if let Some(function) = self.function {
                write!(f, " (in @{function})")?;
            }
            return Ok(());
        }
        write!(f, "not yet supported by the native back end: ")?;
        match self.construct {
            | Construct::Type(ty) => write!(f, "{ty} values")?,
            | Construct::Opcode(opcode) => write!(f, "the `{opcode}` instruction")?,
            | Construct::InlineAsm(reason) => write!(f, "inline assembly with {reason}")?,
            | Construct::WideByValue => write!(f, "an i128 passed by value on Win64")?,
            | Construct::VectorRegister(bytes) => write!(
                f,
                "a {bytes}-byte vector in YMM registers, as AVX passes it"
            )?,
            | Construct::ZmmVector => write!(
                f,
                "a 64-byte vector in a ZMM register, as a function with AVX512F passes it"
            )?,
            | Construct::Win64VectorPieces(bytes) => write!(
                f,
                "a {bytes}-byte vector argument on Windows x64, passed as a reference to each \
                 register's worth of it"
            )?,
            | Construct::MachineEntryFrameQuery => write!(
                f,
                "a return or frame address in an interrupt handler or naked function"
            )?,
            | Construct::NakedFrame =>
                write!(f, "a naked function body that needs a stack frame set up")?,
            | Construct::FloatingRegisters =>
                write!(f, "SSE or x87 registers under -mgeneral-regs-only")?,
            | Construct::ControlFlowProtection =>
                write!(f, "-fcf-protection (endbr64 and shadow-stack marking)")?,
            | Construct::RegisterResult(ty) =>
                write!(f, "a structure result returned in an {ty} register")?,
            | Construct::SlotAlignment(align) =>
                write!(f, "a stack argument aligned to {align} bytes")?,
            | Construct::FrameSize(bytes) => write!(f, "a {bytes}-byte stack frame")?,
            | Construct::ArgumentArea(bytes) => write!(f, "{bytes} bytes of stack arguments")?,
            | Construct::SymbolName => write!(f, "a symbol name with quotes or controls")?,
            | Construct::RuntimeName(name) => write!(
                f,
                "a module-local definition of the runtime symbol `{name}`"
            )?,
            | Construct::NotAbiLowered => write!(f, "a module not lowered for the ABI")?,
            | Construct::FixedRegister(register) => write!(
                f,
                "a global register variable in %{}, which the generated code needs",
                register.name(Width::B64)
            )?,
            | Construct::ThreadLocalSection =>
                write!(f, "a thread-local global in a named section")?,
            | Construct::Atomic(op, ty) => write!(f, "an atomic `{op}` of {ty} values")?,
            | Construct::UnderAlignedAtomic { size, align } => write!(
                f,
                "an atomic access of {size} bytes aligned to only {align}"
            )?,
            | Construct::StaticChain =>
                write!(f, "the static chain of a nested function on MSVC targets")?,
            | Construct::IndirectFunction =>
                write!(f, "an `ifunc` indirect function on a non-ELF target")?,
            | Construct::HandlerLandingPads => write!(
                f,
                "a landing pad in an interrupt handler, which has no unwind table"
            )?,
            | Construct::LandingPadsWithoutTables =>
                write!(f, "a landing pad in code without unwind tables")?,
            | Construct::SplitStackTarget => write!(
                f,
                "-fsplit-stack for a target other than x86_64-unknown-linux-gnu"
            )?,
            | Construct::MustTail(_) | Construct::LandingPads | Construct::SplitStack(_) =>
                unreachable!("written above"),
        }
        if let Some(function) = self.function {
            write!(f, " (in @{function})")?;
        }
        Ok(())
    }
}
