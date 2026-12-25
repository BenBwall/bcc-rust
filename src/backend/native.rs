//! The native x86-64 back end: post-ABI bcc IR to AT&T assembly, or to ELF
//! and COFF objects encoded in process (the default for Windows targets,
//! opt-in for Linux). Bundled clang assembles the text path and links both
//! paths. See `docs/design/native-backend.md` for the System V and Win64
//! conventions and the staged implementation.
//!
//! [`emit_assembly`] first checks that the back end supports everything
//! the module uses (`support.rs`), so a module is compiled whole or refused
//! with a diagnostic, never compiled wrongly. Then, one function at a time
//! in a scratch arena reset between functions, it selects machine
//! instructions over virtual registers (`isel.rs`), allocates registers
//! with linear scan (`regalloc.rs`), lays out the frame (`frame.rs`) and
//! writes the text (`emit.rs`). Globals follow the functions.
//!
//! For `int add(int a, int b) { return a + b; }` on System V, selection
//! produces `mov %v0 ← %rdi; mov %v1 ← %rsi; mov %v2 ← %v0; add %v2, %v1;
//! mov %rax ← %v2; ret`; the allocator's hints put `%v0` and `%v2` in
//! `%rdi` and `%v1` in `%rsi`, the rewrite deletes the copies between equal
//! registers, and the text is `addl %esi, %edi; movq %rdi, %rax; retq`.
//!
//! Read [`emit_assembly`], then `isel.rs`, `regalloc.rs`, `frame.rs` and
//! `emit.rs`.
//!
//! - Contract: `support.rs` (what stage 1 compiles), `conv.rs` (the two
//!   conventions' registers).
//! - Machine IR: `mir.rs`.
//! - Passes: `isel.rs` with `isel/`, `regalloc.rs` with `regalloc/`,
//!   `frame.rs`.
//! - Output: `emit.rs` (shared listing), `debug_info.rs` with `debug_info/`
//!   (DWARF for `-g` on ELF), `object.rs` with `object/` (ELF and COFF
//!   encoding, relaxation, unwind and line tables), `driver.rs` (the object
//!   writer choice, output and linking).
//! - `tests.rs` and `tests/`: selection, allocation and end-to-end tests.
//!
//! The back end is not a C translation phase; it implements the target ABIs
//! the files cite.

// Contract
mod conv;
mod support;

// Machine IR
mod mir;

// Passes
mod frame;
mod isel;
mod regalloc;

// Output
mod debug_info;
#[cfg(feature = "native")]
mod driver;
mod emit;
mod object;

use std::{
    cell::Cell,
    fmt,
};

#[cfg(feature = "native")]
pub(crate) use driver::{
    ObjectWriter,
    RequestedWriter,
    assemble,
    build,
    build_object,
    needs_atomic_runtime,
    object_writer,
};
pub(crate) use emit::ListingLine;
pub(crate) use mir::InstSource;
pub(crate) use object::FunctionCode;
pub(crate) use support::Unsupported;

use self::{
    conv::CallConv,
    debug_info::DebugWriter,
    emit::{
        Emitter,
        LineCounter,
        ListingRecorder,
        Unwind,
    },
    frame::Frame,
    support::Construct,
};
use crate::{
    ir::{
        DllStorage,
        Entity as _,
        Linkage,
        Module,
        Symbol,
        Visibility,
    },
    target::{
        CodeOptions,
        Relocation,
        Target,
    },
    util::bump::Bump,
};

