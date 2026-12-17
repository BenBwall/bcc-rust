//! Why a run stops without finishing: undefined behaviour, an unsupported
//! operation, a missing function, or a limit.
//!
//! An operation reports a [`Fault`], which does not know where it happened;
//! the main loop attaches the [`Location`] of the instruction it was
//! executing and returns a [`Trap`].

use std::fmt;

use crate::ir::{
    FuncId,
    GlobalId,
    Inst,
    Module,
};

/// Why the interpreter stopped a program before it finished.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Trap {
    /// The program did something the IR leaves undefined.
    UndefinedBehavior(UbKind, Location),
    /// The program used something the interpreter does not implement, such
    /// as an `f80` transcendental function.
    Unsupported(Unsupported, Location),
    /// The program called a declared function that neither the module nor
    /// the host defines.
    UnknownFunction(FuncId, Location),
    /// The program accessed an object declared but not defined by the module.
    UnknownGlobal(GlobalId, Location),
    /// The program ran more instructions than the step limit allows.
    StepLimit,
    /// The program nested more calls than the stack-depth limit allows.
    StackDepthLimit(Location),
    /// The entry function could not be called.
    BadEntry(EntryError),
}

impl Trap {
    /// The trap with its location spelled with the function's name, as
    /// `@main inst4` rather than `func0 inst4`.
    pub(crate) fn display_in<'t>(&'t self, module: &'t Module<'_>) -> impl fmt::Display + 't {
        fmt::from_fn(move |f| {
            let location = match *self {
                | Self::UndefinedBehavior(kind, location) => {
                    write!(f, "undefined behaviour: {kind}")?;
                    location
                },
                | Self::Unsupported(what, location) => {
                    write!(f, "unsupported by the interpreter: {what}")?;
                    location
                },
                | Self::UnknownFunction(callee, location) => {
                    write!(
                        f,
                        "call to @{}, which has no definition",
                        module.function(callee).name
                    )?;
                    location
                },
                | Self::StackDepthLimit(location) => {
                    f.write_str("the call stack exceeded its depth limit")?;
                    location
                },
                | Self::UnknownGlobal(global, location) => {
                    write!(
                        f,
                        "unresolved external object @{}",
                        module.global(global).name
                    )?;
                    location
                },
                | Self::StepLimit | Self::BadEntry(_) => return write!(f, "{self}"),
            };
            write!(
                f,
                " (in @{} at {})",
                module.function(location.func).name,
                location.inst
            )
        })
    }
}

impl fmt::Display for Trap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            | Self::UndefinedBehavior(kind, location) =>
                write!(f, "undefined behaviour: {kind} ({location})"),
            | Self::Unsupported(what, location) =>
                write!(f, "unsupported by the interpreter: {what} ({location})"),
            | Self::UnknownFunction(callee, location) =>
                write!(f, "call to {callee}, which has no definition ({location})"),
            | Self::StepLimit => f.write_str("the program exceeded its step limit"),
            | Self::UnknownGlobal(global, location) =>
                write!(f, "unresolved external object {global} ({location})"),
            | Self::StackDepthLimit(location) =>
                write!(f, "the call stack exceeded its depth limit ({location})"),
            | Self::BadEntry(error) => write!(f, "cannot run the entry function: {error}"),
        }
    }
}

/// The instruction that was executing when a run trapped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Location {
    pub(crate) func: FuncId,
    pub(crate) inst: Inst,
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "in {} at {}", self.func, self.inst)
    }
}

