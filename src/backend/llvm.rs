//! LLVM-C back end for the post-ABI IR. `build_module` creates globals,
//! declarations, blocks and phis, then instructions and phi incoming edges.
//! `emit_module` prints that in-memory module; `compile_module` verifies it,
//! runs the selected new-pass-manager pipeline and emits an object in memory.
//! Only final executable linking starts the bundled clang/LLD driver.
//!
//! Read `function.rs` for instruction mapping (`apply.rs` for GCC's untyped
//! calls, which need an assembly routine), `global.rs` for relocations,
//! `symbols.rs` for linkage, aliases and the constructor/destructor arrays,
//! `debug_info.rs` for what `-g` adds, `api.rs` for scoped LLVM ownership and
//! `driver.rs` for object/link output.
//! LLVM allocates its own C++ storage; all Rust compilation scratch is arena
//! allocated. Owners live on the stack and are never placed in an arena.

// LLVM construction
mod api;
mod apply;
mod debug_info;
mod function;
mod global;
mod square_roots;
mod symbols;
mod target;

// Host output/link tooling
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    reason = "Host tooling reads environment, builds paths and captures the link driver output."
)]
mod driver;

use std::fmt;

use api::{
    Session,
    Val,
};
#[cfg(test)]
pub(crate) use driver::ClangError;
pub(crate) use driver::{
    CommandStyle,
    EXECUTABLE_STACK,
    LlvmOptions,
    OptLevel,
    OutputKind,
    TemporaryObject,
    Toolchain,
    compile_module,
    compile_module_checked,
    link_math_library,
    mingw_root,
    needs_atomic_runtime,
    operand,
    print_commands,
    select_linker,
    write_command,
};
#[cfg(test)]
use target::data_layout;

use crate::{
    ir::{
        Extension,
        InstData,
        Module,
        SigId,
    },
    target::{
        CodeOptions,
        Target,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Prints the LLVM-C module, after checking the ABI and target contracts,
/// with the default code options.
pub(crate) fn emit_module<'m>(
    module: &'m Module<'_>,
    target: Target,
    out: &mut dyn fmt::Write,
) -> Result<(), EmitError<'m>> {
    emit_module_with(module, target, CodeOptions::default(), out)
}

/// Prints the LLVM-C module with the relocation and TLS models of `code`.
pub(crate) fn emit_module_with<'m>(
    module: &'m Module<'_>,
    target: Target,
    code: CodeOptions,
    out: &mut dyn fmt::Write,
) -> Result<(), EmitError<'m>> {
    let arena = Bump::new();
    Session::with_code(&arena, target, code, |api| {
        build_module(module, target, api, &arena)?;
        out.write_str(api.print().text())?;
        Ok(())
    })
}

/// Builds the LLVM-C module for `module` and disposes of it, running none
/// of LLVM's passes, its code generator or its printer. Benchmarks time the
/// LLVM back end's own construction with it.
#[cfg(feature = "benchmarking-internals")]
pub(crate) fn build_module_only<'m>(
    module: &'m Module<'_>,
    target: Target,
    code: CodeOptions,
) -> Result<(), EmitError<'m>> {
    let arena = Bump::new();
    Session::with_code(&arena, target, code, |api| {
        build_module(module, target, api, &arena)
    })
}

/// Writes the module as LLVM's IR pipeline that `options` selects leaves
/// it, before code generation: as text, or with `bitcode` in LLVM's
/// bitcode format. This is what Clang's `-S -emit-llvm` and `-c
/// -emit-llvm` write (Clang's manual, "Command Line Options",
/// `-emit-llvm`).
pub(crate) fn emit_llvm_after_passes<'m>(
    module: &'m Module<'_>,
    options: LlvmOptions,
    bitcode: bool,
    out: &mut ArenaVec<'_, u8>,
) -> Result<(), EmitError<'m>> {
    let arena = Bump::new();
    Session::with_code(&arena, options.target, options.code, |api| {
        build_module(module, options.target, api, &arena)?;
        let machine = api.prepare_checked(
            options.target,
            options.opt,
            options.disable_llvm_passes,
            |_| true,
        )?;
        if bitcode {
            out.extend_from_slice(api.bitcode().bytes());
        } else {
            out.extend_from_slice(api.print().text().as_bytes());
        }
        drop(machine);
        Ok(())
    })
}

