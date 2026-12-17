//! Inline definitions and `always_inline` calls for the back ends that LLVM
//! does not optimize: the interpreter, the native back end and WebAssembly.
//! Read [`resolve_inline_copies`].
//!
//! Lowering gives an inline-only definition a private copy that records the
//! external function it stands for ([`Module::inline_copy_target`]). The
//! LLVM back end emits the copy as that function's `available_externally`
//! body, as Clang emits a C99 inline definition, so LLVM's always-inliner
//! expands the calls it can and every other call reaches the external
//! definition. This pass makes the same choices on bcc IR so that every back
//! end calls the same definition: it runs the always-inliner's single walk,
//! which also expands the calls of internal `always_inline` functions, as
//! LLVM and GCC do at every optimization level, then points each call still
//! naming a copy at the external function and drops the copies, and with
//! them each internal `always_inline` function that nothing names any more
//! ([`drop_expanded_bodies`]).

use super::{
    draft::Draft,
    inline,
};
use crate::{
    ir::{
        Body,
        Entity,
        FuncId,
        GlobalInit,
        InlineControl,
        InstData,
        Linkage,
        Module,
        Opcode,
        RelocationTarget,
        Symbol,
        SymbolAttributes,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Expands `always_inline` calls as LLVM's always-inliner does at every
/// optimization level, then makes the calls that still name an inline copy
/// call its external function, and removes the copies' bodies.
///
/// LLVM visits the functions in module order, where a copy takes the place
/// of its external function, and expands every call of a function whose
/// body is inline viable at that point: it does not call itself (directly or
/// through its external function). Expanding one function into another can
/// make the second recursive, so the order decides which calls stay calls:
/// with `f` and `g` calling each other, `f` is expanded into its callers and
/// `g`, and `g` then calls itself and is not. Lowering declares the
/// `always_inline` bodies in the order Clang creates them, which the LLVM
/// back end and this walk both follow
/// ([`Unit::declare_items`](crate::lowering)), so all three agree.
///
/// A module with an `always_inline` body runs the walk: an inline copy with
/// an external function, a weak definition, which LLVM expands although the
/// linker may choose another definition, and an internal function, ordinary
/// or nested, whose expansion shows in the frame and return addresses its
/// body takes, as GCC expands it at -O0 too. An internal one that nothing
/// names once its calls are expanded loses its body, as the copies do
/// ([`drop_expanded_bodies`]). A module with only plain inline copies just
/// loses them.
/// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125 (a call may use the inline or
/// the external definition). GNU extension: GCC manual, "Common Function
/// Attributes", `always_inline`.
pub(crate) fn resolve_inline_copies(module: &mut Module<'_>, scratch: &Bump) {
    let ids = scratch.alloc_slice_fill_iter(module.functions().map(|(func, _)| func));
    let mut copies = ArenaVec::new_in(scratch);
    copies.resize(module.functions().count(), None);
    let mut expand = false;
    for (func, function) in module.functions() {
        if let Some(external) = module.inline_copy_target(func) {
            copies[external.index()] = Some(func);
        }
        expand |= function.inlining == InlineControl::Always && function.body.is_some();
    }
    if expand {
        expand_always_inline(module, &copies, |_| true, scratch);
    }
    let targets = scratch.alloc_slice_fill_iter(
        module
            .functions()
            .map(|(func, _)| module.inline_copy_target(func)),
    );
    for &func in &*ids {
        if let Some(body) = &mut module.function_mut(func).body {
            body.retarget_calls(|callee| targets[callee.index()]);
        }
    }
    for &func in &*ids {
        if targets[func.index()].is_some() {
            module.function_mut(func).body = None;
        }
    }
    if expand {
        drop_expanded_bodies(module, scratch);
    }
}

/// Removes the bodies of the plain (not `always_inline`) inline copies for
/// an LLVM pipeline that does not optimize, which Clang gives no
/// `available_externally` body: bcc's optimizer has expanded the calls it
/// chose ([`super::inline`]), and every other call reaches the external
/// definition. C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
pub(crate) fn drop_plain_inline_copies(module: &mut Module<'_>, scratch: &Bump) {
    let mut ids = ArenaVec::new_in(scratch);
    ids.extend(module.functions().filter_map(|(func, function)| {
        (function.inlining != InlineControl::Always && module.inline_copy_target(func).is_some())
            .then_some(func)
    }));
    for func in ids {
        module.function_mut(func).body = None;
    }
}

/// Removes the body of each internal `always_inline` function that nothing
/// names any more, as GCC and LLVM's always-inliner emit no code for one
/// whose calls were all expanded, at every optimization level. Something
/// names a function by calling it or taking its address in another
/// function's body, by an address or a label address in a global's
/// initializer, as an alias's or an indirect function's target, or as a
/// constructor or destructor; `used` keeps it too. A body that goes names
/// nothing either, so the functions only it named are looked at again.
///
/// Emitting the body anyway was more than wasted code: an assembly
/// statement that defines a label is then assembled twice, once in the
/// caller's copy and once here, and the assembler refuses the second
/// definition. (Two copies in one unit still clash, as with GCC.) What a
/// template names in its text is not followed, as in GCC, where such a
/// function needs `used`.
/// GNU extension: GCC manual, "Common Function Attributes", `always_inline`.
fn drop_expanded_bodies(module: &mut Module<'_>, scratch: &Bump) {
    let count = module.functions().count();
    let mut uses = ArenaVec::new_in(scratch);
    uses.resize(count, 0_usize);
    let count_targets = |attributes: SymbolAttributes<'_>, uses: &mut [usize]| {
        for symbol in [attributes.alias, attributes.ifunc] {
            if let Some(Symbol::Function(target)) = symbol {
                uses[target.index()] += 1;
            }
        }
    };
    for (func, function) in module.functions() {
        count_targets(function.attributes, &mut uses);
        if let Some(body) = &function.body {
            named_functions(body, func, |callee| uses[callee.index()] += 1);
        }
    }
    for (_, global) in module.globals() {
        count_targets(global.attributes, &mut uses);
        let Some(GlobalInit::Bytes { relocations, .. }) = global.init else {
            continue;
        };
        for relocation in relocations {
            let (RelocationTarget::Symbol(Symbol::Function(func))
            | RelocationTarget::Label { func, .. }
            | RelocationTarget::LabelDifference { func, .. }) = relocation.target
            else {
                continue;
            };
            uses[func.index()] += 1;
        }
    }
    for init in module.init_functions() {
        uses[init.func.index()] += 1;
    }
    let expanded = |module: &Module<'_>, func: FuncId| {
        let function = module.function(func);
        function.inlining == InlineControl::Always
            && function.linkage == Linkage::Internal
            && function.body.is_some()
            && !function.attributes.used
    };
    let mut unnamed = ArenaVec::new_in(scratch);
    unnamed.extend(
        module
            .functions()
            .map(|(func, _)| func)
            .filter(|&func| uses[func.index()] == 0 && expanded(module, func)),
    );
    while let Some(func) = unnamed.pop() {
        let Some(body) = module.function_mut(func).body.take() else {
            continue;
        };
        let mut released = ArenaVec::new_in(scratch);
        named_functions(&body, func, |callee| released.push(callee));
        for callee in released {
            uses[callee.index()] -= 1;
            if uses[callee.index()] == 0 && expanded(module, callee) {
                unnamed.push(callee);
            }
        }
    }
}