/// A kind of undefined behaviour the interpreter detects.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum UbKind {
    /// Poison in a parameter or return position requiring a defined value.
    Noundef,
    /// `brif` on a poison condition.
    BranchOnPoison,
    /// `switch` on a poison value.
    SwitchOnPoison,
    /// An integer division or remainder by zero.
    DivisionByZero,
    /// An integer division or remainder by poison.
    DivisionByPoison,
    /// `sdiv` or `srem` of the minimum value by -1, or of poison by -1.
    SignedDivisionOverflow,
    /// A memory access, copy, fill or free through a poison pointer, or of a
    /// poison size.
    PoisonAddress,
    /// A memory access through the null pointer.
    NullDereference,
    /// A memory access through a pointer that names no object, such as one
    /// made from an integer.
    NoProvenance,
    /// A memory access through a pointer to an object that was freed or
    /// whose function returned.
    DanglingPointer,
    /// A memory access that reaches outside its object.
    OutOfBounds,
    /// A memory access whose address is not a multiple of its alignment.
    MisalignedAccess,
    /// A store, copy or fill into a `constant` global.
    WriteToConstant,
    /// A load or store through a pointer to a function or a `va_list`
    /// cursor.
    NotData,
    /// A `copy` without `may_overlap` whose source and destination overlap.
    OverlappingCopy,
    /// `free` of a pointer that is not the start of a live heap object.
    InvalidFree,
    /// Execution reached `unreachable`.
    Unreachable,
    /// `call_indirect` through a pointer that is not a function's address.
    CallThroughNonFunction,
    /// `indirect_br` to an address that is not the address of one of the
    /// blocks it lists. GNU extension: GCC "Labels as Values" leaves a jump
    /// to any other address undefined.
    IndirectBranch,
    /// `call_indirect` with a signature that differs from the callee's.
    SignatureMismatch,
    /// `va_start` in a function that is not variadic.
    VaStartOutsideVariadic,
    /// A `va_list` operation on memory that holds no live cursor, or on a
    /// cursor whose function has returned.
    InvalidVaList,
    /// `va_arg` after the last variadic argument.
    VaArgPastEnd,
    /// `va_arg` of a type other than the argument's.
    VaArgTypeMismatch,
    /// A host function read poison where it needed a value, such as a
    /// `printf` argument or a string byte.
    PoisonInHostCall,
    /// `printf` ran out of arguments for its conversions.
    MissingFormatArgument,
    /// A stream argument that is not an open `FILE`, such as one already
    /// closed.
    /// C99: §7.19.3 paragraph 4, p. 264; PDF p. 276.
    InvalidStream,
    /// A comparison function of `qsort` or `bsearch` whose type is not
    /// `int (const void *, const void *)`, or one the host defines.
    /// C99: §7.20.5 paragraph 2, p. 318; PDF p. 330.
    InvalidComparison,
    /// `longjmp` with a buffer that holds no environment `setjmp` saved,
    /// or one whose function has returned since.
    /// C99: §7.13.2.1 paragraph 2, p. 244; PDF p. 256.
    InvalidJmpBuf,
    /// A byte input/output function on a wide-oriented stream, or a wide
    /// character one on a byte-oriented stream.
    /// C99: §7.19.2 paragraph 5, p. 265; PDF p. 277.
    StreamOrientation,
}

impl fmt::Display for UbKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            | Self::Noundef => "poison reached a noundef parameter or return",
            | Self::BranchOnPoison => "branch on poison",
            | Self::SwitchOnPoison => "switch on poison",
            | Self::DivisionByZero => "division by zero",
            | Self::DivisionByPoison => "division by poison",
            | Self::SignedDivisionOverflow => "signed division overflow",
            | Self::PoisonAddress => "poison used as an address or size",
            | Self::NullDereference => "null pointer dereference",
            | Self::NoProvenance => "access through a pointer that names no object",
            | Self::DanglingPointer => "access to a freed object",
            | Self::OutOfBounds => "out-of-bounds access",
            | Self::MisalignedAccess => "misaligned access",
            | Self::WriteToConstant => "write to a constant global",
            | Self::NotData => "data access to a function, label or va_list cursor",
            | Self::OverlappingCopy => "overlapping copy",
            | Self::InvalidFree => "free of a pointer that is not a live heap allocation",
            | Self::Unreachable => "reached unreachable",
            | Self::CallThroughNonFunction => "indirect call through a non-function pointer",
            | Self::IndirectBranch =>
                "computed goto to an address that is not a label of the executing function",
            | Self::SignatureMismatch => "indirect call with the wrong signature",
            | Self::VaStartOutsideVariadic => "va_start in a function that is not variadic",
            | Self::InvalidVaList => "va_list operation on an invalid va_list",
            | Self::VaArgPastEnd => "va_arg past the last argument",
            | Self::VaArgTypeMismatch => "va_arg of the wrong type",
            | Self::PoisonInHostCall => "poison passed to a host function",
            | Self::MissingFormatArgument => "printf has too few arguments",
            | Self::InvalidStream => "a stream argument that is not an open FILE",
            | Self::InvalidComparison => "a qsort or bsearch comparison function of the wrong type",
            | Self::InvalidJmpBuf =>
                "longjmp to an environment that no active setjmp invocation saved",
            | Self::StreamOrientation =>
                "a byte stream function on a wide-oriented stream, or a wide one on a \
                 byte-oriented stream",
        })
    }
}

