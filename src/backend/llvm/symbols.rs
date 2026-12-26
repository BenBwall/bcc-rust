//! Module symbols as LLVM sees them: functions and globals with their
//! linkage, COMDAT, alignment, section, visibility and DLL storage,
//! aliases created once their targets exist, and the special
//! `llvm.global_ctors`, `llvm.global_dtors` and `llvm.compiler.used` (ELF) or
//! `llvm.used` (COFF) arrays, which match bundled Clang's output for the GNU
//! attributes. GNU extension: GCC manual, "Common Function Attributes" and
//! "Common Variable Attributes" (alias, constructor, destructor, section, used,
//! weak). <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>

use super::{
    EmitError,
    api::{
        Linkage,
        Session,
        Ty,
        Val,
    },
    function,
    global,
};
use crate::{
    configuration::LibraryBuiltins,
    diagnostics::format_in,
    ir::{
        DllStorage,
        Entity,
        EntryConvention,
        InitKind,
        Linkage as IrLinkage,
        Module,
        Symbol,
        SymbolAttributes,
        Type,
        Visibility,
    },
    target::Target,
    util::bump::{
        ArenaString,
        ArenaVec,
        Bump,
    },
};

/// LLVM's attribute index of the function itself.
const FUNCTION_INDEX: u32 = u32::MAX;