/// Symbols the back end calls or reads on its own (`_tls_index` is the
/// Windows image's TLS index); a module may not define them internally,
/// since those references would bind to its definition.
pub(crate) const RUNTIME_SYMBOLS: [&str; 69] = [
    "memmove",
    // The stack protector's failure routine (`frame::stack_protected`).
    "__stack_chk_fail",
    "__main",
    "___chkstk_ms",
    "__chkstk",
    "fmod",
    "fmodf",
    "fmodl",
    "fmodf128",
    "__divti3",
    "__udivti3",
    "__modti3",
    "__umodti3",
    "__floattisf",
    "__floattidf",
    "__floattixf",
    "__floattitf",
    "__floatuntisf",
    "__floatuntidf",
    "__floatuntixf",
    "__floatuntitf",
    "__fixsfti",
    "__fixdfti",
    "__fixxfti",
    "__fixtfti",
    "__fixunssfti",
    "__fixunsdfti",
    "__fixunsxfti",
    "__fixunstfti",
    "__addtf3",
    "__subtf3",
    "__multf3",
    "__divtf3",
    "__eqtf2",
    "__netf2",
    "__lttf2",
    "__letf2",
    "__gttf2",
    "__getf2",
    "__unordtf2",
    "__extendsftf2",
    "__extenddftf2",
    "__extendxftf2",
    "__trunctfsf2",
    "__trunctfdf2",
    "__trunctfxf2",
    "__floatsitf",
    "__floatunsitf",
    "__floatditf",
    "__floatunditf",
    "__fixtfsi",
    "__fixunstfsi",
    "__fixtfdi",
    "__fixunstfdi",
    "_tls_index",
    // libatomic, for `i128` and byte-buffer atomic operations.
    "__atomic_load",
    "__atomic_store",
    "__atomic_exchange",
    "__atomic_compare_exchange",
    "__atomic_load_16",
    "__atomic_store_16",
    "__atomic_exchange_16",
    "__atomic_compare_exchange_16",
    "__atomic_fetch_add_16",
    "__atomic_fetch_sub_16",
    "__atomic_fetch_and_16",
    "__atomic_fetch_or_16",
    "__atomic_fetch_xor_16",
    "__atomic_fetch_nand_16",
];

/// Whether the module defines `symbol`: a function body, a global's
/// initializer, an alias, which names a definition, or a GNU indirect
/// function, which its resolver chooses.
pub(crate) fn defines(module: &Module<'_>, symbol: Symbol) -> bool {
    match symbol {
        | Symbol::Function(func) => {
            let function = module.function(func);
            function.body.is_some()
                || function.attributes.alias.is_some()
                || function.attributes.ifunc.is_some()
        },
        | Symbol::Global(global) => {
            let global = module.global(global);
            global.init.is_some() || global.attributes.alias.is_some()
        },
    }
}

/// Whether ELF code may reach `symbol` at a link-time offset from itself,
/// PC-relative, rather than through its GOT entry or PLT stub. The module
/// must define it. In an executable that suffices, since the executable's
/// definitions come first in symbol lookup. In a shared library (`pic`) a
/// default-visibility symbol stays preemptible: the executable or a library
/// loaded before this one may define the same name, and every reference
/// must then bind to that definition. Internal symbols and hidden or
/// protected ones cannot be preempted. GCC and Clang decide the same way
/// (Clang's `shouldAssumeDSOLocal`); there a weak definition is preemptible
/// too. A GNU indirect function (`ifunc`) has no address until the
/// dynamic linker runs its resolver, so code reaches it through the GOT
/// and PLT, where an `R_X86_64_IRELATIVE` relocation puts the resolver's
/// choice, in every unit alike: a unit that only declares it reads its
/// address from the GOT, which GNU ld fills with the chosen function, and
/// so does initialized data, while a PC-relative reference would see the
/// PLT entry the linker makes, and the addresses would differ. LLD makes
/// that PLT entry canonical; GNU ld does not, in a position-independent
/// executable. Clang and GCC reference an indirect function the unit
/// defines PC-relative in an executable, so their own programs compare two
/// addresses of it unequal when GNU ld links them.
/// System V gABI, "Symbol Table", symbol visibility; psABI §3.5.4 "Data
/// Objects" and §3.5.5 "Function Calls"; GNU extension: GCC manual, "Common
/// Function Attributes", ifunc.
pub(crate) fn binds_locally(module: &Module<'_>, symbol: Symbol, pic: bool) -> bool {
    if !defines(module, symbol) {
        return false;
    }
    if matches!(symbol, Symbol::Function(func) if module.function(func).attributes.ifunc.is_some())
    {
        return false;
    }
    let linkage = match symbol {
        | Symbol::Function(func) => module.function(func).linkage,
        | Symbol::Global(global) => module.global(global).linkage,
    };
    !pic || linkage == Linkage::Internal
        || module.symbol_attributes(symbol).visibility != Visibility::Default
}

