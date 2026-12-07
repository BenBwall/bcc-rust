//! Which function definitions GCC lowers, and in what order: it gimplifies
//! a body, and gives the fallthrough warnings, only for a function it
//! emits, and takes the `static inline` functions something uses from a
//! stack as it reaches them.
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
    /// What GCC held for the end of the unit, in the order it says it:
    /// the functions it always lowers in the order of their definitions,
    /// and after each the `static inline` functions it uses that nothing
    /// before it did, each followed by those it uses in turn
    /// (`analyze_functions` takes them from a stack). One that only a
    /// static object's initializer names, or a function defined before
    /// any of these held a warning, comes after the rest, and so does an
    /// inline definition a later declaration made external; one that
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
        for index in 0..self.unused.late_when_used.len() {
            let function = &self.unused.late_when_used[index];
            if function.emission == Emission::WhenUsed {
                _ = node_of.insert(function.identity, held.len());
                held.push(Some(index));
            }
        }
        // Each use of one of them, in the order written, by its user: a
        // function lowered when used, or anything GCC always lowers.
        let mut uses: ArenaVec<'s, (User, usize)> = ArenaVec::new_in(scratch);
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
                    | Emission::Always => User::Lowered(Some(identity)),
                    // One GCC does not lower uses nothing.
                    | Emission::Never | Emission::IfExternal => continue,
                }
            } else {
                User::Lowered(None)
            };
            uses.push((by, target));
        }
        // The uses by user, each user's in the order written.
        let mut by_user: ArenaVec<'s, (u64, usize, usize)> = ArenaVec::new_in(scratch);
        for (at, &(user, target)) in uses.iter().enumerate() {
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
        for at in 0..self.unused.late_emitted.len() {
            let (identity, length) = self.unused.late_emitted[at];
            for index in next..length {
                order.push(self.unused.late_return_flow[index]);
            }
            next = next.max(length);
            // The first use is taken first: push in reverse.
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
        // Those a function without a record here uses, or an initializer.
        for &(user, target) in uses.iter().rev() {
            if matches!(user, User::Lowered(_)) {
                stack.push(target);
            }
        }
        self.gcc_take_used(
            &held,
            &by_user,
            &mut stack,
            &mut done,
            &mut order,
            &mut lowered,
        );
        // An inline definition is lowered if the unit made it external.
        for index in 0..self.unused.late_when_used.len() {
            let function = &self.unused.late_when_used[index];
            if function.emission == Emission::IfExternal {
                let binding = function.binding;
                if !self.is_inline_definition(binding) {
                    self.gcc_take_held(Some(index), &mut order, &mut lowered);
                }
            }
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
    /// functions in, once one it lowers only when used holds a warning: a
    /// function it always lowers is where those it uses follow.
    pub(in crate::translation_phases::semantic_analysis::reachability) fn gcc_note_emitted_function(
        &mut self,
    ) {
        if self.unused.late_when_used.is_empty() {
            return;
        }
        let Some(binding) = self.functions.current.and_then(|function| function.binding) else {
            return;
        };
        if self.gcc_emission(Some(binding)) == Emission::Always {
            let identity = self.function_identity(binding);
            let held = self.unused.late_return_flow.len();
            self.unused.late_emitted.push((identity, held));
        }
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
