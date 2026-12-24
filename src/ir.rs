//! The bcc IR: the representation between semantic analysis and the back
//! ends. A [`Module`] holds functions, globals and interned call signatures in
//! one `'ir` arena. A defined [`Function`] has a [`Body`]: a control-flow
//! graph of blocks in SSA form, where blocks take typed parameters and every
//! branch passes matching arguments, in place of phi nodes. Each block holds
//! its instructions in program order; the entry block's parameters are the
//! function's parameters. Values are dense `u32` entities, instruction
//! records are 16 bytes, and longer operand lists live in a per-function
//! pool. Memory is explicit: stack slots, loads and stores ordered by their
//! position, and aggregates that are never values. Address-taken blocks have
//! labels, which `block_addr` and relocations name and an `indirect_br`
//! targets, so renumbering never invalidates a block address. The IR follows
//! LLVM's poison semantics without `undef`.
//!
//! A [`FunctionBuilder`] appends instructions, [`Module`]'s `Display` prints
//! the textual form, [`parse_module`] reads it back, [`verify_module`] checks
//! the invariants passes rely on, and [`DominatorTree`] computes dominance
//! over a [`ControlFlowGraph`].
//!
//! For `int add(int a, int b) { return a + b; }`, lowering declares `@add`
//! with the signature `(i32, i32) -> i32`, creates the entry block with
//! parameters `v0` and `v1`, inserts `v2 = iadd.i32 nsw v0, v1` and ends the
//! block with `return v2`:
//!
//! ```text
//! function @add(i32, i32) -> i32 external {
//! block0(v0: i32, v1: i32):
//!     v2 = iadd.i32 nsw v0, v1
//!     return v2
//! }
//! ```
//!
//! Read [`Module`], [`Function`], [`Body`] and [`InstData`] first, then
//! [`FunctionBuilder`] to see how bodies grow, and `verifier.rs` for the rules
//! every body keeps.
//!
//! - Representation: `entities.rs` defines the `u32` entities and their dense
//!   tables; `types.rs` the value types; `instructions.rs` the opcodes, the
//!   instruction record and its flags; `intrinsics.rs` the named target
//!   instructions; `function.rs` a function body and its queries; `module.rs`
//!   signatures, globals, symbols and result types; `debug_info.rs` the source
//!   locations and scopes `-g` keeps beside them.
//! - Construction: `builder.rs` builds a body one instruction at a time.
//! - Textual form: `printer.rs` writes it; `parser.rs` reads it, with
//!   `parser/lexer.rs` splitting it into tokens.
//! - Analysis and checking: `cfg.rs` computes predecessors and successors;
//!   `dominators.rs` reverse post-order and the dominator tree; `verifier.rs`
//!   checks a module and reports structured errors; `split_stack.rs` decides
//!   which functions `-fsplit-stack` checks.
//! - `tests.rs` and `tests/` exercise each of these.
//!
//! The IR is not a C translation phase. Where one of its rules exists because
//! of C, such as `nsw` for signed overflow, the item that states it cites the
//! clause.

// Representation
mod bits;
mod debug_info;
mod entities;
mod function;
mod inline_asm;
mod instructions;
mod intrinsics;
mod module;
mod types;

// Construction
mod builder;

// Textual form
mod parser;
mod printer;

// Analysis and checking
mod cfg;
mod dominators;
mod split_stack;
mod verifier;

pub(crate) use bits::{
    bit_unary,
    unsigned_overflow,
};
pub(crate) use builder::FunctionBuilder;
pub(crate) use cfg::ControlFlowGraph;
pub(crate) use debug_info::{
    DebugEncoding,
    DebugEnumerator,
    DebugInfo,
    DebugLanguage,
    DebugLevel,
    DebugMember,
    DebugQualifier,
    DebugRecord,
    DebugTypeData,
    DebugUnit,
    DeclaredVariable,
    GlobalVariable,
    LexicalBlock,
    PRODUCER,
    Scope,
    SourceLocation,
    Subprogram,
    Variable,
    VariablePlace,
};
pub(crate) use dominators::DominatorTree;
pub(crate) use entities::{
    AccessTag,
    AsmId,
    Block,
    BlockLabel,
    ConstId,
    DebugFile,
    DebugLoc,
    DebugScope,
    DebugType,
    DebugVariable,
    Entity,
    FuncId,
    GlobalId,
    Inst,
    SigId,
    StackSlot,
    Table,
    Value,
};
pub(crate) use function::{
    Body,
    SlotGuard,
    SlotScope,
    StackSlotData,
    ValueData,
    ValueDef,
    stack_protection,
};
pub(crate) use inline_asm::{
    AsmClobbers,
    AsmConstraint,
    AsmOperand,
    CONDITIONS as ASM_CONDITIONS,
    InlineAsm,
    TemplatePiece as AsmTemplatePiece,
    X87Fault,
    X87Place,
    X87Plan,
    X87Use,
    template_pieces as asm_template_pieces,
};
pub(crate) use instructions::{
    Align,
    AtomicOp,
    Bits64,
    BlockCall,
    BlockList,
    CaseList,
    FloatCC,
    InstData,
    InstFlags,
    IntCC,
    MemFlags,
    MemoryOrder,
    ObjectSizeQuery,
    Opcode,
    TRAMPOLINE_SIZE,
    TailCall,
    ValueList,
};
pub(crate) use intrinsics::{
    FixedRegisters,
    Intrinsic,
    IntrinsicOperand,
};
pub(crate) use module::{
    AggregateFlags,
    AggregateLayout,
    AggregateParam,
    AggregateScalar,
    DllStorage,
    ExtendedParam,
    Extension,
    FirstMember,
    Global,
    GlobalDecl,
    GlobalInit,
    InitFunction,
    InitKind,
    InlineControl,
    Linkage,
    ParamAbi,
    Relocation,
    RelocationTarget,
    ResultRegisters,
    Signature,
    Symbol,
    SymbolAttributes,
    Visibility,
    same_aggregates_but_pieces,
    valid_section_name,
};
pub(crate) use parser::{
    ParseError,
    ParseErrorKind,
    parse_module,
};
pub(crate) use split_stack::{
    LARGE_FRAME,
    SplitStackRefusal,
    ifunc_resolvers,
    split_stack,
};
pub(crate) use types::Type;
pub(crate) use verifier::{
    EntityKind,
    Location,
    Profile,
    VerifierError,
    VerifierErrorKind,
    verify_function,
    verify_module,
};