/// Whether code on `target` reaches `symbol` through a pointer-sized
/// constant holding its address, as Clang does on COFF: the import address
/// table entry `__imp_name` of a `dllimport` declaration, which the loader
/// fills in, or else a `.refptr` stub for a weak declaration, whose address
/// may be null, and on MinGW for a global the module does not define, which
/// may be a DLL's data. LLD's MinGW auto-import then relocates the stub's
/// 64-bit address when the DLL loads, wherever it lies; a 32-bit
/// RIP-relative reference to the data itself could not reach a DLL loaded
/// more than 2 GiB from the executable. Microsoft's linker does not
/// auto-import, so on MSVC such data needs `__declspec(dllimport)`, and an
/// undefined global is otherwise addressed directly, as Clang addresses it.
/// A hidden or protected global is the module's own, never a DLL's, so on
/// MinGW too it is addressed directly unless it is a weak declaration, as
/// Clang's `shouldAssumeDSOLocal` decides.
/// LLD: "MinGW auto-import"; Microsoft Learn, "PE Format", base relocations,
/// and "dllexport, dllimport".
pub(crate) fn through_stub(module: &Module<'_>, target: Target, symbol: Symbol) -> bool {
    match target {
        | Target::LinuxGnu | Target::LinuxMusl | Target::Wasm32Unknown | Target::Wasm32Wasi =>
            false,
        | Target::WindowsMsvc => imported(module, symbol) || weak_declaration(module, symbol),
        | Target::WindowsGnu =>
            imported(module, symbol)
                || weak_declaration(module, symbol)
                || matches!(symbol, Symbol::Global(global)
                    if !defines(module, symbol)
                        && !module.global(global).thread_local
                        && module.symbol_attributes(symbol).visibility == Visibility::Default),
    }
}

/// Whether `symbol` is a `dllimport` declaration, which code reaches only
/// through its import address table entry `__imp_name`.
/// MSVC extension: Microsoft Learn, "dllexport, dllimport".
pub(crate) fn imported(module: &Module<'_>, symbol: Symbol) -> bool {
    module.symbol_attributes(symbol).dll == DllStorage::Import && !defines(module, symbol)
}

/// Whether `symbol` is a weak declaration, which may stay undefined. An
/// ordinary symbol's address is then null; ELF thread-local declarations
/// instead resolve to offset zero from the thread base.
/// GNU extension: GCC manual, "Common Function Attributes", weak.
pub(crate) fn weak_declaration(module: &Module<'_>, symbol: Symbol) -> bool {
    let linkage = match symbol {
        | Symbol::Function(func) => module.function(func).linkage,
        | Symbol::Global(global) => module.global(global).linkage,
    };
    linkage == Linkage::Weak && !defines(module, symbol)
}

/// Writes the module's assembly for `target` with the default code
/// options, or refuses it.
pub(crate) fn emit_assembly<'m>(
    module: &'m Module<'_>,
    target: Target,
    out: &mut dyn fmt::Write,
) -> Result<(), NativeError<'m>> {
    emit_assembly_with(module, target, CodeOptions::default(), out)
}

/// Writes the module's assembly for `target` with the relocation and TLS
/// models of `code`, or refuses it. Code for an executable (`-fpie`, the
/// default, or `-fno-pic`) reaches the module's own definitions
/// PC-relative; `-fpic` and `-fPIC` code, which a shared library can
/// contain, reaches only the symbols that [`binds_locally`] so.
pub(crate) fn emit_assembly_with<'m>(
    module: &'m Module<'_>,
    target: Target,
    code: CodeOptions,
    out: &mut dyn fmt::Write,
) -> Result<(), NativeError<'m>> {
    emit(module, target, code, out, |_, _| {}, None)
}

/// Writes the module's assembly as [`emit_assembly_with`] does, also telling
/// `listing` what each line of a function's code is for, so a reader of the
/// listing can follow it back to the IR. Recording is what changes here: the
/// listing is the same, as nothing that decides what code to generate reads
/// what was recorded.
pub(crate) fn emit_assembly_listing<'m>(
    module: &'m Module<'_>,
    target: Target,
    code: CodeOptions,
    out: &mut dyn fmt::Write,
    listing: &mut dyn FnMut(ListingLine),
) -> Result<(), NativeError<'m>> {
    emit(module, target, code, out, |_, _| {}, Some(listing))
}

