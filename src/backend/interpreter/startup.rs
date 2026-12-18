//! GNU indirect functions' resolvers first, then constructors before hosted
//! main, and destructors after it. Constructors run in increasing priority,
//! ties in registration order; destructors in decreasing priority, ties in
//! reverse registration order. This is the order
//! the ELF `.init_array`/`.fini_array` and MinGW `.ctors`/`.dtors` runtimes
//! give the entries LLVM emits for bundled Clang. Destructors run after main
//! returns and after `exit`, among the exit handlers (`exit.rs`), but not
//! after `abort`, `quick_exit` or `_Exit`.
//! C99: §5.1.2.2.3, p. 13; PDF p. 25; §7.20.4.3p2-5, pp. 315-316;
//! PDF pp. 327-328. GNU extension: GCC manual, "Common Function Attributes",
//! constructor/destructor/ifunc.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>

use super::{
    EntryError,
    Fault,
    Host,
    Location,
    Machine,
    Outcome,
    Termination,
    Trap,
    UbKind,
    machine::HostCaller,
    value::{
        Pointer,
        RuntimeValue,
    },
};
use crate::{
    ir::{
        Block,
        Entity,
        FuncId,
        InitKind,
        Module,
        Symbol,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The destructors in run order, the first `unprioritized` of them those
/// without a priority (65535), which the ELF `.fini_array` runs before
/// crtbegin's `__do_global_dtors_aux` and the prioritized ones after it.
pub(super) struct Destructors<'a> {
    pub(super) functions:     ArenaVec<'a, FuncId>,
    pub(super) unprioritized: usize,
}

/// The constructors and the destructors of `module`, each in run order.
pub(super) fn order<'a>(
    module: &Module<'_>,
    arena: &'a Bump,
) -> (ArenaVec<'a, FuncId>, Destructors<'a>) {
    let mut constructors = ArenaVec::new_in(arena);
    let mut destructors = ArenaVec::new_in(arena);
    for init in module.init_functions() {
        match init.kind {
            | InitKind::Constructor => constructors.push((init.priority, init.func)),
            | InitKind::Destructor => destructors.push((init.priority, init.func)),
        }
    }
    // Stable sorts keep registration order among equal constructor
    // priorities; reversing first leaves equal destructor priorities in
    // reverse registration order.
    constructors.sort_by_key(|&(priority, _)| priority);
    destructors.reverse();
    destructors.sort_by_key(|&(priority, _)| std::cmp::Reverse(priority));
    let functions = |list: ArenaVec<'_, (u16, FuncId)>| {
        let mut result = ArenaVec::with_capacity_in(list.len(), arena);
        result.extend(list.iter().map(|&(_, func)| func));
        result
    };
    let unprioritized = destructors
        .iter()
        .take_while(|&&(priority, _)| priority == u16::MAX)
        .count();
    (
        functions(constructors),
        Destructors {
            functions: functions(destructors),
            unprioritized,
        },
    )
}

impl Machine<'_, '_, '_> {
    /// Runs the resolver of each GNU indirect function once, in declaration
    /// order, and binds the function to the one it returns, as the dynamic
    /// linker applies `R_X86_64_IRELATIVE` relocations before any
    /// constructor runs. Returns the outcome if a resolver ended the
    /// program. As GNU ld links an executable, a pointer to the function in
    /// initialized data becomes its choice's address (an `IRELATIVE`
    /// relocation), while code that takes its address keeps one of its own
    /// (the canonical PLT entry), which calls the choice: GCC and Clang
    /// programs see `p == impl` but `f != impl` after `p = f`. A resolver
    /// may return a null pointer, which a call to the function then traps
    /// on; any other result that is no function traps here.
    /// GNU extension: GCC manual, "Common Function Attributes", ifunc.
    pub(super) fn resolve_indirect_functions(
        &mut self,
        host: &mut dyn Host,
    ) -> Result<Option<Outcome>, Trap> {
        let module = self.module;
        for (func, function) in module.functions() {
            let Some(Symbol::Function(resolver)) = function.attributes.ifunc else {
                continue;
            };
            let resolver = module.function_definition(resolver);
            let name = module.function(resolver).name;
            self.enter(name, &[], HostCaller::Loader)?;
            let outcome = self.run(host)?;
            let Termination::Returned(result) = outcome.termination else {
                return Ok(Some(outcome));
            };
            let location = Location {
                func: resolver,
                inst: module
                    .function(resolver)
                    .body
                    .as_ref()
                    .map(|body| body.block_insts(Block::new(0))[0])
                    .ok_or(Trap::BadEntry(EntryError::NotDefined))?,
            };
            let address = match result {
                | Some(RuntimeValue::Ptr(Pointer::NULL)) => Pointer::NULL,
                | result => {
                    let chosen = result
                        .ok_or(Fault::Ub(UbKind::CallThroughNonFunction))
                        .and_then(|pointer| self.memory.function_at(pointer))
                        .map_err(|fault| self.trap(fault, location))?;
                    let chosen = self.definition(chosen);
                    self.indirect[func.index()] = Some(chosen);
                    self.functions[chosen.index()]
                },
            };
            for relocation in &self.ifunc_relocs {
                if relocation.func == func {
                    let value = Pointer {
                        address:    address.address.wrapping_add_signed(relocation.addend),
                        provenance: address.provenance,
                    };
                    self.memory
                        .relocate(relocation.object, relocation.offset, value)
                        .map_err(|fault| self.trap(fault, location))?;
                }
            }
        }
        Ok(None)
    }

    /// Enters a parameterless constructor, or the definition an alias
    /// names.
    pub(super) fn enter_constructor(&mut self, func: FuncId) -> Result<(), Trap> {
        let module = self.module;
        let name = module.function(module.function_definition(func)).name;
        self.enter(name, &[], HostCaller::Constructors)
    }
}

/// A pointer to a GNU indirect function in a global's initializer: `addend`
/// bytes past `func`, at `offset` in `object`.
#[derive(Clone, Copy)]
pub(super) struct IndirectRelocation {
    pub(super) func:   FuncId,
    pub(super) object: Pointer,
    pub(super) offset: u64,
    pub(super) addend: i64,
}