/// Visits each function `body` calls or takes the address of, once for
/// each time, other than `owner`, whose body it is: a function that names
/// only itself is named by nothing.
fn named_functions(body: &Body<'_>, owner: FuncId, mut visit: impl FnMut(FuncId)) {
    for block in body.blocks() {
        for &inst in body.block_insts(block) {
            if let InstData::Call { func, .. } | InstData::FuncAddr { func } = *body.inst(inst)
                && func != owner
            {
                visit(func);
            }
        }
    }
}

/// Expands the calls of the `always_inline` functions whose `object_size`
/// queries need the caller's pointer, directly or through an
/// `always_inline` function they call, with the always-inliner's walk
/// ([`resolve_inline_copies`]). The LLVM back end would leave these calls
/// to LLVM's always-inliner, which expands them all the same, but after
/// bcc answered the queries: expanding them first lets
/// [`super::resolve_object_sizes`] see the caller's object, and every back
/// end then gets the same answers. The copies stay for LLVM. The other
/// back ends had every call expanded already ([`resolve_inline_copies`]).
/// GNU extension: GCC manual, "Object Size Checking".
pub(super) fn expand_object_size_wrappers(module: &mut Module<'_>, scratch: &Bump) {
    let count = module.functions().count();
    let mut copies = ArenaVec::new_in(scratch);
    copies.resize(count, None);
    let mut asks = ArenaVec::new_in(scratch);
    asks.resize(count, false);
    for (func, function) in module.functions() {
        if let Some(external) = module.inline_copy_target(func) {
            copies[external.index()] = Some(func);
        }
        asks[func.index()] = function.inlining == InlineControl::Always
            && function
                .body
                .as_ref()
                .is_some_and(super::object_size::has_queries);
    }
    // A wrapper that calls an asking wrapper asks too, once expanded.
    let mut changed = true;
    while changed {
        changed = false;
        for (func, function) in module.functions() {
            if asks[func.index()] || function.inlining != InlineControl::Always {
                continue;
            }
            let Some(body) = &function.body else { continue };
            let calls_asking =
                body.blocks().any(|block| {
                    body.block_insts(block).iter().any(|&inst| match *body.inst(inst) {
                    | InstData::Call { func: callee, .. } =>
                        asks[callee.index()]
                            || copies[callee.index()].is_some_and(|copy| asks[copy.index()]),
                    | _ => false,
                })
                });
            if calls_asking {
                asks[func.index()] = true;
                changed = true;
            }
        }
    }
    if asks.contains(&true) {
        expand_always_inline(module, &copies, |callee| asks[callee.index()], scratch);
    }
}