/// Declares every function and global, then every alias, returning their
/// values indexed by `FuncId` and `GlobalId`.
pub(super) fn declare<'id, 'a, 'm>(
    module: &'m Module<'_>,
    api: &Session<'id>,
    platform: Target,
    strict: bool,
    arena: &'a Bump,
) -> Result<(ArenaVec<'a, Val<'id>>, ArenaVec<'a, Val<'id>>), EmitError<'m>> {
    let mut functions = ArenaVec::new_in(arena);
    let resolvers = crate::ir::ifunc_resolvers(module, arena);
    for (id, function) in module.functions() {
        let signature = module.signature(function.signature);
        let ty = function::signature_type(api, signature, arena);
        if function.attributes.alias.is_some()
            || function.attributes.ifunc.is_some()
            || module.inline_copy_target(id).is_some()
            || (function.inline_copy_of.is_some() && function.body.is_none())
        {
            // Placeholder until the alias or the external function exists;
            // nothing reads it before. A plain inline copy whose body did
            // not lower is never named.
            functions.push(api.null(api.ty(Type::Ptr)));
            continue;
        }
        let value = api.function(api.name(function.name), ty);
        api.add_attributes(value, &function::attributes(api, signature, arena), false);
        if module.returns_twice(id) {
            function::returns_twice(api, value, false);
        }
        // A `nothrow` function (or, under Clang's rules, a `const` or `pure`
        // one) never unwinds, as Clang marks it.
        if function.nothrow {
            api.attribute(value, FUNCTION_INDEX, "nounwind", 0, None, false);
        }
        // GNU `noinline`/`noipa` and `always_inline`, as Clang marks them.
        // GCC never copies a function with an untyped call or return into
        // another, whatever it is marked, nor lets one that took its
        // argument block make a tail call, which would reuse the stack
        // arguments the block points at.
        let uses = |opcodes: &[crate::ir::Opcode]| {
            function
                .body
                .as_ref()
                .is_some_and(|body| body.uses_opcode(opcodes))
        };
        if uses(&[
            crate::ir::Opcode::ApplyArgs,
            crate::ir::Opcode::Apply,
            crate::ir::Opcode::ApplyReturn,
        ]) {
            api.attribute(value, FUNCTION_INDEX, "noinline", 0, None, false);
            if uses(&[crate::ir::Opcode::ApplyArgs]) {
                api.string_attribute(value, "disable-tail-calls", "true");
            }
        } else if let Some(keyword) = function.inlining.keyword() {
            api.attribute(value, FUNCTION_INDEX, keyword, 0, None, false);
        }
        if let Some(linkage) = linkage(function.linkage, function.body.is_some()) {
            api.linkage(value, linkage);
        }
        if function.linkage.comdat() && function.body.is_some() {
            api.own_comdat(value, api.name(function.name));
        }
        if let Some(align) = function.align {
            api.alignment(value, align.bytes());
        }
        if function.body.is_some() {
            library_builtins(api, value, module.library_builtins(), arena);
            null_pointer_validity(api, value, module);
            floating_point(api, value, module, strict);
            let guarded = function.body.as_ref().is_some_and(|body| {
                crate::ir::stack_protection(api.stack_protector(), function, body).is_some()
            });
            api.hardening(value, guarded, function.no_sanitize, function.no_instrument);
            if let Some(body) = &function.body
                && api.split_stack()
                && !resolvers[id.index()]
            {
                // Only glibc keeps the stack limit the check reads; the
                // command line refuses the option for the other targets.
                if platform != Target::LinuxGnu {
                    return Err(EmitError::SplitStackTarget(platform.triple()));
                }
                if split_stack(function, signature.variadic, body)? {
                    api.string_attribute(value, "split-stack", "");
                }
            }
            api.unwinding(value);
        } else {
            math_without_errno(api, value, module, function.name);
            rounding_dependent(api, value, module, function.name);
        }
        sections(api, value, function.attributes);
        machine_entry(api, value, function);
        code_features(api, value, module, function, arena);
        functions.push(value);
    }
    // A private inline copy becomes its external function's
    // `available_externally` body, and its uses name that function.
    for (id, function) in module.functions() {
        if let Some(external) = module.inline_copy_target(id) {
            let value = functions[external.index()];
            api.linkage(value, Linkage::AvailableExternally);
            // The copy's body becomes the external function's, which was
            // declared without one, so it takes the builtin controls here.
            library_builtins(api, value, module.library_builtins(), arena);
            null_pointer_validity(api, value, module);
            floating_point(api, value, module, strict);
            if let Some(keyword) = function.inlining.keyword() {
                api.attribute(value, FUNCTION_INDEX, keyword, 0, None, false);
            }
            code_features(api, value, module, function, arena);
            functions[id.index()] = value;
        }
    }
    let mut globals = ArenaVec::new_in(arena);
    // Declare every global before constructing any relocated initializer.
    for (_, global) in module.globals() {
        let ty = global::global_type(api, global, arena)?;
        if global.attributes.alias.is_some() {
            globals.push(api.null(api.ty(Type::Ptr)));
            continue;
        }
        let value = api.global(api.name(global.name), ty);
        api.alignment(value, global.align.bytes());
        api.constant_global(value, global.constant);
        if let Some(linkage) = linkage(global.linkage, global.init.is_some()) {
            api.linkage(value, linkage);
        }
        if global.linkage.comdat() && global.init.is_some() {
            api.own_comdat(value, api.name(global.name));
        }
        if global.thread_local {
            // In an ELF executable Clang marks a definition `dso_local`, so
            // LLVM gives it the local-exec model and a declaration
            // initial-exec. LLVM-C cannot mark a global `dso_local`, so a
            // definition (weak ones included, as Clang marks them
            // `dso_local` too) requests local-exec directly. Code for a
            // shared library requests the `-ftls-model`, general-dynamic by
            // default, which LLVM refines to local-dynamic for an internal
            // or hidden global, as for Clang's.
            api.thread_local(
                value,
                api.thread_local_model(platform, global.init.is_some()),
            );
        }
        sections(api, value, global.attributes);
        globals.push(value);
    }
    // A resolver is a function of this unit, defined by now.
    for (id, function) in module.functions() {
        if let Some(Symbol::Function(resolver)) = function.attributes.ifunc {
            let ty = function::signature_type(api, module.signature(function.signature), arena);
            let value = api.ifunc(function.name, ty, functions[resolver.index()]);
            // Like an alias, an indirect function is a definition: `weak`
            // makes it a weak one.
            alias_linkage(api, value, function.linkage);
            visibility(api, value, function.attributes);
            functions[id.index()] = value;
        }
    }
    // Verified alias targets are definitions, never aliases themselves.
    for (id, function) in module.functions() {
        if let Some(target) = function.attributes.alias {
            let ty = function::signature_type(api, module.signature(function.signature), arena);
            let value = alias(
                api,
                function.name,
                ty,
                target,
                function.linkage,
                &functions,
                &globals,
            );
            visibility(api, value, function.attributes);
            functions[id.index()] = value;
        }
    }
    for (id, global) in module.globals() {
        if let Some(target) = global.attributes.alias {
            let value = if global.thread_local {
                // A verified thread-local alias names a thread-local
                // definition, whose model it shares, as in Clang.
                let Symbol::Global(aliasee) = target else {
                    unreachable!("a thread-local alias names a global")
                };
                let value = api.thread_local_alias(
                    global.name,
                    global.size,
                    globals[aliasee.index()],
                    api.thread_local_model(platform, true),
                );
                alias_linkage(api, value, global.linkage);
                value
            } else {
                let ty = api.array(api.ty(Type::I8), global.size);
                alias(
                    api,
                    global.name,
                    ty,
                    target,
                    global.linkage,
                    &functions,
                    &globals,
                )
            };
            visibility(api, value, global.attributes);
            globals[id.index()] = value;
        }
    }
    Ok((functions, globals))
}