/// Writes the assembly LLVM generates for the module, through the IR pipeline
/// and code generator `options` select, as `-S` prints it. LLVM's buffer is
/// UTF-8 assembler text; a byte that is not is replaced.
pub(crate) fn emit_assembly_text<'m>(
    module: &'m Module<'_>,
    options: LlvmOptions,
    out: &mut dyn fmt::Write,
) -> Result<(), EmitError<'m>> {
    let arena = Bump::new();
    Session::with_code(&arena, options.target, options.code, |api| {
        build_module(module, options.target, api, &arena)?;
        let buffer = api
            .emit_checked(
                options.target,
                options.opt,
                options.disable_llvm_passes,
                true,
                |_| true,
            )?
            .expect("unconditional emission produces a buffer");
        for chunk in buffer.bytes().utf8_chunks() {
            out.write_str(chunk.valid())?;
            if !chunk.invalid().is_empty() {
                out.write_char(char::REPLACEMENT_CHARACTER)?;
            }
        }
        Ok(())
    })
}

/// The assembly LLVM generates for the module with the relocation and TLS
/// models of `code`, at `opt`, as `compile_module` would assemble it.
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "Tests compare the assembly as an owned string."
)]
pub(crate) fn emit_assembly(
    module: &Module<'_>,
    target: Target,
    code: CodeOptions,
    opt: Option<OptLevel>,
) -> String {
    let arena = Bump::new();
    Session::with_code(&arena, target, code, |api| {
        build_module(module, target, api, &arena).unwrap();
        let buffer = api.emit(target, opt, false, true).unwrap();
        String::from_utf8(buffer.bytes().to_vec()).unwrap()
    })
}

/// Validates the IR references before inspecting or emitting call signatures.
/// C99: §6.5.2.2 paragraph 2, p. 71; PDF p. 83 (prototype argument types);
/// validity of dense signature references is an additional IR contract.
fn build_module<'m>(
    module: &'m Module<'_>,
    target: Target,
    api: &Session<'_>,
    arena: &Bump,
) -> Result<(), EmitError<'m>> {
    if !module.triple().is_empty() && Target::parse(module.triple()) != Some(target) {
        return Err(EmitError::TargetMismatch {
            module:    module.triple(),
            requested: target.triple(),
        });
    }
    // The C API's builders require well-typed operands. Validate the arena IR
    // at this safe boundary before making any construction call into LLVM.
    // Handwritten scalar test modules may retain a native LLVM va_arg, which
    // belongs to the pre-ABI profile; aggregate/extension signatures below
    // must still already be lowered.
    let errors = crate::ir::verify_module(module, crate::ir::Profile::PostAbi, arena);
    if !errors.is_empty()
        && !crate::ir::verify_module(module, crate::ir::Profile::PreAbi, arena).is_empty()
    {
        return Err(EmitError::InvalidIr);
    }
    if uses_pre_abi_signature(module) {
        return Err(EmitError::NotAbiLowered);
    }
    // LLVM reads and writes a named register only if it never allocates
    // it, and x86-64 has a feature to reserve only `%r8` to `%r15`.
    if let Some(register) = module
        .fixed_registers()
        .iter()
        .find(|register| !(8..16).contains(register))
    {
        return Err(EmitError::FixedRegister(
            crate::ir::FixedRegisters::NAMES[usize::from(register)],
        ));
    }
    for text in module.module_asm() {
        api.append_module_asm(text);
    }
    let strict = function::strict(module);
    // A module with a `bf16` value keeps LLVM's ordinary operations
    // (`function::strict`), which LLVM may fold and move as if rounding
    // to nearest: refuse that rather than ignore a mode the program sets.
    if module.dynamic_rounding() && !strict {
        return Err(EmitError::DynamicRoundingBfloat);
    }
    let (functions, globals) = symbols::declare(module, api, target, strict, arena)?;
    symbols::special_arrays(module, api, target, arena, &functions, &globals);
    let debug_builder = debug_info::builder(module, api, target);
    let debug = debug_builder
        .as_ref()
        .and_then(|builder| debug_info::DebugEmitter::new(module, builder, arena));
    let square_roots = square_roots::Helpers::default();
    let emitter = Emitter {
        module,
        api,
        arena,
        target,
        functions: &functions,
        globals: &globals,
        debug: debug.as_ref(),
        labels: &[],
        indirect_returns_twice: module.returns_twice_escapes(),
        strict,
        dynamic_rounding: strict && module.dynamic_rounding(),
        square_roots: &square_roots,
    };
    // Bodies first: a relocation may take the address of a labeled block,
    // which exists once its function is built.
    let mut labels = ArenaVec::new_in(arena);
    for (id, _) in module.functions() {
        labels.push(emitter.function(id)?);
    }
    square_roots::define(api, arena, &square_roots);
    let emitter = Emitter {
        labels: &labels,
        ..emitter
    };
    for (id, _) in module.globals() {
        emitter.global(id)?;
    }
    if let Some(debug) = &debug {
        debug.describe_globals(&globals);
        debug.finalize();
    }
    api.verify()?;
    Ok(())
}