/// Writes the module's assembly as [`emit_assembly_with`] does, letting
/// `adjust` change each function's allocation before the rewrite (the tests
/// put every value in a spill slot this way), and telling `listing`, if any,
/// what each line of a function's code is for.
fn emit<'m>(
    module: &'m Module<'_>,
    target: Target,
    code: CodeOptions,
    out: &mut dyn fmt::Write,
    adjust: impl Fn(&mir::MFunction<'_>, &mut regalloc::Allocation<'_>),
    listing: Option<&mut dyn FnMut(ListingLine)>,
) -> Result<(), NativeError<'m>> {
    if !module.triple().is_empty() && Target::parse(module.triple()) != Some(target) {
        return Err(NativeError::TargetMismatch {
            module:    module.triple(),
            requested: target.triple(),
        });
    }
    // The listing writes each operand in AT&T syntax, which an Intel
    // template (`-masm=intel`, whose `{att|intel}` alternative lowering
    // chose) would read in the wrong order and form.
    if code.intel_syntax && module.has_inline_asm() {
        return Err(NativeError::IntelInlineAsm);
    }
    if target.is_wasm() {
        return Err(NativeError::WasmTarget);
    }
    let pic = matches!(target, Target::LinuxGnu | Target::LinuxMusl)
        && matches!(code.relocation(target), Relocation::Pic(_));
    // `-fcf-protection` asks for `endbr64` at every indirect branch target
    // and a shadow-stack note, which this back end does not write: refused
    // by name rather than ignored.
    if code.hardening.branch_protection || code.hardening.return_protection {
        return Err(Unsupported {
            function:  None,
            construct: Construct::ControlFlowProtection,
        }
        .into());
    }
    // Split stacks need glibc's stack limit in the thread control block
    // and libgcc's `__morestack`; the command line refuses the option for
    // the other targets first.
    if code.hardening.split_stack && target != Target::LinuxGnu {
        return Err(Unsupported {
            function:  None,
            construct: Construct::SplitStackTarget,
        }
        .into());
    }
    let stubs = Bump::new();
    let references = support::GlobalReferences::collect(module, &stubs);
    support::check_module(
        module,
        target,
        &references,
        (code.x86_features.avx(), code.x86_features.avx512()),
    )?;
    // The personality finds a landing pad through the frame's unwind
    // table, so a unit with landing pads keeps its tables, as
    // `-fexceptions` does on the command line.
    if code.omit_unwind_tables
        && let Some((_, function)) = module.functions().find(|(_, function)| {
            function
                .body
                .as_ref()
                .is_some_and(crate::ir::Body::has_landing_pads)
        })
    {
        return Err(Unsupported {
            function:  Some(function.name),
            construct: Construct::LandingPadsWithoutTables,
        }
        .into());
    }
    let conv = CallConv::of(target);
    // DWARF on ELF only: CodeView, which Windows debuggers read, is not
    // written.
    let debug_arena = Bump::new();
    let debug = if code.debug_info && matches!(target, Target::LinuxGnu | Target::LinuxMusl) {
        DebugWriter::new(module, compilation_directory(&debug_arena), &debug_arena)
    } else {
        None
    };
    let track_sources = listing.is_some() || debug.is_some();
    let lines = Cell::new(0);
    let mut counter;
    let out: &mut dyn fmt::Write = if listing.is_some() {
        counter = LineCounter { out, lines: &lines };
        &mut counter
    } else {
        out
    };
    let mut emitter = Emitter::new(module, target, pic, out, &stubs);
    if code.relocation(target) == Relocation::Static {
        emitter.absolute_personality();
    }
    if code.hardening.split_stack {
        emitter.split_stack();
    }
    // Without unwind tables, GCC and Clang still give a debugger the
    // call-frame information, in `.debug_frame`; there is no DWARF on COFF.
    if code.omit_unwind_tables {
        emitter.unwind(if debug.is_some() {
            Unwind::DebugFrame
        } else {
            Unwind::None
        });
    }
    if let Some(debug) = debug {
        emitter.describe(debug);
    }
    if let Some(listing) = listing {
        emitter.record_listing(ListingRecorder {
            lines: &lines,
            listing,
        });
    }
    emitter.intel_syntax = code.intel_syntax;
    emitter.header()?;
    let mut scratch = Bump::new();
    let indirect_returns_twice = module.returns_twice_escapes();
    let resolvers = crate::ir::ifunc_resolvers(module, &stubs);
    for (id, function) in module.functions() {
        let Some(body) = &function.body else { continue };
        {
            let arena = &scratch;
            let mut func = isel::select(
                module,
                function,
                body,
                target,
                isel::SelectOptions {
                    pic,
                    tls_model: code.tls_model,
                    indirect_returns_twice,
                    track_sources,
                    keep_frame_pointer: code.hardening.keep_frame_pointer,
                    stack_protector: code.hardening.stack_protector,
                    jump_tables: !code.no_jump_tables,
                    split_stack: code.hardening.split_stack && !resolvers[id.index()],
                    avx: function
                        .target
                        .map_or(code.x86_features.avx(), |features| features.avx()),
                    avx512: function
                        .target
                        .map_or(code.x86_features.avx512(), |features| features.avx512()),
                    fma: function
                        .target
                        .map_or(code.x86_features.fma(), |features| features.fma()),
                },
                arena,
            )
            .map_err(|construct| Unsupported {
                function: Some(function.name),
                construct,
            })?;
            if module.general_regs_only() && func.uses_floating_registers() {
                return Err(Unsupported {
                    function:  Some(function.name),
                    construct: Construct::FloatingRegisters,
                }
                .into());
            }
            let mut allocation = regalloc::allocate(&mut func, conv, arena);
            adjust(&func, &mut allocation);
            regalloc::rewrite(&mut func, &allocation, arena);
            let frame = Frame::layout(&func, &allocation, conv, arena).map_err(|construct| {
                Unsupported {
                    function: Some(function.name),
                    construct,
                }
            })?;
            emitter.function(id, &func, &frame, arena)?;
        }
        scratch.reset();
    }
    emitter.globals(&references)?;
    emitter.debug_sections()?;
    Ok(())
}