/// The LLVM linkage of a symbol, when it differs from LLVM's external
/// default. An undefined internal function stays an external declaration.
fn linkage(linkage: IrLinkage, defined: bool) -> Option<Linkage> {
    match (linkage, defined) {
        | (IrLinkage::External, _)
        | (
            IrLinkage::Internal | IrLinkage::SelectAny | IrLinkage::LinkOnce | IrLinkage::Common,
            false,
        ) => None,
        | (IrLinkage::Common, true) => Some(Linkage::Common),
        | (IrLinkage::Internal, true) => Some(Linkage::Internal),
        | (IrLinkage::Weak, true) => Some(Linkage::Weak),
        | (IrLinkage::Weak, false) => Some(Linkage::ExternWeak),
        | (IrLinkage::SelectAny, true) => Some(Linkage::WeakOdr),
        | (IrLinkage::LinkOnce, true) => Some(Linkage::LinkOnceOdr),
    }
}

fn sections<'id>(api: &Session<'id>, value: Val<'id>, attributes: SymbolAttributes<'_>) {
    if let Some(section) = attributes.section {
        api.section(value, section);
    }
    visibility(api, value, attributes);
}

/// ELF visibility and Windows DLL storage, which aliases share with the
/// definitions they name.
fn visibility<'id>(api: &Session<'id>, value: Val<'id>, attributes: SymbolAttributes<'_>) {
    match attributes.visibility {
        | Visibility::Default => {},
        | Visibility::Hidden => api.hidden(value, false),
        | Visibility::Protected => api.hidden(value, true),
    }
    match attributes.dll {
        | DllStorage::Default => {},
        | DllStorage::Import => api.dll_storage(value, false),
        | DllStorage::Export => api.dll_storage(value, true),
    }
}

fn alias<'id>(
    api: &Session<'id>,
    name: &str,
    ty: Ty<'id>,
    target: Symbol,
    linkage: IrLinkage,
    functions: &[Val<'id>],
    globals: &[Val<'id>],
) -> Val<'id> {
    let aliasee = match target {
        | Symbol::Function(func) => functions[func.index()],
        | Symbol::Global(global) => globals[global.index()],
    };
    let value = api.alias(api.name(name), ty, aliasee);
    alias_linkage(api, value, linkage);
    value
}

/// An alias is a definition, so `weak` gives it weak linkage.
fn alias_linkage<'id>(api: &Session<'id>, value: Val<'id>, linkage: IrLinkage) {
    match linkage {
        // Only a global without an alias is common.
        | IrLinkage::External | IrLinkage::Common => {},
        | IrLinkage::Internal => api.linkage(value, Linkage::Internal),
        | IrLinkage::Weak => api.linkage(value, Linkage::Weak),
        | IrLinkage::SelectAny => api.linkage(value, Linkage::WeakOdr),
        | IrLinkage::LinkOnce => api.linkage(value, Linkage::LinkOnceOdr),
    }
}

