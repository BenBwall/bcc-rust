//! Which function definitions GCC lowers, and in what order: it gimplifies
//! a body, and gives the fallthrough warnings, only for a function it
//! emits, in the order of the definitions, and puts the `static inline`
//! functions something uses at the front of its queue as it reaches them.
//! GCC: `cgraph_node::finalize_function` and `analyze_functions` in
//! `cgraphunit.cc`.
//! C99: §6.7.4 paragraphs 6-7, pp. 112-113; PDF pp. 124-125; §6.9
//! paragraph 3, p. 140; PDF p. 152.

use rustc_hash::FxBuildHasher;

use crate::{
    translation_phases::semantic_analysis::{
        Analyzer,
        BindingKind,
        Linkage,
        unused::Late,
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
        },
        string_cache::StringCacheId,
    },
};

impl<'s> Analyzer<'_, '_, 's> {
    /// What GCC held for the end of the unit, in the order it says it.
    /// `analyze_functions` queues the symbols it must emit in the order
    /// they were defined (at `-O0` every function not declared `inline`,
    /// an inline definition the unit made external, and every static
    /// object) and lowers them from the front, each followed by the
    /// `static inline` functions it uses that nothing before it did, the
    /// first use first, each followed by those it uses in turn: it puts
    /// the functions a symbol uses at the front of the queue. One that
    /// nothing lowered uses is not lowered, and says nothing. The second
    /// list names the functions lowered.
    pub(in crate::translation_phases::semantic_analysis) fn gcc_late_order(
        &mut self,
    ) -> (ArenaVec<'s, Late>, ArenaVec<'s, StringCacheId>) {
        let scratch = self.scratch;
        let mut order = ArenaVec::new_in(scratch);
        let mut lowered = ArenaVec::new_in(scratch);
        // The functions lowered when used, by identity: those that hold
        // something first, in the order of their definitions, then each
        // other one a use names.
        let mut node_of = ArenaMap::with_hasher_in(FxBuildHasher, scratch);
        let mut held: ArenaVec<'s, Option<usize>> = ArenaVec::new_in(scratch);
        // The inline definitions that hold something, by binding.
        let mut external_of = ArenaMap::with_hasher_in(FxBuildHasher, scratch);
        for index in 0..self.unused.late_when_used.len() {
            let function = &self.unused.late_when_used[index];
            match function.emission {
                | Emission::WhenUsed => {
                    _ = node_of.insert(function.identity, held.len());
                    held.push(Some(index));
                },
                | Emission::IfExternal => _ = external_of.insert(function.binding, index),
                | Emission::Always | Emission::Never => {},
            }
        }
        // Each use of one of them, in the order written, by its user: a
        // function lowered when used, or anything GCC always lowers, with
        // the use's place among the uses.
        let mut uses: ArenaVec<'s, (User, usize, usize)> = ArenaVec::new_in(scratch);
        for at in 0..self.references.len() {
            let reference = self.references[at];
            if reference.dead
                || reference.unlowered
                || self.bindings[reference.binding].kind != BindingKind::Function
                || self.gcc_emission(Some(reference.binding)) != Emission::WhenUsed
            {
                continue;
            }
            let mut node = |identity: StringCacheId| {
                *node_of.entry(identity).or_insert_with(|| {
                    held.push(None);
                    held.len() - 1
                })
            };
            let target = node(self.function_identity(reference.binding));
            let by = if self.bindings[reference.owner].kind == BindingKind::Function {
                let identity = self.function_identity(reference.owner);
                match self.gcc_emission(Some(reference.owner)) {
                    | Emission::WhenUsed => User::Function(node(identity)),
                    // An inline definition the unit made external is
                    // `Always` by now.
                    | Emission::Always => User::Lowered(Some(identity)),
                    // One GCC does not lower uses nothing.
                    | Emission::Never | Emission::IfExternal => continue,
                }
            } else {
                User::Lowered(None)
            };
            uses.push((by, target, self.unused.reference_uses[at]));
        }
        // The uses by user, each user's in the order written.
        let mut by_user: ArenaVec<'s, (u64, usize, usize)> = ArenaVec::new_in(scratch);
        for (at, &(user, target, _)) in uses.iter().enumerate() {
            if let Some(key) = user.key() {
                by_user.push((key, at, target));
            }
        }
        by_user.sort_unstable();
        let used_by = |by_user: &ArenaVec<'s, (u64, usize, usize)>, user: User| {
            let key = user.key().unwrap_or(u64::MAX);
            let start = by_user.partition_point(|entry| entry.0 < key);
            let end = by_user.partition_point(|entry| entry.0 <= key);
            start..end
        };
        let mut done: ArenaVec<'s, bool> = ArenaVec::new_in(scratch);
        done.resize(held.len(), false);
        let mut stack: ArenaVec<'s, usize> = ArenaVec::new_in(scratch);
        let mut next = 0;
        // The next use that is a static object's.
        let mut object_use = 0;
        for at in 0..=self.unused.late_emitted.len() {
            let emitted = self.unused.late_emitted.get(at).copied();
            // The static objects defined before the function ends, each a
            // symbol of its own.
            let before = emitted.map_or(usize::MAX, |emitted| emitted.uses);
            while let Some(&(user, target, place)) = uses.get(object_use)
                && place < before
            {
                object_use += 1;
                if user == User::Lowered(None) {
                    stack.push(target);
                    self.gcc_take_used(
                        &held,
                        &by_user,
                        &mut stack,
                        &mut done,
                        &mut order,
                        &mut lowered,
                    );
                }
            }
            let Some(emitted) = emitted else {
                break;
            };
            for index in next..emitted.held {
                order.push(self.unused.late_return_flow[index]);
            }
            next = next.max(emitted.held);
            // An inline definition that held something is lowered if the
            // unit made it external, which `gcc_emission` now answers.
            let lowers = match self.gcc_emission(Some(emitted.binding)) {
                | Emission::Always => {
                    let index = external_of.get(&emitted.binding).copied();
                    self.gcc_take_held(index, &mut order, &mut lowered);
                    true
                },
                | Emission::IfExternal | Emission::WhenUsed | Emission::Never => false,
            };
            if !lowers {
                continue;
            }
            // The first use is taken first: push in reverse.
            let identity = self.function_identity(emitted.binding);
            for index in used_by(&by_user, User::Lowered(Some(identity))).rev() {
                stack.push(by_user[index].2);
            }
            self.gcc_take_used(
                &held,
                &by_user,
                &mut stack,
                &mut done,
                &mut order,
                &mut lowered,
            );
        }
        for index in next..self.unused.late_return_flow.len() {
            order.push(self.unused.late_return_flow[index]);
        }
        (order, lowered)
    }

    /// Takes the functions on `stack` as GCC's `analyze_functions` does:
    /// each one not yet lowered is lowered, and those it uses come before
    /// the rest, the first use first.
    fn gcc_take_used(
        &self,
        held: &ArenaVec<'s, Option<usize>>,
        by_user: &ArenaVec<'s, (u64, usize, usize)>,
        stack: &mut ArenaVec<'s, usize>,
        done: &mut ArenaVec<'s, bool>,
        order: &mut ArenaVec<'s, Late>,
        lowered: &mut ArenaVec<'s, StringCacheId>,
    ) {
        while let Some(target) = stack.pop() {
            if std::mem::replace(&mut done[target], true) {
                continue;
            }
            self.gcc_take_held(held[target], order, lowered);
            let key = User::Function(target).key().unwrap_or(u64::MAX);
            let start = by_user.partition_point(|entry| entry.0 < key);
            let end = by_user.partition_point(|entry| entry.0 <= key);
            for index in (start..end).rev() {
                stack.push(by_user[index].2);
            }
        }
    }

    /// Appends what the function at `held` in the functions lowered when
    /// used holds, if it holds anything, and names it lowered.
    fn gcc_take_held(
        &self,
        held: Option<usize>,
        order: &mut ArenaVec<'s, Late>,
        lowered: &mut ArenaVec<'s, StringCacheId>,
    ) {
        let Some(held) = held else {
            return;
        };
        let function = &self.unused.late_when_used[held];
        lowered.push(function.identity);
        for at in function.entries.clone() {
            order.push(self.unused.late_when_used_entries[at]);
        }
    }

    /// Notes the end of the current function for the order GCC lowers the
    /// functions in ([`Self::gcc_late_order`]).
    pub(in crate::translation_phases::semantic_analysis::reachability) fn gcc_note_emitted_function(
        &mut self,
    ) {
        let Some(binding) = self.functions.current.and_then(|function| function.binding) else {
            return;
        };
        self.unused.late_emitted.push(EmittedFunction {
            binding,
            held: self.unused.late_return_flow.len(),
            uses: self.functions.use_count(),
        });
    }

    /// Whether GCC lowers the definition of `binding`, which is when it
    /// gimplifies the body and gives these warnings (`-O0`;
    /// `cgraph_node::finalize_function` and `analyze_functions` in
    /// `cgraphunit.cc`): always a function that is not declared `inline`,
    /// a nested one, an external definition and one declared `used`;
    /// never GNU's `extern inline`, which is only for inlining; an inline
    /// definition only if a later declaration makes it external; and a
    /// `static inline` function when something GCC lowers uses it.
    /// C99: §6.7.4 paragraphs 6-7, pp. 112-113; PDF pp. 124-125.
    pub(super) fn gcc_emission(&mut self, binding: Option<usize>) -> Emission {
        let Some(binding) = binding else {
            return Emission::Always;
        };
        let data = self.bindings[binding];
        let entity = self.entity_of(binding);
        if self.retained_by_used(entity) {
            Emission::Always
        } else if data.linkage == Linkage::Internal && self.inline_declared(binding) {
            Emission::WhenUsed
        } else if data.linkage == Linkage::External
            && self.gnu_function_redefinable(self.function_identity(binding))
        {
            Emission::Never
        } else if data.linkage == Linkage::External && self.is_inline_definition(binding) {
            Emission::IfExternal
        } else {
            Emission::Always
        }
    }
}