/// The working directory, which `DW_AT_comp_dir` records and relative source
/// names are relative to; empty if it cannot be read.
fn compilation_directory(arena: &Bump) -> &str {
    std::env::current_dir().map_or("", |path| arena.alloc_str(&path.to_string_lossy()))
}

/// Each function's machine code, instruction by instruction, from the
/// module's assembly for an ELF target, encoded as `--native-object` would.
/// A listing the encoder does not handle, such as one with file-scope
/// assembly, is refused with the encoder's reason.
pub(crate) fn machine_code<'a>(
    assembly: &'a str,
    arena: &'a Bump,
) -> Result<&'a [FunctionCode<'a>], &'static str> {
    object::functions(assembly, arena).map_err(|error| error.0)
}

/// The direct ELF or COFF object `--native-object -c` encodes for `target`
/// from the listing `text`, or the encoder's reason for refusing it.
/// Benchmarks time the encoder with it, apart from writing a file.
#[cfg(feature = "benchmarking-internals")]
pub(crate) fn encode_object<'a>(
    text: &'a str,
    target: Target,
    arena: &'a Bump,
) -> Result<crate::util::bump::ArenaVec<'a, u8>, &'static str> {
    match target {
        | Target::WindowsGnu | Target::WindowsMsvc => object::encode_coff(text, target, arena),
        | Target::LinuxGnu | Target::LinuxMusl | Target::Wasm32Unknown | Target::Wasm32Wasi =>
            object::encode(text, arena),
    }
    .map_err(|error| error.0)
}

/// Why the back end produced no assembly.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NativeError<'m> {
    #[error("{0}")]
    Section(emit::SectionError<'m>),
    #[error("{0}")]
    Unsupported(Unsupported<'m>),
    #[error("the output refused the assembly text")]
    Format(#[from] fmt::Error),
    #[error("the module targets {module}, but assembly was requested for {requested}")]
    TargetMismatch {
        module:    &'m str,
        requested: &'static str,
    },
    /// The native back end generates x86-64 code; WebAssembly targets need
    /// the WebAssembly back end.
    #[error(
        "the native back end generates x86-64 code; WebAssembly targets use the WebAssembly back \
         end"
    )]
    WasmTarget,
    /// `--native-object` encodes only the emitter's own listing; file-scope
    /// assembly is arbitrary assembler input. Without the flag such a module
    /// is assembled, on every target.
    #[error(
        "--native-object cannot encode file-scope assembly yet; omit it to assemble the native \
         listing with clang"
    )]
    ObjectModuleAsm,
    /// `--native-object` encodes only the emitter's own listing; inline
    /// assembly writes its template into it. Without the flag such a module
    /// is assembled, on every target.
    #[error(
        "--native-object cannot encode inline assembly; omit it to assemble the native listing \
         with clang"
    )]
    ObjectInlineAsm,
    /// `-masm=intel` with inline assembly: the native back end writes each
    /// operand of a template in AT&T syntax, which an Intel-syntax template
    /// would read in the wrong order and form, so it refuses the module.
    #[error(
        "not yet supported by the native back end: inline assembly with -masm=intel, whose \
         operands it writes in AT&T syntax; compile it with --backend=llvm"
    )]
    IntelInlineAsm,
}

impl<'m> From<Unsupported<'m>> for NativeError<'m> {
    fn from(unsupported: Unsupported<'m>) -> Self {
        Self::Unsupported(unsupported)
    }
}

impl<'m> From<emit::SectionError<'m>> for NativeError<'m> {
    fn from(error: emit::SectionError<'m>) -> Self {
        Self::Section(error)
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