/// Emits `llvm.global_ctors` and `llvm.global_dtors` entries in
/// registration order with null associated data, and the retained symbols
/// of GNU `used`, as Clang does: on ELF in `llvm.compiler.used`, which keeps
/// them through compilation without asking the linker to keep their
/// sections (that is GNU `retain`), and on COFF in `llvm.used`.
pub(super) fn special_arrays<'id>(
    module: &Module<'_>,
    api: &Session<'id>,
    target: Target,
    arena: &Bump,
    functions: &[Val<'id>],
    globals: &[Val<'id>],
) {
    let ptr = api.ty(Type::Ptr);
    let entry = api.structure(&[api.ty(Type::I32), ptr, ptr], false);
    for (kind, name) in [
        (InitKind::Constructor, c"llvm.global_ctors"),
        (InitKind::Destructor, c"llvm.global_dtors"),
    ] {
        let mut entries = ArenaVec::new_in(arena);
        for init in module
            .init_functions()
            .iter()
            .filter(|init| init.kind == kind)
        {
            entries.push(api.const_record(&[
                api.bits(Type::I32, u128::from(init.priority)),
                functions[init.func.index()],
                api.null(ptr),
            ]));
        }
        if !entries.is_empty() {
            let array = api.global(name, api.array(entry, entries.len() as u64));
            api.linkage(array, Linkage::Appending);
            api.initializer(array, api.const_array(entry, &entries));
        }
    }
    let mut used = ArenaVec::new_in(arena);
    for (id, function) in module.functions() {
        // A function with an `apply_args` reads its caller's registers and
        // stack behind LLVM's back (`apply.rs`), so LLVM must not think it
        // sees every call: with internal linkage it would otherwise fold
        // constant arguments into the body and have the callers pass
        // nothing. An inline copy is its external function's body, which
        // LLVM does not specialize.
        let reads_arguments = module.inline_copy_target(id).is_none()
            && function
                .body
                .as_ref()
                .is_some_and(|body| body.uses_opcode(&[crate::ir::Opcode::ApplyArgs]));
        // An indirect function is no member LLVM takes: its resolver,
        // which the unit defines, is kept instead.
        if function.attributes.used || reads_arguments {
            used.push(match function.attributes.ifunc {
                | Some(Symbol::Function(resolver)) => functions[resolver.index()],
                | _ => functions[id.index()],
            });
        }
    }
    for (id, global) in module.globals() {
        if global.attributes.used {
            used.push(globals[id.index()]);
        }
    }
    if !used.is_empty() {
        let name = match target {
            | Target::LinuxGnu | Target::LinuxMusl | Target::Wasm32Unknown | Target::Wasm32Wasi =>
                c"llvm.compiler.used",
            | Target::WindowsGnu | Target::WindowsMsvc => c"llvm.used",
        };
        let array = api.global(name, api.array(ptr, used.len() as u64));
        api.linkage(array, Linkage::Appending);
        api.initializer(array, api.const_array(ptr, &used));
        api.section(array, "llvm.metadata");
    }
}

/// Marks a function in which LLVM must not assume that a dereferenced
/// pointer is non-null, as Clang marks every function under
/// `-fno-delete-null-pointer-checks`.
fn null_pointer_validity<'id>(api: &Session<'id>, function: Val<'id>, module: &Module<'_>) {
    if module.null_pointer_is_valid() {
        api.attribute(
            function,
            FUNCTION_INDEX,
            "null_pointer_is_valid",
            0,
            None,
            false,
        );
    }
}