/// Something the interpreter does not implement.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Unsupported {
    /// An `f80` or `f128` library function the host does not compute as
    /// glibc does.
    WideFloat,
    /// A `musttail` call whose callee could not take the caller's frame:
    /// an argument addresses one of the caller's objects, which the frame
    /// would free. It must not become an ordinary call.
    /// Clang extension: Clang Attributes Reference, `musttail`.
    MustTail,
    /// An object larger than [`Limits::max_object_size`] or than memory.
    ///
    /// [`Limits::max_object_size`]: super::Limits::max_object_size
    ObjectSize,
    /// More objects or addresses than the interpreter can number.
    AddressSpace,
    /// A `printf` or `scanf` conversion other than those the default host
    /// implements.
    FormatConversion,
    /// A field width over the host's bounded padding limit.
    FormatWidth,
    /// A post-ABI `va_start` in a module without a supported target.
    VaListTarget,
    /// A function that may return twice other than the `setjmp` family,
    /// such as `vfork` or one declared GNU `returns_twice`.
    ReturnsTwice,
    /// Inline assembly, whose machine code the interpreter cannot run.
    /// GNU extension: GCC manual, "Extended Asm".
    InlineAsm,
    /// Unwinding past a frame a C library function entered (an exit or
    /// signal handler, a `qsort` comparison), whose own frames the
    /// interpreter does not model; an `_Unwind_Context` other than the
    /// one the stop function was given; or a `resume` of an exception
    /// the unwinder did not unwind by force (`unwind.rs`).
    Unwinding,
    /// A `longjmp` out of a function `qsort` or `bsearch` called, or out of
    /// an exit handler or destructor.
    CallbackEscape,
    /// An exit handler the program does not define, such as a library
    /// function.
    HostExitHandler,
    /// A signal handler the program does not define.
    HostSignalHandler,
    /// A raised signal whose default action stops the process until
    /// another process continues it.
    StopSignal,
    /// A read of an empty pipe whose write end is open, or a write to a
    /// full one: no other process can drain or fill it, so the program
    /// would wait forever.
    PipeWait,
    /// A write to a pipe that no descriptor reads, which raises `SIGPIPE`
    /// and ends the program.
    PipeSignal,
    /// A load through a frame address, as `__builtin_frame_address` and
    /// `__builtin_return_address` above level 0 walk the frame-pointer
    /// chain: the interpreter's frames link no machine frames. GNU
    /// extension: GCC manual, "Return Address".
    FrameChain,
    /// `apply` of a function the program does not define, or of a nested
    /// function or one taking a vector in a YMM register, whose arguments
    /// GCC's block does not hold. GNU extension: GCC manual, "Constructing
    /// Calls".
    ApplyCallee,
    /// `apply_args`, `apply` or `apply_return` outside a post-ABI module
    /// for System V x86-64, whose registers the blocks hold.
    ApplyConvention,
    /// A named target instruction whose result the processor chooses, such
    /// as the approximate reciprocal `vrcpps`, `xgetbv` of a register the
    /// modeled processor lacks, or `rdrand` and `rdseed`, which it lacks.
    Intrinsic(crate::ir::Intrinsic),
    /// A decimal routine that rounds, while libgcc's decimal rounding mode
    /// is a number `__dfp_set_round` stored that names no mode: libgcc's
    /// routine would read past its rounding tables.
    DecimalRounding,
    /// A function of the floating-point environment (`<fenv.h>`), by its
    /// index in the host's list, which the interpreter does not model for
    /// binary types.
    /// C99: §7.6, p. 187; PDF p. 199.
    FloatingEnvironment(u8),
    /// A function of the floating-point environment, by its index in the
    /// host's list, on a host where the interpreter does not keep the
    /// environment: it computes with the processor's own floating unit, so
    /// only on x86-64 (`floating_environment.rs`).
    HostFloatingEnvironment(u8),
    /// An operation the interpreter computes only to nearest, run while the
    /// program's rounding mode is another (`floating_environment.rs`).
    /// C99: §7.6.3, pp. 193-194; PDF pp. 205-206.
    RoundingMode(&'static str),
    /// The exception flags read after an operation whose flags the
    /// interpreter does not model.
    /// C99: §7.6.2, pp. 190-192; PDF pp. 202-204.
    UnknownFlags(&'static str),
    /// `feenableexcept`, `FE_NOMASK_ENV` or another request to trap on a
    /// floating exception, which would raise `SIGFPE`.
    FloatingTrap,
    /// A constant rounding mode other than to nearest
    /// (`#pragma STDC FENV_ROUND`), where the interpreter does not keep the
    /// program's floating environment: on a host other than x86-64, such
    /// as the explorer's WebAssembly build.
    /// C23 (N3220): §7.6.2 paragraph 4, p. 213; PDF p. 226.
    ConstantRounding,
}

impl fmt::Display for Unsupported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            | Self::WideFloat => "an f80 or f128 library function",
            | Self::MustTail =>
                "a 'musttail' call whose argument addresses the calling function's frame",
            | Self::ObjectSize => "an object larger than the size limit",
            | Self::AddressSpace => "more objects or call sites than the interpreter can address",
            | Self::FormatConversion => "a printf or scanf conversion the host does not implement",
            | Self::FormatWidth => "a printf field width larger than the size limit",
            | Self::VaListTarget => "a target va_list in a module without a known target",
            | Self::ReturnsTwice => "a returns-twice function other than setjmp",
            | Self::InlineAsm =>
                "inline assembly, which only compiled code can run; compile it with -o instead",
            | Self::CallbackEscape =>
                "a longjmp out of a qsort or bsearch comparison or an exit handler",
            | Self::Unwinding =>
                "unwinding past a C library caller, an unknown _Unwind_Context, or a resume of an \
                 exception not unwound by force",
            | Self::HostExitHandler => "an exit handler the program does not define",
            | Self::HostSignalHandler => "a signal handler the program does not define",
            | Self::StopSignal => "a raised signal that stops the process",
            | Self::PipeWait => "a pipe read or write that would wait forever for another process",
            | Self::PipeSignal => "a write to a pipe without a reader, which raises SIGPIPE",
            | Self::FrameChain =>
                "a frame or return address of an outer frame (__builtin_frame_address or \
                 __builtin_return_address above level 0); compile it with -o instead",
            | Self::ApplyCallee =>
                "__builtin_apply of a function the program does not define, a nested function or \
                 one taking a 256-bit vector in a register; compile it with -o instead",
            | Self::ApplyConvention =>
                "__builtin_apply_args, __builtin_apply and __builtin_return outside the System V \
                 x86-64 calling convention",
            | Self::Intrinsic(intrinsic) if intrinsic.random().is_some() =>
                return write!(
                    f,
                    "the instruction {intrinsic}: the modeled processor has no random number \
                     generator; compile it with -o instead"
                ),
            | Self::Intrinsic(crate::ir::Intrinsic::Xgetbv) =>
                "xgetbv of an extended control register other than XCR0, which the modeled \
                 processor lacks; compile it with -o instead",
            | Self::Intrinsic(intrinsic) =>
                return write!(
                    f,
                    "the instruction {intrinsic}, whose result each processor approximates its \
                     own way; compile it with -o instead"
                ),
            | Self::DecimalRounding =>
                "a decimal floating operation in a rounding mode libgcc does not define \
                 (__dfp_set_round takes 0 to 4)",
            | Self::RoundingMode(operation) =>
                return write!(
                    f,
                    "{operation} in a rounding mode other than to nearest, which the interpreter \
                     computes only to nearest; compile it with -o instead"
                ),
            | Self::UnknownFlags(operation) =>
                return write!(
                    f,
                    "the floating exception flags after {operation}, whose flags the interpreter \
                     does not model; compile it with -o instead"
                ),
            | Self::ConstantRounding =>
                "a constant rounding mode other than to nearest (#pragma STDC FENV_ROUND), which \
                 the interpreter computes in only on an x86-64 host, with that processor's \
                 floating unit; on this host it computes to nearest only, so compile it with -o \
                 instead",
            | Self::FloatingTrap =>
                "a floating exception that traps (feenableexcept), which raises SIGFPE; compile it \
                 with -o instead",
            | Self::HostFloatingEnvironment(index) =>
                return write!(
                    f,
                    "{}, of the floating-point environment, which the interpreter keeps only on \
                     an x86-64 host, computing with that processor's floating unit; on this host \
                     it computes to nearest only, so compile it with -o instead",
                    super::host::FLOATING_ENVIRONMENT
                        .get(usize::from(*index))
                        .copied()
                        .unwrap_or("a function")
                ),
            | Self::FloatingEnvironment(index) =>
                return write!(
                    f,
                    "{}, of the floating-point environment, which the interpreter does not model; \
                     compile it with -o instead",
                    super::host::FLOATING_ENVIRONMENT
                        .get(usize::from(*index))
                        .copied()
                        .unwrap_or("a function")
                ),
        })
    }
}