/// The always-inliner's walk over the functions `wanted` accepts: in the
/// module order LLVM sees, with each copy in its external function's place
/// (`copies`, by external function), expands every call of an inline
/// viable `always_inline` body.
///
/// LLVM takes one body at a time and expands its calls in every function.
/// What a function becomes depends only on the bodies before it in the
/// order as the walk reached them, so each function is instead rewritten
/// once with every step it has calls for ([`expand_steps`]): a body in the
/// order first with the steps before it, which is what the walk copies
/// when it reaches that body, and then every function with the steps that
/// remain for it. A function that calls many `always_inline` functions, as
/// code written with the x86 intrinsics does, is then lifted and lowered
/// once or twice rather than once for each of them, and read once however
/// many of them it calls.
fn expand_always_inline(
    module: &mut Module<'_>,
    copies: &[Option<FuncId>],
    wanted: impl Fn(FuncId) -> bool,
    scratch: &Bump,
) {
    let ids = scratch.alloc_slice_fill_iter(module.functions().map(|(func, _)| func));
    let mut function_scratch = Bump::new();
    let order =
        scratch.alloc_slice_fill_iter(module.functions().filter_map(|(func, _)| {
            match copies[func.index()] {
                | Some(copy) => Some(copy),
                | None if module.inline_copy_target(func).is_some() => None,
                | None => Some(func),
            }
        }));
    // Copying a body moves no function's address to where it was not, so
    // one answer serves every step.
    let indirect_returns_twice = module.returns_twice_escapes();
    let nothrow = inline::nothrow_functions(module, scratch);
    let mut steps = ArenaVec::new_in(scratch);
    let mut step_of = ArenaVec::new_in(scratch);
    step_of.resize(ids.len(), None);
    for &callee in &*order {
        let function = module.function(callee);
        if function.inlining != InlineControl::Always || !wanted(callee) || function.body.is_none()
        {
            continue;
        }
        let external = module.inline_copy_target(callee);
        step_of[callee.index()] = Some(steps.len());
        if let Some(external) = external {
            step_of[external.index()] = Some(steps.len());
        }
        steps.push(Step {
            callee,
            external,
            viable: false,
            own_stack: false,
        });
    }
    for at in 0..steps.len() {
        let step = &steps[at];
        let (callee, external) = (step.callee, step.external);
        expand_steps(
            module,
            callee,
            &steps[..at],
            0,
            (&step_of, &nothrow),
            &function_scratch,
        );
        function_scratch.reset();
        let body = module
            .function(callee)
            .body
            .as_ref()
            .expect("a step has a body");
        let own_stack = body.blocks().any(|block| {
            body.block_insts(block)
                .iter()
                .any(|&inst| body.inst(inst).opcode() == Opcode::DynAlloca)
        });
        let names_callee = |func: FuncId| func == callee || Some(func) == external;
        let viable = viable(module, callee, body, names_callee, indirect_returns_twice);
        steps[at] = Step {
            callee,
            external,
            viable,
            own_stack,
        };
    }
    for &user in &*ids {
        // A body in the order has had the steps before its own.
        let from = step_of[user.index()]
            .filter(|&step| steps[step].callee == user)
            .map_or(0, |step| step + 1);
        expand_steps(
            module,
            user,
            &steps[from..],
            from,
            (&step_of, &nothrow),
            &function_scratch,
        );
        function_scratch.reset();
    }
}

/// One step of the walk: an `always_inline` body in its place in the order.
#[derive(Clone, Copy)]
struct Step {
    callee:    FuncId,
    /// The external function a copy stands for, whose calls are the copy's.
    external:  Option<FuncId>,
    /// Whether the body was inline viable when the walk reached it
    /// ([`viable`]): after the steps before it.
    viable:    bool,
    /// Whether the body allocates dynamically ([`inline::Site::own_stack`]).
    own_stack: bool,
}