/// Whether the defined `function` gets LLVM's `"split-stack"` attribute
/// under `-fsplit-stack`, as Clang gives every definition but one with
/// `no_split_stack`: its prologue then checks the stack limit and calls
/// `__morestack`, and LLVM marks the object with `.note.GNU-split-stack`
/// (and `.note.GNU-no-split-stack` if a definition lacks the check). A
/// function no back end can give split stacks is refused
/// ([`crate::ir::split_stack`]), and so are three LLVM 23 cannot: a
/// variadic one, whose prologue it reports as a fatal error, one whose
/// stack objects take 1 GiB or more, whose check's 32-bit displacement
/// would wrap once LLVM adds its own spills (`LARGE_FRAME`), and one with
/// a dynamic allocation aligned above 16 bytes, which it places at the
/// unrounded
/// address `__morestack_allocate_stack_space` returns when the segment is
/// full (`X86TargetLowering::LowerDYNAMIC_STACKALLOC`).
/// GNU extension: GCC manual, "Code Gen Options", `-fsplit-stack`.
fn split_stack<'m>(
    function: &crate::ir::Function<'m>,
    variadic: bool,
    body: &crate::ir::Body<'_>,
) -> Result<bool, EmitError<'m>> {
    use crate::ir::SplitStackRefusal;
    let aligned = || {
        body.blocks()
            .flat_map(|block| body.block_insts(block))
            .find_map(|&inst| match *body.inst(inst) {
                | crate::ir::InstData::DynAlloca { align, .. } if align.bytes() > 16 =>
                    Some(align.bytes()),
                | _ => None,
            })
    };
    // The stack objects bcc knows of, each at its alignment.
    let objects = body.stack_slots().fold(0_u64, |end, (_, slot)| {
        end.next_multiple_of(slot.align.bytes()) + u64::from(slot.size)
    });
    let refusal = match crate::ir::split_stack(function, body) {
        | Ok(false) => return Ok(false),
        | Ok(true) if variadic => SplitStackRefusal::Variadic,
        | Ok(true) if objects >= crate::ir::LARGE_FRAME => SplitStackRefusal::LargeFrame(objects),
        | Ok(true) => match aligned() {
            | Some(align) => SplitStackRefusal::AlignedAllocation(align),
            | None => return Ok(true),
        },
        | Err(refusal) => refusal,
    };
    Err(EmitError::SplitStack {
        function: function.name,
        refusal,
    })
}

/// Gives a function its entry convention, and a defined function its
/// general-register code. A handler is `x86_intrcc`, whose first parameter
/// LLVM requires to be `byval`, though it takes the frame the processor pushed
/// as it is. LLVM saves every register the handler changes, clears the
/// direction flag, and returns past the error code with `iretq`, or with
/// `uiret` if the function has the `uintr` feature. No tail call may leave
/// a handler, as Clang marks them, and a handler nested on the interrupted
/// stack keeps out of the red zone. A naked body makes room for its frame
/// itself (`function.rs`).
/// GNU extension: GCC manual, "x86 Function Attributes"; LLVM Language
/// Reference, "Calling Conventions".
fn machine_entry<'id>(api: &Session<'id>, function: Val<'id>, data: &crate::ir::Function<'_>) {
    let defined = data.body.is_some();
    match data.entry {
        | EntryConvention::C => {},
        | EntryConvention::Interrupt => {
            api.call_conv(function, X86_INTERRUPT);
            api.add_attributes(
                function,
                &[api.indexed_attribute(1, "byval", 0, Some(api.ty(Type::I8)))],
                false,
            );
            if defined {
                api.string_attribute(function, "disable-tail-calls", "true");
                api.attribute(function, FUNCTION_INDEX, "noredzone", 0, None, false);
            }
        },
        | EntryConvention::PreserveRegisters =>
            if defined {
                api.string_attribute(function, "no_caller_saved_registers", "");
            },
        | EntryConvention::Naked =>
            if defined {
                api.attribute(function, FUNCTION_INDEX, "naked", 0, None, false);
            },
    }
}