/// When GCC lowers a function's definition.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::translation_phases::semantic_analysis) enum Emission {
    Always,
    /// When something it lowers uses the function.
    WhenUsed,
    /// When a declaration of the unit makes the definition external.
    IfExternal,
    Never,
}

/// A function definition, where it ends among what GCC held and among the
/// uses of names.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct EmittedFunction {
    binding: usize,
    /// The length of the warnings held for functions GCC always lowers.
    held:    usize,
    /// The number of uses of names, which the references come from.
    uses:    usize,
}

/// A function GCC may not lower, with what was held for it.
pub(in crate::translation_phases::semantic_analysis) struct HeldFunction {
    pub(super) identity: StringCacheId,
    pub(super) binding:  usize,
    pub(super) emission: Emission,
    /// Its entries among those held for such functions.
    pub(super) entries:  std::ops::Range<usize>,
}

/// What uses a function GCC lowers only when used.
#[derive(Clone, Copy, PartialEq, Eq)]
enum User {
    /// Another such function, by its place among them.
    Function(usize),
    /// A function GCC always lowers, by identity, or a static object's
    /// initializer.
    Lowered(Option<StringCacheId>),
}

impl User {
    /// A number for the user, to sort its uses together; none for a
    /// static object's initializer, which is no function.
    fn key(self) -> Option<u64> {
        match self {
            | Self::Function(place) => Some((1 << 32) | place as u64),
            | Self::Lowered(Some(identity)) => Some(u64::from(identity.to_u32())),
            | Self::Lowered(None) => None,
        }
    }
}