/// Why the entry function could not be called.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EntryError {
    /// No function has the entry's name.
    NotFound,
    /// The entry function is declared but not defined.
    NotDefined,
    /// The arguments do not match the entry's parameters in number or kind.
    Arguments,
    /// A global is larger than the interpreter allows an object to be.
    GlobalTooLarge,
    /// The module has file-scope assembly, which may define symbols or
    /// code the interpreter cannot see.
    ModuleAsm,
    /// The module defines an interrupt handler. GNU extension: GCC manual,
    /// "x86 Function Attributes".
    InterruptHandler,
    /// The module defines a naked function. GNU extension: GCC manual,
    /// "x86 Function Attributes".
    NakedFunction,
}

impl fmt::Display for EntryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            | Self::NotFound => "no function has its name",
            | Self::NotDefined => "it has no body",
            | Self::Arguments => "the arguments do not match its parameters",
            | Self::GlobalTooLarge => "a global is larger than the interpreter allows",
            | Self::ModuleAsm =>
                "the module has file-scope assembly, which the interpreter cannot run; compile it \
                 with -o instead",
            | Self::InterruptHandler =>
                "the module defines an interrupt service routine, which only the processor can \
                 enter; compile it with -o instead",
            | Self::NakedFunction =>
                "the module defines a naked function, whose body assumes the machine's registers \
                 and stack; compile it with -o instead",
        })
    }
}

/// A trap before the main loop knows where it happened; `Machine::trap`
/// adds the location.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fault {
    Ub(UbKind),
    Unsupported(Unsupported),
    /// The host does not provide the function the instruction calls.
    UnknownFunction,
    /// The module declares the object but supplies no storage for it.
    UnknownGlobal(GlobalId),
    StackDepthLimit,
    /// A trap inside a function the C library called back, such as a
    /// `qsort` comparison, which already knows its location.
    Nested(Trap),
}

impl From<UbKind> for Fault {
    fn from(kind: UbKind) -> Self {
        Self::Ub(kind)
    }
}