/// The processor and features LLVM writes a defined function's code for,
/// where they differ from the target machine's, as Clang gives every
/// function: those of its x86 `target` attribute, which name every feature
/// the function has and those it turns off, for LLVM reads them in place of
/// the machine's, an empty list too (`arch=x86-64` under `-march=x86-64-v3`
/// leaves none, and must not inherit the machine's AVX), after the host's
/// under `-march=native` when it keeps the host processor; then no x87 or SSE
/// code under `-mgeneral-regs-only`, and `uiret` for a handler under
/// `-muintr`. GNU extension: GCC manual, "x86 Function Attributes", `target`
/// and `interrupt`.
fn code_features<'id>(
    api: &Session<'id>,
    function: Val<'id>,
    module: &Module<'_>,
    data: &crate::ir::Function<'_>,
    arena: &Bump,
) {
    if data.body.is_none() {
        return;
    }
    let mut features = ArenaString::new_in(arena);
    let fixed = module.fixed_registers();
    // The list below replaces the machine's, which a function without a
    // `target` attribute otherwise has.
    if data.target.is_none() && !fixed.is_empty() {
        features.push_str(api.machine_features());
    }
    if let Some(target) = data.target {
        if let Some(cpu) = target.llvm_cpu() {
            api.string_attribute(function, "target-cpu", cpu);
        } else {
            // The function keeps the machine's processor, whose name under
            // `-march=native` claims what the host may lack; Clang starts
            // every function's list with the host's features too.
            features.push_str(api.host_features());
        }
        if let Some(tune) = target.llvm_tune() {
            api.string_attribute(function, "tune-cpu", tune);
        }
        for (on, name) in target.llvm_features(api.machine_cpu_brings()) {
            push_feature(&mut features, if on { "+" } else { "-" });
            features.push_str(name);
        }
    }
    if module.general_regs_only() {
        push_feature(&mut features, "-x87,-mmx,-sse");
    }
    if data.entry == EntryConvention::Interrupt && module.user_interrupts() {
        push_feature(&mut features, "+uintr");
    }
    // A global register variable's register is out of the allocator's
    // hands in every function, as Clang's `-ffixed-r15` puts it, so that
    // the copies from and to it are the only code that names it. GNU
    // extension: GCC manual, "Global Register Variables".
    for register in fixed.iter() {
        push_feature(&mut features, "+reserve-");
        features.push_str(crate::ir::FixedRegisters::NAMES[usize::from(register)]);
    }
    if data.target.is_some() || !features.is_empty() {
        api.string_attribute(function, "target-features", &features);
    }
}

/// Starts the next entry of a feature list with `text`.
fn push_feature(features: &mut ArenaString<'_>, text: &str) {
    if !features.is_empty() {
        features.push(',');
    }
    features.push_str(text);
}

/// LLVM's `x86_intrcc` calling convention, `CallingConv::X86_INTR`.
const X86_INTERRUPT: u32 = 83;

/// Marks a function whose floating operations keep their exceptions, as
/// Clang marks every function under `-ffp-exception-behavior=strict`; its
/// floating operations are LLVM's constrained intrinsics, and its calls
/// are marked too (`function.rs`). Otherwise marks what the program gives
/// up of IEC 60559 semantics, as Clang marks each function it defines:
/// `no-signed-zeros-fp-math` under `-fno-signed-zeros` and
/// `no-trapping-math` under `-fno-trapping-math`, which LLVM's code
/// generator reads; the operations carry the rest as fast-math flags.
fn floating_point<'id>(api: &Session<'id>, function: Val<'id>, module: &Module<'_>, strict: bool) {
    if strict {
        api.attribute(function, FUNCTION_INDEX, "strictfp", 0, None, false);
        return;
    }
    let flags = module.fast_math();
    if flags.no_signed_zeros {
        api.string_attribute(function, "no-signed-zeros-fp-math", "true");
    }
    if flags.no_trapping {
        api.string_attribute(function, "no-trapping-math", "true");
    }
}

/// The library functions LLVM 23's `InferFunctionAttrs` declares
/// `memory(none)` whose results depend on the rounding mode: `nearbyint`
/// rounds to an integer in it and `cbrt` computes in it.
/// C99: §7.12.9.3 paragraph 2, p. 232; PDF p. 244; §7.12.7.1 paragraph 2,
/// p. 228; PDF p. 240.
/// The others that pass declares so (`fabs`, `ceil`, `floor`, `round`,
/// `roundeven`, `trunc`, `copysign`, `fmax`, `fmin`) are exact in every
/// mode, and `rint`, `lrint` and `llrint` write `errno` memory to it.
const ROUNDING_DEPENDENT: [&str; 6] = [
    "nearbyint",
    "nearbyintf",
    "nearbyintl",
    "cbrt",
    "cbrtf",
    "cbrtl",
];