use crate::util::bump::{
    ArenaMap,
    ArenaVec,
    Bump,
};

/// A translation unit's IR: its functions, globals and interned signatures,
/// and the target they are for. Everything it holds lives in its `'ir` arena.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent option that back ends read on its own."
)]
pub(crate) struct Module<'ir> {
    arena:                 &'ir Bump,
    triple:                &'ir str,
    data_layout:           &'ir str,
    /// Whether ABI lowering has run.
    profile:               Profile,
    functions:             Table<'ir, FuncId, Function<'ir>>,
    globals:               Table<'ir, GlobalId, Global<'ir>>,
    signatures:            Table<'ir, SigId, Signature<'ir>>,
    signature_ids:         ArenaMap<'ir, Signature<'ir>, SigId>,
    /// Functions and globals share one namespace.
    symbols:               ArenaMap<'ir, &'ir str, Symbol>,
    /// Functions run before or after the program's entry, in this order of
    /// registration; back ends sort them by priority.
    init_functions:        ArenaVec<'ir, InitFunction>,
    /// File-scope assembly blocks, in source order, each passed to the
    /// assembler verbatim before any function or global.
    asm_blocks:            ArenaVec<'ir, &'ir str>,
    /// The general registers that hold GNU global register variables,
    /// which no function of the module may use for anything else.
    fixed_registers:       FixedRegisters,
    /// The library functions a back end may recognize by name in the
    /// module's functions and replace or transform.
    library_builtins:      crate::configuration::LibraryBuiltins<'ir>,
    /// Whether an object may live at address 0, so a back end must not
    /// take a dereference to prove a pointer non-null
    /// (`-fno-delete-null-pointer-checks`).
    null_pointer_is_valid: bool,
    /// Signaling NaNs are kept apart from quiet ones (`-fsignaling-nans`),
    /// so a back end keeps floating operations with their exceptions.
    signaling_nans:        bool,
    /// The program may read the floating exception flags or change the
    /// rounding mode; see [`Module::floating_environment_access`].
    floating_environment:  bool,
    /// The program may change the rounding mode where the floating
    /// environment is accessible: `#pragma STDC FENV_ACCESS ON` somewhere
    /// in the unit or `-frounding-math`; see
    /// [`Module::dynamic_rounding`].
    dynamic_rounding:      bool,
    /// Another module may define the default-visibility symbols this one
    /// defines; see [`Module::set_preemptible_definitions`].
    preemptible:           bool,
    /// The parts of IEC 60559 semantics the program gives up
    /// (`-ffast-math` and its relatives), which the LLVM back end gives
    /// LLVM as fast-math flags; the other back ends keep the semantics.
    fast_math:             crate::configuration::FastMathFlags,
    /// `-fnon-call-exceptions`: a trapping instruction may unwind, so the
    /// inliner leaves the calls a `try` guards alone (`optimizer/inline.rs`).
    non_call_exceptions:   bool,
    /// Code uses general registers alone (`-mgeneral-regs-only`), which the
    /// back ends keep it to and which lowering's check for floating values
    /// has made possible.
    general_regs_only:     bool,
    /// The processor has user interrupts (`-muintr`), so an interrupt handler
    /// returns with `uiret`.
    user_interrupts:       bool,
    /// The descriptors of the functions' `asm` instructions.
    inline_asm:            Table<'ir, AsmId, InlineAsm<'ir>>,
    /// What `-g` asks a back end to describe; empty without it.
    debug_info:            DebugInfo<'ir>,
}

