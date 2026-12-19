//! `#pragma weak NAME` and `#pragma weak NAME = TARGET`, which the
//! preprocessor keeps by output-token ordinal for analysis to carry out
//! where each compiler does.
//!
//! GCC applies both forms to the declaration of `NAME` wherever it is:
//! `NAME` becomes weak, and with `TARGET` an alias of it, and a `NAME` the
//! unit never declares is declared once the unit is read, as a weak alias
//! of what `TARGET` names (`handle_pragma_weak`, `maybe_apply_pragma_weak`
//! and `maybe_apply_pending_pragma_weaks` in `gcc/c-family/c-pragma.cc`).
//!
//! Clang carries a pragma out where it reads it, when the name it looks up
//! at file scope is declared there (`NAME`, or `TARGET` in the alias form),
//! and otherwise at the first later declaration of the name with external
//! linkage, block scope included (`Sema::ProcessPragmaWeak`). The alias
//! form then declares `NAME` again, with `TARGET`'s type, as a weak alias of
//! `TARGET` (`Sema::DeclApplyPragmaWeak`), which code after the pragma may
//! call; it does nothing when `TARGET` is itself such an alias, and its code
//! generator leaves out the alias of a `NAME` the unit defines. A name no
//! declaration ever answers gets `weak identifier 'x' never declared` once
//! the unit is read, before Clang's other reports there (no group: only
//! `-w`, `-Wno-everything` and a pragma ignoring `-Weverything` at the
//! pragma silence it). Clang also leaves strong an undefined entity whose
//! reference it emitted before the pragma: code it generates as it reads
//! it, an external function's body and an external object's initializer,
//! holds the reference it made then (`weak-pragma-order.c`).
//!
//! bcc carries the Clang identities' pragmas out between external
//! declarations, those in a function body after it, and refuses by name an
//! alias whose `NAME` is declared with another kind, type or linkage than
//! `TARGET`, which Clang declares twice over.
//! GNU extension: GCC manual, "Weak Pragmas".
//! <https://gcc.gnu.org/onlinedocs/gcc/Weak-Pragmas.html>
//! Clang: `PragmaWeakHandler` in `clang/lib/Parse/ParsePragma.cpp`,
//! `Sema::ActOnPragmaWeakID` and `Sema::ActOnPragmaWeakAlias` in
//! `clang/lib/Sema/SemaDecl.cpp`.
//! C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
//! PDF p. 171.

use rustc_hash::FxBuildHasher;