/// Whether `body` can be expanded into its callers: LLVM's inline viability
/// (`isInlineViable`). The body does not call itself, start a variadic
/// argument list, branch indirectly, or call a function that may return
/// twice unless it may itself (`indirect_returns_twice` says whether any
/// indirect call may be one: [`Module::returns_twice_escapes`]). A variadic
/// body without `va_start` and one
/// with dynamic allocation are viable, as in LLVM; [`expand_steps`] brackets
/// the second with a stack save and restore, as LLVM's inliner does.
fn viable(
    module: &Module<'_>,
    func: FuncId,
    body: &Body<'_>,
    names_callee: impl Fn(FuncId) -> bool,
    indirect_returns_twice: bool,
) -> bool {
    if body.has_indirect_control() {
        return false;
    }
    let returns_twice = module.returns_twice(func);
    body.blocks().all(|block| {
        body.block_insts(block)
            .iter()
            .all(|&inst| match *body.inst(inst) {
                | InstData::Call { func, .. } =>
                    !names_callee(func) && (returns_twice || !module.returns_twice(func)),
                | InstData::CallIndirect { .. } => returns_twice || !indirect_returns_twice,
                // GCC never copies a function that reads its own incoming
                // registers or returns through `__builtin_return`.
                | ref data => !matches!(
                    data.opcode(),
                    Opcode::VaStart | Opcode::ApplyArgs | Opcode::Apply | Opcode::ApplyReturn
                ),
            })
    })
}

/// Takes `user` through `steps`: expands every call of a step's body in
/// `user`, and those the copies bring in. A step whose body is not viable,
/// or is `user`'s own, keeps its calls. `first` is the place of `steps[0]`
/// in the walk, where `step_of` counts from, by function. A callee that
/// allocates dynamically gets its own stack region
/// ([`inline::Site::own_stack`]).
///
/// The walk takes the steps in order, and at each expands the calls `user`
/// then has. A body was taken through the steps before its own when the
/// walk reached it, so a call it keeps names a later step, or one that
/// keeps its calls everywhere; a copy therefore never brings in a call
/// that an earlier step should have expanded, and which calls are
/// expanded does not depend on the order. So each block is read once: its
/// calls are expanded together, whatever their steps, and then only the
/// blocks copied in are read for the calls they brought, starting at the
/// first of them: stepping over the blocks already read for each round
/// made a chain of `n` bodies, each calling the next, cost `n` squared.
/// Finding each
/// step's calls by reading all of `user` again made a function that calls
/// `n` different bodies cost `n` squared.
fn expand_steps(
    module: &mut Module<'_>,
    user: FuncId,
    steps: &[Step],
    first: usize,
    (step_of, nothrow): (&[Option<usize>], &[bool]),
    scratch: &Bump,
) {
    let expanded = |data: &InstData| {
        let InstData::Call { func, .. } = *data else {
            return None;
        };
        step_of[func.index()]
            .and_then(|step| step.checked_sub(first))
            .and_then(|offset| steps.get(offset))
            .filter(|step| step.viable && step.callee != user && step.external != Some(user))
    };
    let Some(body) = &module.function(user).body else {
        return;
    };
    let any = body.blocks().any(|block| {
        body.block_insts(block)
            .iter()
            .any(|&inst| expanded(body.inst(inst)).is_some())
    });
    if !any {
        return;
    }
    let Some(body) = module.function_mut(user).body.take() else {
        return;
    };
    let mut draft = Draft::lift(&body, scratch);
    // Under `-fnon-call-exceptions` a call a `try` guards keeps its callee's
    // frame, through which a trapping instruction unwinds into the call's
    // landing block (`inline.rs`).
    let non_call_exceptions = module.non_call_exceptions();
    // The blocks before this one have been read.
    let mut read = 0;
    loop {
        let blocks = draft.block_count();
        let mut sites = ArenaVec::new_in(scratch);
        for block in draft.alive_blocks_from(read) {
            for (position, &call) in draft.block(block).insts.iter().enumerate() {
                if !draft.is_removed(call)
                    && let Some(step) = expanded(draft.inst(call))
                    && !(non_call_exceptions && inline::guarded(&draft, block, position))
                {
                    sites.push(inline::Site {
                        block,
                        position,
                        call,
                        body: module
                            .function(step.callee)
                            .body
                            .as_ref()
                            .expect("a step has a body"),
                        own_stack: step.own_stack,
                        nothrow,
                    });
                }
            }
        }
        if sites.is_empty() {
            break;
        }
        inline::expand_sites(&mut draft, &sites);
        read = blocks;
    }
    draft.lower(module, user);
}