struct Emitter<'a, 'id, 'm, 'ir> {
    module:                 &'m Module<'ir>,
    api:                    &'a Session<'id>,
    arena:                  &'a Bump,
    target:                 Target,
    functions:              &'a [Val<'id>],
    globals:                &'a [Val<'id>],
    /// The module's debug information, if it has any.
    debug:                  Option<&'a debug_info::DebugEmitter<'a, 'id, 'm, 'ir>>,
    /// The LLVM block of each label of each function, by `FuncId`.
    labels:                 &'a [&'a [api::Block<'id>]],
    /// A returns-twice function's address escapes, so every indirect call
    /// is marked `returns_twice` ([`Module::returns_twice_escapes`]).
    indirect_returns_twice: bool,
    /// Floating operations keep their exceptions (`function::strict`).
    strict:                 bool,
    /// The constrained operations round in the dynamic mode, not to
    /// nearest (`Module::dynamic_rounding`), as Clang's do under
    /// `FENV_ACCESS` or `-frounding-math`.
    dynamic_rounding:       bool,
    /// The square-root helpers the functions call ([`square_roots`]).
    square_roots:           &'a square_roots::Helpers<'id>,
}

fn uses_pre_abi_signature(module: &Module<'_>) -> bool {
    let pre_abi = |sig: SigId| {
        let signature = module.signature(sig);
        signature
            .aggregates
            .iter()
            .any(|param| param.abi.is_pre_abi())
            || signature
                .extensions
                .iter()
                .any(|param| param.extension.is_pre_abi())
            || signature
                .result_extension
                .is_some_and(Extension::is_pre_abi)
    };
    module.functions().any(|(_, function)| {
        pre_abi(function.signature)
            || function.body.as_ref().is_some_and(|body| {
                body.blocks().any(|block| {
                    body.block_insts(block).iter().any(|&inst| {
                        matches!(*body.inst(inst), InstData::CallIndirect { sig, .. } if pre_abi(sig))
                    })
                })
            })
    })
}