/// Marks a declared library function whose result depends on the rounding
/// mode, but which LLVM would otherwise declare reading no memory
/// ([`ROUNDING_DEPENDENT`]), `nobuiltin` where the floating environment is
/// observable (`Module::floating_environment_access`): with `memory(none)`
/// LLVM merges two calls of the same operand across a change of the mode
/// (`fesetround`) and hoists one out of a loop that changes it, so a
/// `nearbyint(0.5)` rounding upward gives the result of an earlier call
/// rounding to nearest. Clang calls these through constrained intrinsics
/// there; bcc calls the library, which LLVM then knows by name only.
/// C99: §7.6 paragraph 1, p. 187; PDF p. 199 (a control mode affects the
/// arithmetic that follows); §7.6.1 paragraph 2, p. 189; PDF p. 201
/// (`FENV_ACCESS`).
fn rounding_dependent<'id>(
    api: &Session<'id>,
    function: Val<'id>,
    module: &Module<'_>,
    name: &str,
) {
    if module.floating_environment_access() && ROUNDING_DEPENDENT.contains(&name) {
        api.attribute(function, FUNCTION_INDEX, "nobuiltin", 0, None, false);
    }
}

/// Marks a declared math function that computes without effects but for
/// `errno` as reading and writing no memory under `-fno-math-errno`, as
/// Clang does (it calls the ones LLVM has intrinsics for through them), so
/// LLVM may treat a call as an operation: compute `sqrt` with an
/// instruction, hoist, vectorize or remove it. Not where the program
/// takes the function's name for its own (`-fno-builtin`, a freestanding
/// program), nor where the floating environment is observable
/// (`Module::floating_environment_access`: `FENV_ACCESS`, a constant
/// rounding mode, `-frounding-math`): there a math function reads the
/// rounding mode and raises flags, so LLVM must neither remove an unused
/// call nor move one across `llvm.set.rounding` or `fesetround`.
/// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §F.9 paragraph 6,
/// pp. 454-455; PDF pp. 466-467.
fn math_without_errno<'id>(
    api: &Session<'id>,
    function: Val<'id>,
    module: &Module<'_>,
    name: &str,
) {
    if !module.fast_math().no_math_errno
        || !crate::builtins::computes_without_errno(name)
        || module.floating_environment_access()
    {
        return;
    }
    let builtin = match module.library_builtins() {
        | LibraryBuiltins::All => true,
        | LibraryBuiltins::None => false,
        | LibraryBuiltins::Except(names) => !names.contains(&name),
    };
    if builtin {
        for keyword in ["nounwind", "willreturn"] {
            api.attribute(function, FUNCTION_INDEX, keyword, 0, None, false);
        }
        // `memory(none)`: LLVM encodes no effect on any location as 0.
        api.attribute(function, FUNCTION_INDEX, "memory", 0, None, false);
    }
}

/// Marks a function in which LLVM must not treat library functions as
/// builtins, as Clang marks every function under `-fno-builtin`
/// (`no-builtins`) and `-fno-builtin-NAME` (`no-builtin-NAME`); LLVM's
/// library-call simplification and loop-idiom recognition read them.
fn library_builtins<'id>(
    api: &Session<'id>,
    function: Val<'id>,
    builtins: LibraryBuiltins<'_>,
    arena: &Bump,
) {
    match builtins {
        | LibraryBuiltins::All => {},
        | LibraryBuiltins::None => api.string_attribute(function, "no-builtins", ""),
        | LibraryBuiltins::Except(names) =>
            for name in names {
                api.string_attribute(function, format_in!(arena, "no-builtin-{name}"), "");
            },
    }
}