/// A function of a module. It is defined if it has a body.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact about the function."
)]
pub(crate) struct Function<'ir> {
    pub(crate) name:               &'ir str,
    pub(crate) signature:          SigId,
    pub(crate) linkage:            Linkage,
    pub(crate) body:               Option<Body<'ir>>,
    /// Alias target, section and retention requests.
    pub(crate) attributes:         SymbolAttributes<'ir>,
    /// A requested minimum alignment of the function's code.
    pub(crate) align:              Option<Align>,
    /// A call may return a second time, after a `longjmp` restores the
    /// environment it saved (`setjmp`, `vfork`, GNU `returns_twice`). The
    /// optimizer does not inline across such frames, the LLVM back end
    /// marks the declaration and its calls `returns_twice`, and the native
    /// back end marks its calls and gives every value live across one a
    /// spill slot of its own. C99: §7.13.2.1 paragraph 4, p. 244; PDF p.
    /// 256.
    pub(crate) returns_twice:      bool,
    /// No call of the function unwinds (GNU `nothrow`, and `const` or
    /// `pure` under Clang's rules), recorded only under `-fexceptions`,
    /// where it matters: the inliner gives a copied call of it no unwind
    /// edge, and the LLVM back end marks it `nounwind`, as Clang does.
    /// GNU extension: GCC manual, "Common Function Attributes", `nothrow`.
    pub(crate) nothrow:            bool,
    /// The function has an `apply_args` and its C definition no prototype
    /// (an old-style `()` or identifier list), so a correct call may pass
    /// it arguments the signature does not name, in registers only the
    /// machine knows. The native back end saves the registers themselves;
    /// the LLVM back end, which fills the block from the signature's
    /// parameters, refuses the function. Lowering records the fact only
    /// beside an `apply_args`, the one operation that reads such arguments.
    /// C99: §6.5.2.2 paragraph 6, p. 71; PDF p. 83.
    /// GNU extension: GCC manual, "Constructing Calls".
    pub(crate) unprototyped:       bool,
    /// Whether calls may, must or must not be expanded inline.
    pub(crate) inlining:           InlineControl,
    /// GNU `no_stack_protector`: no stack protector, whatever the options ask.
    pub(crate) no_stack_protector: bool,
    /// GNU `stack_protect`: a guard under `-fstack-protector` and its
    /// relatives whatever the function's objects, and the only guarded
    /// functions under `-fstack-protector-explicit`.
    pub(crate) stack_protect:      bool,
    /// GNU `no_split_stack`: no stack-limit check under `-fsplit-stack`
    /// ([`split_stack`]).
    pub(crate) no_split_stack:     bool,
    /// GNU `no_instrument_function`: `-pg` leaves this function alone, as
    /// lowering leaves it without `-finstrument-functions`' calls.
    pub(crate) no_instrument:      bool,
    /// GNU `no_sanitize`: the sanitizers that leave this function alone.
    pub(crate) no_sanitize:        NoSanitize,
    /// For the private copy of an `always_inline` inline-only definition,
    /// the external function it copies. Direct calls name the copy so that
    /// bcc's optimizer, interpreter and native back end expand or run it;
    /// the LLVM back end instead emits the body as that function's
    /// `available_externally` definition and redirects the copy's uses to
    /// it, as Clang does, so LLVM's inliner decides as for Clang (a
    /// recursive body is not inline viable and calls the external
    /// definition). C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
    pub(crate) inline_copy_of:     Option<&'ir str>,
    /// How the machine enters and leaves the function.
    pub(crate) entry:              EntryConvention,
    /// x86 `target`: the features this function's code may use, where they
    /// differ from the command line's. The inliner expands only a callee
    /// whose features the caller has, and the LLVM back end gives them to
    /// LLVM as the function's own. GNU extension: GCC manual, "x86 Function
    /// Attributes", `target`.
    pub(crate) target:             Option<crate::target::CodeFeatures>,
}

/// How the machine enters and leaves a function, beyond the signature the
/// target's C convention gives it. GNU extension: GCC manual, "x86 Function
/// Attributes" (`interrupt`, `no_caller_saved_registers`, `naked`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum EntryConvention {
    /// The target's C convention.
    #[default]
    C,
    /// An interrupt or exception handler, which the processor enters without
    /// a return address. Its first parameter is the address of the frame the
    /// processor pushed; a second one, in an exception handler, is the error
    /// code pushed below that frame. It preserves every register, and clears
    /// the direction flag, and returns with `iretq` (`uiret` when the module
    /// has user interrupts), past the error code.
    Interrupt,
    /// The C convention, but the function preserves every register it does
    /// not return a value in.
    PreserveRegisters,
    /// No prologue or epilogue: the function's body is all of its code.
    Naked,
}

impl EntryConvention {
    /// The keyword of the IR's text form.
    pub(crate) const fn keyword(self) -> Option<&'static str> {
        match self {
            | Self::C => None,
            | Self::Interrupt => Some("interrupt"),
            | Self::PreserveRegisters => Some("preserve_registers"),
            | Self::Naked => Some("naked"),
        }
    }
}

// Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
mod tests;

/// The sanitizers a function's `no_sanitize` attribute turns off.
/// GNU extension: GCC manual, "Common Function Attributes".
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct NoSanitize {
    pub(crate) address: bool,
    pub(crate) thread:  bool,
}