/// Why a module could not be printed as LLVM IR.
#[derive(PartialEq, Eq, Debug, thiserror::Error)]
pub(crate) enum EmitError<'m> {
    #[error("the output refused the LLVM IR text")]
    Format(#[from] fmt::Error),
    #[error("LLVM: {0}")]
    Llvm(#[from] api::Message),
    #[error("the module targets {module}, but LLVM IR was requested for {requested}")]
    TargetMismatch {
        module:    &'m str,
        requested: &'static str,
    },
    /// A signature still passes structures, unions or narrow integers in
    /// the pre-ABI way, which only ABI lowering turns into the target's
    /// convention.
    #[error("the module passes structures or narrow integers as before ABI lowering")]
    NotAbiLowered,
    #[error("the input module does not verify as bcc IR")]
    InvalidIr,
    /// A landing block on a target whose exceptions LLVM does not unwind
    /// through `landingpad`: MSVC's funclets, or WebAssembly without its
    /// exception-handling proposal, where Clang drops the cleanups.
    #[error(
        "@{function} runs cleanups while an exception unwinds (-fexceptions), which bcc does not \
         support on {target}"
    )]
    LandingPads {
        function: &'m str,
        target:   &'static str,
    },
    /// A module whose rounding mode may change holds a `bf16` value, whose
    /// conversions LLVM 23 miscompiles in a `strictfp` function.
    #[error(
        "a __bf16 value where the rounding mode may change (FENV_ACCESS or -frounding-math): LLVM \
         23 miscompiles __bf16 conversions in strict floating-point code; use --backend=native"
    )]
    DynamicRoundingBfloat,
    /// A GNU global register variable in a general register LLVM has no
    /// feature to reserve, so its register allocator would use it too.
    #[error(
        "a global register variable in %{0}, which LLVM cannot reserve on x86-64 (only %r8 to \
         %r15); use --backend=native"
    )]
    FixedRegister(&'static str),
    /// An inline assembly operand allows a set of general registers that
    /// no LLVM constraint names exactly; a wider one would let LLVM pick a
    /// register the statement does not allow.
    #[error(
        "inline assembly operand restricted to the general registers {0}, a set no LLVM \
         constraint names; use a single register or one of r, q, Q, R"
    )]
    AsmRegisterSet(crate::ir::AsmConstraint),
    /// An inline assembly statement whose x87 clobbers LLVM takes only
    /// widened to the whole register stack has two inputs of different
    /// values in one register: which inputs the template leaves on the
    /// stack depends on whether GCC would prove them equal.
    #[error(
        "not yet supported by the LLVM back end: inline assembly with an x87 scratch clobber and \
         x87 inputs of different values in one register"
    )]
    AsmX87Scratch,
    /// `apply_args` in a function whose C definition has no prototype
    /// ([`Function::unprototyped`](crate::ir::Function)): a correct call
    /// may pass it arguments its signature does not name, and LLVM IR can
    /// read only a function's own parameters, so the block would lack them.
    #[error(
        "not yet supported by the LLVM back end: __builtin_apply_args in a function without a \
         prototype (@{0}), whose callers may pass arguments LLVM IR cannot read; declare its \
         parameters in a prototype or compile with --backend=native"
    )]
    ApplyArgsUnprototyped(&'m str),
    /// `apply_return` in a function that returns nothing: LLVM IR returns
    /// only a value of the function's own type, so the registers of the
    /// block, which may hold any callee's result, would not be reloaded.
    #[error(
        "not yet supported by the LLVM back end: __builtin_return in a function returning void \
         (@{0}), whose return LLVM IR gives no registers; declare the result type the block holds \
         or compile with --backend=native"
    )]
    ApplyReturnVoid(&'m str),
    /// A `musttail` call whose callee's lowered signature differs from the
    /// caller's: LLVM's `musttail` requires the same parameter and result
    /// types and the same ABI-impacting attributes (LLVM Language
    /// Reference, "call" instruction, `musttail`), and its verifier would
    /// abort.
    #[error(
        "the LLVM back end cannot make the tail call 'musttail' requires in @{0}: the callee's \
         lowered signature differs from the caller's"
    )]
    MustTailSignature(&'m str),
    /// A function that cannot run on split stacks under `-fsplit-stack`
    /// ([`crate::ir::split_stack`]): compiled without the stack-limit check,
    /// it would overflow a stack segment.
    #[error("@{function}: -fsplit-stack cannot be given to {refusal} with the LLVM back end")]
    SplitStack {
        function: &'m str,
        refusal:  crate::ir::SplitStackRefusal,
    },
    /// `-fsplit-stack` for a target without glibc's stack limit in the
    /// thread control block or libgcc's `__morestack`.
    #[error(
        "-fsplit-stack is not supported for {0}: only x86_64-unknown-linux-gnu has split stacks"
    )]
    SplitStackTarget(&'static str),
    /// Two relocations of a global share bytes; the verifier only checks
    /// that each fits.
    #[error("@{global}: the relocations at offsets {first} and {second} overlap")]
    OverlappingRelocations {
        global: &'m str,
        first:  u64,
        second: u64,
    },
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