use super::entities::AliasRequest;
use crate::{
    configuration::DiagnosticGroup,
    translation_phases::{
        SourceVectors,
        parsing::syntax::{
            ExternalDeclaration,
            Identifier,
        },
        semantic_analysis::{
            Analyzer,
            BindingKind,
            Linkage,
            Namespace,
            ReportOrder,
            SemanticErrorKind,
            UnsupportedAttribute,
            Visibility,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// The `#pragma weak` lines analysis has reached and what became of them.
pub(in crate::translation_phases::semantic_analysis) struct WeakPragmaState<'s> {
    /// The next plain and alias pragma to carry out, in the context's lists.
    next_plain:         usize,
    next_alias:         usize,
    /// Clang: each plain pragma reached, in order.
    plain:              ArenaVec<'s, PlainWeak>,
    /// Clang: the alias pragmas whose `TARGET` no declaration has answered
    /// yet, by index.
    pending:            ArenaVec<'s, usize>,
    /// Clang: the names an external function's body or an external object's
    /// initializer has referenced before the last external declaration,
    /// each emitted strong, and those the last one referenced, which a
    /// pragma within it comes before, with where it ends.
    strong_uses:        ArenaMap<'s, StringCacheId, ()>,
    recent_uses:        ArenaVec<'s, StringCacheId>,
    recent_end:         usize,
    /// Where the uses of the external declaration being analyzed begin.
    uses_mark:          usize,
    /// The bindings before the external declaration being analyzed, and
    /// before the one before it, which a pragma within that one follows.
    root_bindings:      usize,
    last_root_bindings: usize,
    /// Clang: the declarations an alias pragma made, which answer no
    /// pragma, and the alias pragmas carried out before analysis reached
    /// them, by index.
    clones:             ArenaMap<'s, usize, ()>,
    consumed:           ArenaMap<'s, usize, ()>,
    /// Clang: each name an alias pragma declared again where it was
    /// declared already, from that pragma on, where a use of the name finds
    /// both declarations.
    ambiguous:          ArenaVec<'s, (StringCacheId, SourceVectors)>,
}

/// Clang: a plain `#pragma weak` as analysis reached it.
#[derive(Clone, Copy)]
struct PlainWeak {
    name:     StringCacheId,
    source:   SourceVectors,
    /// A file-scope declaration answered it where it was read.
    declared: bool,
    /// The bindings from this one on are declarations after it.
    after:    usize,
    /// An emitted reference made the entity strong before it.
    used:     bool,
}

impl<'s> WeakPragmaState<'s> {
    pub(in crate::translation_phases::semantic_analysis) fn new_in(scratch: &'s Bump) -> Self {
        Self {
            next_plain:         0,
            next_alias:         0,
            plain:              ArenaVec::new_in(scratch),
            pending:            ArenaVec::new_in(scratch),
            strong_uses:        ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            recent_uses:        ArenaVec::new_in(scratch),
            recent_end:         0,
            uses_mark:          0,
            root_bindings:      0,
            last_root_bindings: 0,
            clones:             ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            consumed:           ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            ambiguous:          ArenaVec::new_in(scratch),
        }
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Before the external declaration that starts at output-token ordinal
    /// `start`: carries out, under the Clang identities, the pragmas before
    /// it, then those whose declaration the declarations so far supplied.
    pub(in crate::translation_phases::semantic_analysis) fn reach_weak_pragmas(
        &mut self,
        start: usize,
    ) {
        if self.gcc_identity() {
            return;
        }
        self.retry_weak_aliases();
        // Both kinds in the order they were read.
        loop {
            // Between the same two tokens, by where they were read.
            let plain = self
                .context
                .weak_pragmas
                .get(self.attributes.weak.next_plain)
                .filter(|&&(position, ..)| position <= start)
                .map(|&(position, _, source)| (position, self.context.token_position(source)));
            let alias = self
                .context
                .weak_alias_pragmas
                .get(self.attributes.weak.next_alias)
                .filter(|pragma| pragma.position <= start)
                .map(|pragma| (pragma.position, self.context.token_position(pragma.source)));
            match (plain, alias) {
                | (Some(plain), Some(alias)) if alias < plain => self.reach_weak_alias(),
                | (Some(_), _) => self.reach_plain_weak(),
                | (None, Some(_)) => self.reach_weak_alias(),
                | (None, None) => break,
            }
        }
        let recent = std::mem::replace(
            &mut self.attributes.weak.recent_uses,
            ArenaVec::new_in(self.scratch),
        );
        for name in recent {
            _ = self.attributes.weak.strong_uses.insert(name, ());
        }
        self.attributes.weak.uses_mark = self.use_count();
        self.attributes.weak.last_root_bindings = self.attributes.weak.root_bindings;
        self.attributes.weak.root_bindings = self.bindings.len();
    }

    /// Clang: the next plain pragma, where analysis reached it.
    fn reach_plain_weak(&mut self) {
        let (position, name, source) = self.context.weak_pragmas[self.attributes.weak.next_plain];
        self.attributes.weak.next_plain += 1;
        let declared = self.lookup(Namespace::Ordinary, name).is_some();
        // A pragma within the last external declaration follows the
        // declarations before it.
        let after = if position < self.attributes.weak.recent_end {
            self.attributes.weak.last_root_bindings
        } else {
            self.bindings.len()
        };
        // Clang emits a function's body after a pragma within it.
        let used = self.attributes.weak.strong_uses.contains_key(&name)
            || position >= self.attributes.weak.recent_end
                && self.attributes.weak.recent_uses.contains(&name);
        self.attributes.weak.plain.push(PlainWeak {
            name,
            source,
            declared,
            after,
            used,
        });
    }

    /// Clang: the next alias pragma, where analysis reached it.
    fn reach_weak_alias(&mut self) {
        let index = self.attributes.weak.next_alias;
        self.attributes.weak.next_alias += 1;
        if self.attributes.weak.consumed.contains_key(&index) {
            return;
        }
        let pragma = self.context.weak_alias_pragmas[index];
        match self.lookup(Namespace::Ordinary, pragma.target) {
            | Some(entry)
                if matches!(
                    self.bindings[entry.binding].kind,
                    BindingKind::Object | BindingKind::Function
                ) =>
                self.clang_weak_alias(index, entry.binding),
            | _ => self.attributes.weak.pending.push(index),
        }
    }

    /// After external declaration `root`: notes, under the Clang
    /// identities, the names its emitted code referenced.
    pub(in crate::translation_phases::semantic_analysis) fn leave_weak_pragma_root(
        &mut self,
        root: ExternalDeclaration<'tu>,
    ) {
        if self.gcc_identity() || self.context.weak_pragmas.len() == self.attributes.weak.next_plain
        {
            return;
        }
        // Clang generates a function's body when it has read it if it must
        // emit it there, and defers the rest to the end of the unit.
        let emitted = match root {
            | ExternalDeclaration::FunctionDefinition(definition)
            | ExternalDeclaration::RecoveredFunctionDefinition(definition) => definition
                .declarator
                .identifier()
                .and_then(|name| self.lookup(Namespace::Ordinary, name.name))
                .is_some_and(|entry| self.emitted_where_defined(entry.binding, definition)),
            | _ => false,
        };
        let mark = self.attributes.weak.uses_mark;
        let uses = self.eagerly_emitted_uses(mark, emitted);
        let mut names = ArenaVec::new_in(self.scratch);
        names.extend(
            uses.iter()
                .filter(|&&binding| self.bindings[binding].linkage == Linkage::External)
                .map(|&binding| self.bindings[binding].name.name),
        );
        self.attributes.weak.recent_uses = names;
        self.attributes.weak.recent_end = self.functions.emission.root_end;
    }

    /// A function definition's declarator was bound: under the Clang
    /// identities, carries out the alias pragmas waiting for it, as Clang
    /// does before the function's body.
    pub(in crate::translation_phases::semantic_analysis) fn weak_alias_targets_declared(&mut self) {
        if !self.attributes.weak.pending.is_empty() && !self.gcc_identity() {
            self.retry_weak_aliases();
        }
    }

    /// Carries out the alias pragmas whose `TARGET` a declaration with
    /// external linkage now answers (Clang's `ProcessPragmaWeak` does it at
    /// that declaration).
    fn retry_weak_aliases(&mut self) {
        let mut index = 0;
        while index < self.attributes.weak.pending.len() {
            let pragma = self.context.weak_alias_pragmas[self.attributes.weak.pending[index]];
            match self.lookup(Namespace::Ordinary, pragma.target) {
                // A declaration an alias pragma made answers none.
                | Some(entry)
                    if matches!(
                        self.bindings[entry.binding].kind,
                        BindingKind::Object | BindingKind::Function
                    ) && self.bindings[entry.binding].linkage == Linkage::External
                        && !self.attributes.weak.clones.contains_key(&entry.binding) =>
                {
                    let pending = self.attributes.weak.pending.remove(index);
                    self.clang_weak_alias(pending, entry.binding);
                },
                | _ => index += 1,
            }
        }
    }

    /// Clang: `#pragma weak NAME = TARGET` once `TARGET` is `target`:
    /// declares `NAME` again, with `target`'s type, as a weak alias of it
    /// (`Sema::DeclClonePragmaWeak`), unless `TARGET` is itself an alias.
    /// A `NAME` declared already stays declared beside the new one, so a
    /// later use of it is ambiguous, and its code generator leaves out the
    /// alias of a `NAME` whose definition it emits. bcc refuses by name an
    /// alias of a `NAME` declared before with another kind, type or
    /// linkage, with an assembler label, or with a definition it does not
    /// emit, where Clang makes a second symbol of the name.
    fn clang_weak_alias(&mut self, index: usize, target: usize) {
        let pragma = self.context.weak_alias_pragmas[index];
        // An alias of itself is a cycle.
        if pragma.target == pragma.name {
            self.error(SemanticErrorKind::AliasCycle, pragma.source, None, None);
            return;
        }
        // An `ifunc` is no alias here.
        let target_identity = self.function_identity(target);
        if self.attributes.aliases.iter().any(|request| {
            !request.ifunc && self.function_identity(request.binding) == target_identity
        }) {
            return;
        }
        let model = self.bindings[target];
        if let Some(entry) = self.lookup(Namespace::Ordinary, pragma.name) {
            let existing = entry.binding;
            self.attributes
                .weak
                .ambiguous
                .push((pragma.name, pragma.source));
            if self.emits_definition(existing) {
                return;
            }
            let data = self.bindings[existing];
            let labelled = self
                .assembler_labels()
                .contains_key(&self.function_identity(existing));
            let compatible = data.kind == model.kind
                && data.linkage == Linkage::External
                && data.duration == model.duration
                && !labelled
                && !self.has_any_definition(existing)
                && if model.kind == BindingKind::Object {
                    self.types.object_composite(data.ty, model.ty).is_some()
                } else {
                    self.types.composite(data.ty, model.ty).is_some()
                };
            if !compatible {
                self.refuse(UnsupportedAttribute::WeakPragmaAlias, pragma.source);
                return;
            }
            // The new declaration has its own visibility.
            let entity = self.entity_of(existing);
            self.attributes.entity(entity).visibility = None;
        }
        let binding = self.bindings.len();
        self.bind(
            Identifier {
                name:           pragma.name,
                source_vectors: pragma.source,
            },
            model.ty,
            model.kind,
            Linkage::External,
            model.duration,
            None,
        );
        if self.bindings.len() == binding {
            return;
        }
        _ = self.attributes.weak.clones.insert(binding, ());
        let identity = self.function_identity(binding);
        if self.attributes.alias_names.contains_key(&identity) {
            return;
        }
        self.request_weak_alias(binding, pragma.target, pragma.source);
    }

    /// Clang: a use of `name`, which no declaration answers, that follows
    /// an alias pragma declaring it within the same external declaration:
    /// carries the pragma out here if `TARGET` is declared, as Clang has
    /// where it read the pragma or `TARGET`'s declaration. Returns whether
    /// it declared `name`.
    pub(in crate::translation_phases::semantic_analysis) fn weak_alias_on_demand(
        &mut self,
        name: Identifier,
    ) -> bool {
        if self.context.weak_alias_pragmas.is_empty()
            || self.gcc_identity()
            || self.lookup(Namespace::Ordinary, name.name).is_some()
        {
            return false;
        }
        let Some(used_at) = self.context.token_position(name.source_vectors) else {
            return false;
        };
        for index in 0..self.context.weak_alias_pragmas.len() {
            let pragma = self.context.weak_alias_pragmas[index];
            let waiting = if index >= self.attributes.weak.next_alias {
                !self.attributes.weak.consumed.contains_key(&index)
            } else {
                self.attributes.weak.pending.contains(&index)
            };
            if pragma.name != name.name
                || !waiting
                || self
                    .context
                    .token_position(pragma.source)
                    .is_none_or(|at| at >= used_at)
            {
                continue;
            }
            // `TARGET` at file scope, as Clang looks it up for the pragma,
            // or a block-scope declaration of it with external linkage.
            let object_or_function = |analyzer: &Self, binding: usize| {
                matches!(
                    analyzer.bindings[binding].kind,
                    BindingKind::Object | BindingKind::Function
                ) && !analyzer.attributes.weak.clones.contains_key(&binding)
            };
            let target = self
                .lookup_at(Namespace::Ordinary, pragma.target, 0)
                .map(|entry| entry.binding)
                .filter(|&binding| object_or_function(self, binding))
                .or_else(|| {
                    self.lookup(Namespace::Ordinary, pragma.target)
                        .map(|entry| entry.binding)
                        .filter(|&binding| {
                            object_or_function(self, binding)
                                && self.bindings[binding].linkage == Linkage::External
                        })
                });
            let Some(target) = target else {
                continue;
            };
            if index >= self.attributes.weak.next_alias {
                _ = self.attributes.weak.consumed.insert(index, ());
            } else {
                self.attributes
                    .weak
                    .pending
                    .retain(|&pending| pending != index);
            }
            let scope = std::mem::replace(&mut self.scope, 0);
            self.clang_weak_alias(index, target);
            self.scope = scope;
            return self.lookup(Namespace::Ordinary, name.name).is_some();
        }
        false
    }

    /// Clang: a use of `binding`, `name`, after an alias pragma declared
    /// the name a second time is ambiguous.
    pub(in crate::translation_phases::semantic_analysis) fn weak_alias_ambiguity(
        &mut self,
        binding: usize,
        name: Identifier,
    ) {
        if self.attributes.weak.ambiguous.is_empty()
            && self.attributes.weak.next_alias == self.context.weak_alias_pragmas.len()
            || self.bindings[binding].linkage == Linkage::None
            || self.gcc_identity()
        {
            return;
        }
        let Some(used_at) = self.context.token_position(name.source_vectors) else {
            return;
        };
        let before = |source: SourceVectors| {
            self.context
                .token_position(source)
                .is_some_and(|at| at < used_at)
        };
        let carried_out = self
            .attributes
            .weak
            .ambiguous
            .iter()
            .any(|&(ambiguous, source)| ambiguous == name.name && before(source));
        // A pragma within this external declaration, which analysis reaches
        // after it, whose `TARGET` is declared at file scope: Clang declared
        // `NAME` again where it read it.
        let waiting =
            (self.attributes.weak.next_alias..self.context.weak_alias_pragmas.len()).any(|index| {
                let pragma = self.context.weak_alias_pragmas[index];
                pragma.name == name.name
                    && pragma.target != pragma.name
                    && !self.attributes.weak.consumed.contains_key(&index)
                    && before(pragma.source)
                    && self
                        .lookup_at(Namespace::Ordinary, pragma.target, 0)
                        .is_some_and(|entry| {
                            matches!(
                                self.bindings[entry.binding].kind,
                                BindingKind::Object | BindingKind::Function
                            )
                        })
            });
        let ambiguous = carried_out || waiting;
        if ambiguous {
            self.error(
                SemanticErrorKind::AmbiguousWeakAlias,
                name.source_vectors,
                Some(name.name),
                None,
            );
        }
    }

    /// Makes `binding` a weak alias of the symbol `target`.
    fn request_weak_alias(&mut self, binding: usize, target: StringCacheId, source: SourceVectors) {
        let identity = self.function_identity(binding);
        _ = self.attributes.alias_names.insert(identity, binding);
        self.attributes.aliases.push(AliasRequest {
            binding,
            target,
            source,
            emitted: true,
            ifunc: false,
            pragma: true,
        });
        let entity = self.entity_of(binding);
        self.attributes.entity(entity).weak = true;
    }

    /// Once the unit is analyzed: the pragmas' effect on the entities they
    /// name, each identity's way, and Clang's warning for a name no
    /// declaration answered.
    pub(super) fn finish_weak_pragmas(&mut self) {
        if self.gcc_identity() {
            self.gcc_weak_aliases();
            self.apply_weak_pragmas(None);
            return;
        }
        self.reach_weak_pragmas(usize::MAX);
        // Clang carries an alias pragma out at a block-scope declaration of
        // `TARGET` with external linkage too.
        let mut index = 0;
        while index < self.attributes.weak.pending.len() {
            let pragma = self.context.weak_alias_pragmas[self.attributes.weak.pending[index]];
            let declared = (0..self.bindings.len()).find(|&binding| {
                let data = self.bindings[binding];
                data.name.name == pragma.target
                    && data.scope != 0
                    && data.linkage == Linkage::External
                    && matches!(data.kind, BindingKind::Object | BindingKind::Function)
            });
            match declared {
                | Some(binding) => {
                    let pending = self.attributes.weak.pending.remove(index);
                    self.clang_weak_alias(pending, binding);
                },
                | None => index += 1,
            }
        }
        let mut applied = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        // The names no declaration answered, by the name Clang keys them
        // on, in its order: by the first pragma of each name, and once for
        // each alias name.
        let mut undeclared: ArenaVec<'_, (StringCacheId, Option<StringCacheId>, SourceVectors)> =
            ArenaVec::new_in(self.scratch);
        for index in 0..self.attributes.weak.plain.len() {
            let pragma = self.attributes.weak.plain[index];
            let answered = pragma.declared
                || (pragma.after..self.bindings.len()).any(|binding| {
                    let data = self.bindings[binding];
                    data.name.name == pragma.name
                        && data.linkage == Linkage::External
                        && matches!(data.kind, BindingKind::Object | BindingKind::Function)
                        && !self.attributes.weak.clones.contains_key(&binding)
                });
            if !answered {
                undeclared.push((pragma.name, None, pragma.source));
                continue;
            }
            // Clang emitted the entity's reference strong before the pragma,
            // or the entity itself, as it emits an alias or an indirect
            // function where it is declared.
            if pragma.used && !self.defined_in_unit(pragma.name)
                || self.attributes.aliases.iter().any(|request| {
                    !request.pragma
                        && request.binding < pragma.after
                        && self.bindings[request.binding].name.name == pragma.name
                })
            {
                continue;
            }
            _ = applied.insert(pragma.name, ());
        }
        for index in 0..self.attributes.weak.pending.len() {
            let pragma = self.context.weak_alias_pragmas[self.attributes.weak.pending[index]];
            undeclared.push((pragma.target, Some(pragma.name), pragma.source));
        }
        self.apply_weak_pragmas(Some(&applied));
        // Clang keys them in the order it read the pragmas.
        undeclared.sort_by_key(|&(_, _, source)| self.context.token_position(source));
        self.warn_weak_undeclared(&undeclared);
    }

    /// Clang's `weak identifier 'x' never declared`, in its order: grouped by
    /// name in the order each name was first pragma'd, once per alias.
    fn warn_weak_undeclared(
        &mut self,
        undeclared: &[(StringCacheId, Option<StringCacheId>, SourceVectors)],
    ) {
        let mut seen = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        let mut keys = ArenaVec::new_in(self.scratch);
        for &(key, _, _) in undeclared {
            if seen.insert(key, ()).is_none() {
                keys.push(key);
            }
        }
        let mut reported = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        for key in keys {
            // A typedef or an enumeration constant by the name gets another
            // warning from Clang, which bcc does not give.
            if let Some(entry) = self.lookup(Namespace::Ordinary, key)
                && !matches!(
                    self.bindings[entry.binding].kind,
                    BindingKind::Object | BindingKind::Function
                )
            {
                continue;
            }
            for &(name, alias, source) in undeclared {
                if name != key || reported.insert((key, alias), ()).is_some() {
                    continue;
                }
                self.with_report_order(ReportOrder::UnitEnd, |analyzer| {
                    analyzer.group_diagnostic(
                        DiagnosticGroup::WeakUndeclared,
                        SemanticErrorKind::WeakUndeclared,
                        source,
                        Some(key),
                        None,
                    );
                });
            }
        }
    }

    /// GCC: each alias pragma applies to `NAME`'s declaration wherever it
    /// is, the last for a name winning, and declares a `NAME` the unit does
    /// not, with the kind and type of `TARGET`'s declaration.
    fn gcc_weak_aliases(&mut self) {
        for index in 0..self.context.weak_alias_pragmas.len() {
            let pragma = self.context.weak_alias_pragmas[index];
            let declared = self.external.get(&pragma.name).copied().or_else(|| {
                (0..self.bindings.len()).find(|&binding| {
                    let data = self.bindings[binding];
                    data.scope == 0
                        && data.name.name == pragma.name
                        && matches!(data.kind, BindingKind::Object | BindingKind::Function)
                })
            });
            let binding = match declared {
                // GCC refuses a `static` `NAME` declared before the pragma;
                // one declared after it becomes a global alias in GCC, which
                // bcc refuses by name.
                | Some(binding) if self.bindings[binding].linkage != Linkage::External => {
                    let before = self
                        .context
                        .token_position(self.bindings[binding].name.source_vectors)
                        .zip(self.context.token_position(pragma.source))
                        .is_none_or(|(declared, pragma)| declared < pragma);
                    if before {
                        self.error(
                            SemanticErrorKind::WeakInternal,
                            self.bindings[binding].name.source_vectors,
                            Some(pragma.name),
                            None,
                        );
                    } else {
                        self.refuse(UnsupportedAttribute::WeakPragmaAlias, pragma.source);
                    }
                    continue;
                },
                // GCC: "defined both normally and as 'alias' attribute", for
                // an `inline` definition too.
                | Some(binding) if self.has_any_definition(binding) => {
                    self.error(
                        SemanticErrorKind::AliasDefinition,
                        self.bindings[binding].name.source_vectors,
                        Some(pragma.name),
                        None,
                    );
                    continue;
                },
                | Some(binding) => binding,
                | None => {
                    let model = self.external.get(&pragma.target).copied().or_else(|| {
                        (0..self.bindings.len()).find(|&binding| {
                            let data = self.bindings[binding];
                            data.scope == 0
                                && data.name.name == pragma.target
                                && matches!(data.kind, BindingKind::Object | BindingKind::Function)
                        })
                    });
                    // GCC looks the target up among the symbols it has
                    // emitted, aliases included, under `-fsyntax-only` too.
                    let Some(model) = model.filter(|&model| {
                        self.defined_in_unit(pragma.target)
                            || self
                                .attributes
                                .alias_names
                                .contains_key(&self.function_identity(model))
                    }) else {
                        self.error(SemanticErrorKind::AliasTarget, pragma.source, None, None);
                        continue;
                    };
                    let model = self.bindings[model];
                    let binding = self.bindings.len();
                    self.bind(
                        Identifier {
                            name:           pragma.name,
                            source_vectors: pragma.source,
                        },
                        model.ty,
                        model.kind,
                        Linkage::External,
                        model.duration,
                        None,
                    );
                    if self.bindings.len() == binding {
                        continue;
                    }
                    // GCC declares it without `-fvisibility`'s default.
                    let entity = self.entity_of(binding);
                    self.attributes.entity(entity).visibility = Some(Visibility::Default);
                    binding
                },
            };
            let identity = self.function_identity(binding);
            if let Some(&previous) = self.attributes.alias_names.get(&identity) {
                // A later pragma for the name replaces an earlier one's
                // target; an `alias` attribute stays.
                if let Some(request) = self
                    .attributes
                    .aliases
                    .iter_mut()
                    .find(|request| request.binding == previous && request.pragma)
                {
                    request.target = pragma.target;
                    request.source = pragma.source;
                }
                continue;
            }
            self.request_weak_alias(binding, pragma.target, pragma.source);
        }
    }
}
