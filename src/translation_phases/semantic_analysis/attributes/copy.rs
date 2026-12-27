//! GCC's `copy` under its identity, as GCC 14 applies it, measured by its
//! effect (`tests/fixtures/semantic/gcc-copy-effects.list`, recorded from
//! GCC 14's code): bcc carries the effect in the cases it can prove and
//! refuses the rest by name, so that no `copy` silently differs from GCC.
//!
//! - On a function naming a function (`f` or `&f`), the attributes GCC copies
//!   (`catalog/copy.rs`) that the named function was declared with, on any of
//!   its declarations and through a `copy` of its own, apply as though written:
//!   through their own handling (`entity_attribute_list`), and its `noreturn`
//!   through the record a written one leaves (`copy_noreturn`).
//! - On a variable naming a variable, the same, and the variable takes the
//!   named one's user alignment in place of its own and its typedef's, the
//!   larger of it and what its declarations ask for staying
//!   (`copy_variable_alignment`), recorded where a written `aligned` is, so
//!   that later declarations keep it.
//! - On a member naming a variable, that alignment, and the packing of the
//!   variable's structure, union or enumeration type; naming a function, the
//!   function's code alignment (`member_copy`). On a typedef, GCC's alignment
//!   for it (`copy_typedef`).
//! - In a type position (`copy_in_type_position`) GCC gives `copy` to the type
//!   there: bcc carries nothing silently where that changes nothing, gives the
//!   declared function's own type a copied `noreturn`, and refuses the rest
//!   (`copy_retypes`).
//!
//! Everything else is refused by name: another form of argument, a
//! bit-field, a parameter's type, a copy after the definition carrying an
//! alignment or a section, and a copied attribute whose effect bcc gives
//! only where it is written or not at all (a calling convention, a
//! representation, `hardbool`, `retain`, `strub`, ...). Clang does not know
//! `copy`.
//! GNU extension: GCC manual, "Common Function Attributes", "Common
//! Variable Attributes" and "Common Type Attributes", `copy`.

use super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        BindingKind,
        Declarator,
        DirectDeclarator,
        Namespace,
        SemanticErrorKind,
        SpecifierExtension,
        SpecifierExtensionKind,
        TypeId,
        facts::EntityId,
        types::TypeKind,
    },
    catalog::{
        self,
        Convention,
        CopyKind,
        Rule,
    },
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    target::Target,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributePosition,
            AttributeSyntax,
        },
        preprocessing::{
            OperatorTokenType,
            TokenType,
        },
    },
    util::bump::ArenaVec,
};

/// One attribute list written on a declaration of an entity, recorded under
/// GCC's identity for a later `copy` naming it: newest first.
pub(in crate::translation_phases::semantic_analysis) struct WrittenList<'tu, 's> {
    pub(super) list: &'tu AttributeSpecifier<'tu>,
    pub(super) next: Option<&'s WrittenList<'tu, 's>>,
}

/// A `copy` noted under GCC's identity (`note_copy`): its list, by
/// address, where it is written, and what in a type position it changes
/// of the type there (`copy_retypes`).
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct CopyList {
    list:    usize,
    source:  SourceVectors,
    retypes: bool,
    /// Whether the source's type is packed, which changes a structure,
    /// union or enumeration definition and no other type.
    packs:   bool,
    /// Whether the list was known to be in a type position when noted.
    typed:   bool,
}

/// How deep a chain of `copy` attributes is followed.
const COPY_DEPTH: u32 = 8;

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Records, under GCC's identity, the attribute lists the declaration
    /// of `binding` writes, which a later `copy` naming its entity reads.
    pub(super) fn record_written_lists(
        &mut self,
        binding: usize,
        lists: &[&'tu AttributeSpecifier<'tu>],
    ) {
        let entity = self.entity_of(binding);
        for &list in lists {
            let next = self.attributes.written_lists.get(&entity).copied();
            let node = self.scratch.alloc(WrittenList { list, next });
            _ = self.attributes.written_lists.insert(entity, node);
        }
    }

    /// Records where the lists of `declarator` put a `copy` for GCC:
    ///
    /// - GNU lists after a `*` (GCC's `c_parser_declarator` gives them to the
    ///   pointer type) and at the start of a parenthesized declarator (a
    ///   `cdk_attrs` declarator, which `grokdeclarator` applies to the type
    ///   built so far) type something rather than the declared entity;
    /// - lists of either syntax after a `*` type a pointer;
    /// - lists that type the declared function's own type: after the function
    ///   declarator that directly follows its name, and GNU lists at the start
    ///   of a parenthesized declarator holding nothing but the name, before a
    ///   function declarator.
    ///
    /// The parenthesized declarator's own walk reads its lists, so they are
    /// marked before it.
    /// GNU extension: GCC manual, "Attribute Syntax".
    pub(super) fn note_copy_type_lists(&mut self, declarator: Declarator<'tu>) {
        let address = |specifier: &AttributeSpecifier<'tu>| std::ptr::from_ref(specifier).addr();
        for level in declarator.pointer.levels {
            for item in std::iter::successors(level.attributes, |item| item.next) {
                if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                    _ = self
                        .attributes
                        .copy_pointer_lists
                        .insert(address(specifier), ());
                    if specifier.syntax == AttributeSyntax::Gnu {
                        _ = self
                            .attributes
                            .copy_type_lists
                            .insert(address(specifier), ());
                    }
                }
            }
        }
        let kind = declarator.kind.as_slice();
        let (mut own_suffix, mut after_function) = (false, false);
        for (index, direct) in kind.iter().enumerate() {
            match *direct {
                | DirectDeclarator::Parenthesized(group) => {
                    let inner = group.declarator;
                    // `(attributes name)(parameters)`: the attributes type
                    // the function `name` declares.
                    let function_follows = matches!(
                        kind.get(index + 1),
                        Some(
                            DirectDeclarator::Function { .. }
                                | DirectDeclarator::KAndRStyleFunction { .. }
                        )
                    );
                    let names_function = inner.pointer.levels.is_empty()
                        && inner
                            .kind
                            .iter()
                            .filter(|direct| !matches!(direct, DirectDeclarator::Attributes(_)))
                            .count()
                            == 1
                        && matches!(
                            kind.get(index + 1),
                            Some(
                                DirectDeclarator::Function { .. }
                                    | DirectDeclarator::KAndRStyleFunction { .. }
                            )
                        );
                    let mut named = false;
                    for inner in inner.kind {
                        if !matches!(inner, DirectDeclarator::Attributes(_)) {
                            named = true;
                        }
                        if let DirectDeclarator::Attributes(specifier) = *inner
                            && specifier.syntax == AttributeSyntax::Gnu
                        {
                            _ = self
                                .attributes
                                .copy_type_lists
                                .insert(address(specifier), ());
                            // GCC's grammar has no GNU list after anything
                            // inside the parentheses: bcc takes it for no
                            // place GCC gives `copy`.
                            if named {
                                _ = self
                                    .attributes
                                    .copy_unplaced_lists
                                    .insert(address(specifier), ());
                            }
                            if !named && function_follows {
                                _ = self
                                    .attributes
                                    .copy_function_type_lists
                                    .insert(address(specifier), ());
                            }
                            if !named && names_function {
                                _ = self
                                    .attributes
                                    .copy_function_lists
                                    .insert(address(specifier), ());
                            }
                        }
                    }
                },
                | DirectDeclarator::Function { .. }
                | DirectDeclarator::KAndRStyleFunction { .. } => {
                    // Only the first suffix after the name is its own.
                    own_suffix =
                        index > 0 && matches!(kind[index - 1], DirectDeclarator::Identifier(_));
                    after_function = true;
                },
                | DirectDeclarator::Attributes(specifier) if after_function => {
                    if specifier.syntax == AttributeSyntax::Standard {
                        _ = self
                            .attributes
                            .copy_function_type_lists
                            .insert(address(specifier), ());
                        if own_suffix {
                            _ = self
                                .attributes
                                .copy_function_lists
                                .insert(address(specifier), ());
                        }
                    }
                },
                | DirectDeclarator::Attributes(_) => {},
                | _ => (own_suffix, after_function) = (false, false),
            }
        }
    }

    /// Records, under GCC's identity, the lists of a structure, union or
    /// enumeration specifier: GCC gives a `copy` there to the type.
    pub(in crate::translation_phases::semantic_analysis) fn note_copy_tag_lists(
        &mut self,
        chain: Option<&'tu SpecifierExtension<'tu>>,
        record: bool,
    ) {
        if !self.gcc_identity() {
            return;
        }
        for item in std::iter::successors(chain, |item| item.next) {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                let address = std::ptr::from_ref(specifier).addr();
                _ = self.attributes.copy_type_lists.insert(address, ());
                _ = self.attributes.copy_tag_lists.insert(address, record);
            }
        }
    }

    /// Whether `specifier` is written where GCC takes `copy` for a type's:
    /// a standard list after a specifier or a declarator, a GNU list after
    /// a `*` or at the start of a parenthesized declarator
    /// (`note_copy_type_lists`), or a list in a type name.
    pub(super) fn copy_in_type_position(&self, specifier: &AttributeSpecifier<'tu>) -> bool {
        specifier.syntax == AttributeSyntax::Standard
            && specifier.position != AttributePosition::Entity
            || self.copy_in_type_position_at(std::ptr::from_ref(specifier).addr())
    }

    /// Whether the list at `address` was marked a type position.
    fn copy_in_type_position_at(&self, address: usize) -> bool {
        self.attributes.copy_type_lists.contains_key(&address)
            || self.attributes.type_name_lists.contains_key(&address)
    }

    /// Whether GCC's `copy` in the type position `specifier` changes the
    /// type there in a way bcc does not give it: GCC gives that type the
    /// attributes of the type of what the argument names, or of the type it
    /// points to (`handle_copy_attribute`), so a source of a structure,
    /// union or enumeration type declared with attributes bcc keeps
    /// (alignment, packing and the like) changes it. Naming a function, it
    /// changes a function type there: a function that does not return makes
    /// it not return (bcc gives that to the declared function's own type,
    /// `copy_attribute`, and refuses it elsewhere), and a calling
    /// convention bcc gives only where it is written changes it; a pointer
    /// type after a `*` it leaves alone. Any other argument than a name is
    /// taken to change the type.
    fn copy_retypes(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) -> bool {
        let Some(source) = self.copy_binding(attribute) else {
            return true;
        };
        let address = std::ptr::from_ref(specifier).addr();
        if self.attributes.copy_unplaced_lists.contains_key(&address)
            || self.function_source_carries(source)
        {
            return true;
        }
        if self.bindings[source].kind == BindingKind::Function {
            if self.attributes.copy_pointer_lists.contains_key(&address) {
                return false;
            }
            let own = self.attributes.copy_function_lists.contains_key(&address);
            let function_type = self
                .attributes
                .copy_function_type_lists
                .contains_key(&address);
            if function_type && !own && self.functions.emission.noreturn.contains_key(&source) {
                return true;
            }
            let mut lists = ArenaVec::new_in(self.scratch);
            self.copied_lists(source, COPY_DEPTH, &mut lists);
            return lists.iter().any(|list| {
                self.written_attributes(list).iter().any(|written| {
                    matches!(
                        self.copied_effect(list.syntax, written.namespace, written.name),
                        CopiedEffect::Refused
                    )
                })
            });
        }
        self.copied_tag(self.bindings[source].ty, true)
            .is_some_and(|tag| {
                let tag = self.types.tags[tag];
                tag.alignment.get() != 0
                    || tag.transparent.get()
                    || tag.reverse_storage.get()
                    || tag.hardbool.get().is_some()
                    || tag.microsoft_layout.get().is_some()
            })
    }

    /// Notes, under GCC's identity, a `copy` in `specifier`: refused when
    /// the unit ends unless a case bcc carries handled it
    /// (`finish_copies`), and ignored in a type position, as GCC does.
    pub(super) fn note_copy(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) {
        if !self.gcc_identity() {
            return;
        }
        // GCC evaluates the argument as an expression: naming a deprecated
        // or unavailable source is a use of it.
        if let Some(source) = self.copy_binding(attribute)
            && let Some(token) = attribute.arguments.and_then(|tokens| {
                tokens
                    .iter()
                    .find(|token| matches!(token.kind, TokenType::Identifier))
            })
        {
            self.check_identifier_availability(
                source,
                crate::translation_phases::parsing::syntax::Identifier {
                    name:           token.contents,
                    source_vectors: token.source_vectors,
                },
            );
        }
        // In a type position GCC changes nothing unless the source's type
        // carries attributes, which bcc cannot give the type there.
        let typed = self.copy_in_type_position(specifier);
        let retypes = self.copy_retypes(specifier, attribute);
        let packs = self.copy_binding(attribute).is_some_and(|source| {
            self.bindings[source].kind != BindingKind::Function
                && self
                    .copied_tag(self.bindings[source].ty, true)
                    .is_some_and(|tag| self.types.tags[tag].packed.get())
        });
        if typed && !retypes && !packs {
            return;
        }
        self.attributes.copy_lists.push(CopyList {
            list: std::ptr::from_ref(specifier).addr(),
            source: attribute.source,
            retypes,
            packs,
            typed,
        });
        // A source with nothing GCC copies changes nothing wherever the
        // attribute is written; on a statement GCC warns that it ignores it.
        if !typed
            && let Some(source) = self.copy_binding(attribute)
            && self.copies_nothing(source)
        {
            self.handled(specifier);
        }
        if self.attributes.on_statement {
            self.handled(specifier);
            let name = self.context.string_cache.intern(attribute.name);
            self.error(
                SemanticErrorKind::IgnoredAttribute,
                attribute.source,
                Some(name),
                None,
            );
        }
    }

    /// Refuses each `copy` no case bcc carries handled.
    pub(super) fn finish_copies(&mut self) {
        let lists = core::mem::replace(
            &mut self.attributes.copy_lists,
            ArenaVec::new_in(self.scratch),
        );
        for &CopyList {
            list,
            source,
            retypes,
            packs,
            typed,
        } in &lists
        {
            // A structure's, union's or enumeration's list is known to be
            // one only once its specifier is analyzed: GCC packs such a
            // type, and aligns a structure or union but not an
            // enumeration; `packed` it ignores on any other type.
            let changes = match self.attributes.copy_tag_lists.get(&list) {
                | Some(&record) => packs || retypes && record,
                | None => retypes || !(typed || self.copy_in_type_position_at(list)),
            };
            if !self.attributes.copy_handled.contains_key(&list) && changes {
                // An error, not a refusal when code is generated: what the
                // declaration's layout would be decides constant
                // expressions already.
                let text = self.context.string_cache.intern(
                    "'copy' attribute not yet supported here: bcc does not give this declaration \
                     what GCC's copy gives it",
                );
                self.error(SemanticErrorKind::UnsupportedCopy, source, Some(text), None);
            }
        }
    }

    fn handled(&mut self, specifier: &AttributeSpecifier<'tu>) {
        _ = self
            .attributes
            .copy_handled
            .insert(std::ptr::from_ref(specifier).addr(), ());
    }

    /// The function or object `attribute`'s argument names, written `x` or
    /// `&x`; `None` for any other argument.
    fn copy_binding(&self, attribute: WrittenAttribute<'_>) -> Option<usize> {
        let token = match attribute.arguments? {
            | &[token] => token,
            | &[ampersand, token]
                if matches!(
                    ampersand.kind,
                    TokenType::Operator(OperatorTokenType::Ampersand)
                ) =>
                token,
            | _ => return None,
        };
        if !matches!(token.kind, TokenType::Identifier) {
            return None;
        }
        let entry = self.lookup(Namespace::Ordinary, token.contents)?;
        matches!(
            self.bindings[entry.binding].kind,
            BindingKind::Function | BindingKind::Object
        )
        .then_some(entry.binding)
    }

    /// Whether the function or object `binding` carries nothing GCC's `copy`
    /// copies: no attribute on any of its declarations, and for an object no
    /// alignment or packing of its type.
    fn copies_nothing(&mut self, binding: usize) -> bool {
        let entity = self.entity_of(binding);
        if self.attributes.written_lists.contains_key(&entity)
            || self.function_source_carries(binding)
        {
            return false;
        }
        self.bindings[binding].kind == BindingKind::Function
            || self.copy_alignment(binding, &[]) == 0
                && self
                    .copied_tag(self.bindings[binding].ty, false)
                    .is_none_or(|tag| !self.types.tags[tag].packed.get())
    }

    /// The function types `ty` holds: itself, through pointers, arrays and
    /// `_Atomic`, and a function's result and parameters; GCC attaches a
    /// function's type attributes (`noreturn`, `format`, `nonnull`, ...) to
    /// them.
    fn function_types(&self, ty: TypeId, found: &mut ArenaVec<'s, usize>) {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(ty);
        while let Some(ty) = work.pop() {
            match self.types.nodes[ty.index] {
                | TypeKind::Pointer(inner)
                | TypeKind::Array(inner, _)
                | TypeKind::Atomic(inner) => work.push(inner),
                | TypeKind::Function {
                    result, parameters, ..
                } => {
                    found.push(ty.index);
                    work.push(result);
                    work.extend(parameters.iter().copied());
                },
                | _ => {},
            }
        }
    }

    /// Records the function types a typedef declared with attributes holds.
    pub(super) fn note_attributed_function_types(&mut self, ty: TypeId) {
        let mut found = ArenaVec::new_in(self.scratch);
        self.function_types(ty, &mut found);
        for index in found {
            _ = self.attributes.attributed_function_types.insert(index, ());
        }
    }

    /// Whether the variable `source` holds a function type and carries
    /// anything GCC's `copy` would carry from it: an attribute on any of its
    /// declarations that GCC gives the function type, a `noreturn`
    /// bcc records for it, or a function type a typedef with attributes
    /// declared. bcc measures no copy from such a variable and refuses it
    /// (the closed-world rule); one carrying nothing changes nothing.
    ///
    /// A function's own declarations are measured; a function declared
    /// through a typedef with attributes carries the typedef's, which no
    /// copy is measured from either.
    fn function_source_carries(&mut self, source: usize) -> bool {
        let mut found = ArenaVec::new_in(self.scratch);
        self.function_types(self.bindings[source].ty, &mut found);
        if found.is_empty() {
            return false;
        }
        let typedef = found.iter().any(|index| {
            self.attributes
                .attributed_function_types
                .contains_key(index)
        });
        if self.bindings[source].kind != BindingKind::Object {
            return typedef;
        }
        if typedef || self.functions.emission.noreturn.contains_key(&source) {
            return true;
        }
        // An attribute GCC takes on an ordinary variable is the variable's
        // (its alignment, section, ...: measured); any other written on it
        // reaches the function type.
        let mut lists = ArenaVec::new_in(self.scratch);
        self.copied_lists(source, COPY_DEPTH, &mut lists);
        lists.iter().any(|list| {
            self.written_attributes(list)
                .iter()
                .any(|written| written.name != "copy" && !variable_attribute(written.name))
        })
    }

    /// The attribute lists the entity of `binding` was declared with, in
    /// declaration order, each preceded by those of what a `copy` among
    /// them names (of the same kind), to `depth`.
    fn copied_lists(
        &mut self,
        binding: usize,
        depth: u32,
        lists: &mut ArenaVec<'s, &'tu AttributeSpecifier<'tu>>,
    ) {
        let entity: EntityId = self.entity_of(binding);
        let mut own = ArenaVec::new_in(self.scratch);
        let mut next = self.attributes.written_lists.get(&entity).copied();
        while let Some(node) = next {
            own.push(node.list);
            next = node.next;
        }
        own.reverse();
        let kind = self.bindings[binding].kind;
        for &list in &own {
            if depth > 0 {
                for attribute in self.written_attributes(list) {
                    if attribute.name == "copy"
                        && let Some(source) = self.copy_binding(attribute)
                        && self.bindings[source].kind == kind
                        && source != binding
                    {
                        self.copied_lists(source, depth - 1, lists);
                    }
                }
            }
            lists.push(list);
        }
    }

    /// GCC's `copy` written in `specifier` on `subject`, a function or an
    /// object (a member is `member_copy`'s): carries what GCC carries, or
    /// leaves the list to `finish_copies` to refuse.
    pub(super) fn copy_attribute(
        &mut self,
        subject: Subject,
        specifier: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) {
        if self.copy_in_type_position(specifier) {
            // A function that does not return makes the declared
            // function's own type, written there, not return.
            if let Subject::Function { binding, .. } = subject
                && self
                    .attributes
                    .copy_function_lists
                    .contains_key(&std::ptr::from_ref(specifier).addr())
                && let Some(source) = self.copy_binding(attribute)
                && self.bindings[source].kind == BindingKind::Function
            {
                self.copy_noreturn(binding, source);
            }
            return;
        }
        if let Subject::Typedef(Some(typedef)) = subject {
            if self.bindings[typedef].kind == BindingKind::Typedef
                && let Some(source) = self.copy_binding(attribute)
                && self.copy_typedef(typedef, source)
            {
                self.handled(specifier);
            }
            return;
        }
        let (destination, kind) = match subject {
            | Subject::Function { binding, .. } => (binding, CopyKind::Function),
            | Subject::Object { binding, .. } => (binding, CopyKind::Variable),
            | _ => return,
        };
        let Some(source) = self.copy_binding(attribute) else {
            return;
        };
        if source == destination && self.declares_first(destination) {
            self.handled(specifier);
            self.undeclared_copy_source(destination, attribute);
            return;
        }
        let function = self.bindings[source].kind == BindingKind::Function;
        if function != (kind == CopyKind::Function) {
            // GCC ignores `copy` naming a declaration of the other kind.
            self.handled(specifier);
            let at = self.declaration_caret(attribute.source);
            self.attribute_warning(
                crate::configuration::DiagnosticGroup::GccAttributes,
                "'copy' attribute ignored on a declaration of a different kind than referenced \
                 symbol",
                at,
            );
            return;
        }
        // A source holding a function type carrying anything: no copy from
        // one onto a declaration of its kind is measured (the closed-world
        // rule). Onto the other kind GCC ignores it, above.
        if self.function_source_carries(source) {
            return;
        }
        let mut lists = ArenaVec::new_in(self.scratch);
        self.copied_lists(source, COPY_DEPTH, &mut lists);
        // After the definition GCC still gives the entity a copied
        // alignment and section, which bcc gives no declaration after it;
        // and bcc merges no attribute of a block-scope declaration of an
        // entity with linkage into its other declarations, which GCC does.
        // There a copy carrying only what changes nothing is carried, and
        // any other refused.
        let block = self.scopes[self.bindings[destination].scope].kind
            != super::super::ScopeKind::File
            && self.bindings[destination].linkage != super::super::Linkage::None;
        if block || matches!(self.attribute_entity(subject), Some((_, Some(_)))) {
            let noreturn = kind == CopyKind::Function
                && self.functions.emission.noreturn.contains_key(&source);
            if !noreturn && self.copies_after_definition(source, kind, &lists) {
                self.handled(specifier);
            }
            return;
        }
        if !self.copy_entity_attributes(subject, kind, &lists) {
            return;
        }
        if kind == CopyKind::Variable && !self.copy_variable_alignment(destination, source, &lists)
        {
            return;
        }
        // GCC gives a variable the packing of a packed structure, union or
        // enumeration source's type, and ignores it there with a warning.
        if kind == CopyKind::Variable
            && self
                .copied_tag(self.bindings[source].ty, false)
                .is_some_and(|tag| self.types.tags[tag].packed.get())
        {
            let at = self.declaration_caret(attribute.source);
            self.attribute_warning(
                crate::configuration::DiagnosticGroup::GccAttributes,
                "'packed' attribute ignored",
                at,
            );
        }
        if kind == CopyKind::Function {
            self.copy_noreturn(destination, source);
        }
        self.handled(specifier);
    }

    /// Makes the function `destination` not return when the function
    /// `source` does not, however that was written (`noreturn`,
    /// `[[noreturn]]`, `_Noreturn`), through the record a written one
    /// leaves, so that calls and later declarations treat it alike: GCC's
    /// `copy` carries the fact (`TREE_THIS_VOLATILE`).
    fn copy_noreturn(&mut self, destination: usize, source: usize) {
        let noreturn = &mut self.functions.emission.noreturn;
        if let Some(&typed) = noreturn.get(&source) {
            let own = noreturn.get(&destination).copied().unwrap_or(false);
            _ = noreturn.insert(destination, typed || own);
        }
    }

    /// Whether a copy of `source`, declared with `lists`, on a declaration
    /// after the destination's definition changes nothing: no alignment,
    /// and of what GCC copies for `kind` nothing but `unused`, `common` and
    /// `nocommon`, which no declaration after the definition changes.
    fn copies_after_definition(
        &mut self,
        source: usize,
        kind: CopyKind,
        lists: &[&'tu AttributeSpecifier<'tu>],
    ) -> bool {
        if kind == CopyKind::Variable && self.copy_alignment(source, lists) != 0 {
            return false;
        }
        lists.iter().all(|list| {
            self.written_attributes(list).iter().all(|written| {
                written.name == "copy"
                    || !catalog::gcc_copies(kind, written.name)
                        && !catalog::gcc_copy_unmatched(kind, written.name)
                    || matches!(written.name, "unused" | "common" | "nocommon")
                    || matches!(
                        self.copied_effect(list.syntax, written.namespace, written.name),
                        CopiedEffect::None
                    )
            })
        })
    }

    /// Whether the declaration of `destination` is its entity's first: a
    /// `copy` naming it is then GCC's "undeclared", as GCC looks the name
    /// up before it declares it.
    fn declares_first(&mut self, destination: usize) -> bool {
        let entity = self.entity_of(destination);
        let name = self.bindings[destination].name.name;
        !(0..destination).any(|earlier| {
            self.bindings[earlier].name.name == name
                && matches!(
                    self.bindings[earlier].kind,
                    BindingKind::Function | BindingKind::Object
                )
                && self.entity_of(earlier) == entity
        })
    }

    /// GCC's error for a `copy` naming the entity its own first
    /// declaration declares, at the name.
    fn undeclared_copy_source(&mut self, destination: usize, attribute: WrittenAttribute<'_>) {
        let name = self
            .context
            .string_cache
            .at(self.bindings[destination].name.name);
        let file =
            self.scopes[self.bindings[destination].scope].kind == super::super::ScopeKind::File;
        let message = if file {
            crate::diagnostics::format_in!(
                self.scratch,
                "'{name}' undeclared here (not in a function)"
            )
        } else {
            crate::diagnostics::format_in!(
                self.scratch,
                "'{name}' undeclared (first use in this function)"
            )
        };
        let at = attribute
            .arguments
            .and_then(|tokens| {
                tokens
                    .iter()
                    .rev()
                    .find(|token| matches!(token.kind, TokenType::Identifier))
            })
            .map_or(attribute.source, |token| token.source_vectors);
        self.attribute_refusal(message, at);
    }

    /// Applies the attributes in `lists` GCC copies for `kind` to
    /// `subject`, as though written there; false when one of them has an
    /// effect bcc gives only where it is written.
    fn copy_entity_attributes(
        &mut self,
        subject: Subject,
        kind: CopyKind,
        lists: &[&'tu AttributeSpecifier<'tu>],
    ) -> bool {
        // A weak reference GCC carries makes the destination one; bcc
        // gives no copy that.
        if lists.iter().any(|list| {
            self.written_attributes(list)
                .iter()
                .any(|written| written.name == "weakref")
        }) {
            return false;
        }
        // What bcc cannot carry is refused whatever the table says, known
        // to bcc's catalog or not.
        for &list in lists {
            if self
                .copy_written_attributes(list, refused_when_copied, true)
                .iter()
                .next()
                .is_some()
            {
                return false;
            }
        }
        // What GCC ignores on the destination, or could not be asked
        // about, bcc does not guess.
        if lists.iter().any(|list| {
            self.written_attributes(list)
                .iter()
                .any(|written| catalog::gcc_copy_unmatched(kind, written.name))
        }) {
            return false;
        }
        let mut applied = ArenaVec::new_in(self.scratch);
        for &list in lists {
            for written in self.written_attributes(list) {
                // A variable's alignment is `copy_variable_alignment`'s.
                if written.name == "copy"
                    || !catalog::gcc_copies(kind, written.name)
                    || kind == CopyKind::Variable && written.name == "aligned"
                {
                    continue;
                }
                // bcc runs no constructor or destructor taking arguments
                // (`UnsupportedAttribute::InitFunctionParameters`): one copied
                // onto such a function is refused naming `copy`.
                if matches!(written.name, "constructor" | "destructor")
                    && let Subject::Function { binding, .. } = subject
                    && let TypeKind::Function {
                        parameters,
                        variadic,
                        ..
                    } = self.types.nodes[self.bindings[binding].ty.index]
                    && (!parameters.is_empty() || variadic)
                {
                    return false;
                }
                // GCC drops `common` and `nocommon` on a declaration that
                // defines nothing: the object's last definition decides.
                if matches!(written.name, "common" | "nocommon")
                    && matches!(
                        subject,
                        Subject::Object {
                            definition: false,
                            ..
                        }
                    )
                {
                    continue;
                }
                // Every attribute GCC copies applies as though written,
                // through the same handling, also one bcc gives no effect
                // (which then has none either).
                match self.copied_effect(list.syntax, written.namespace, written.name) {
                    | CopiedEffect::Applied | CopiedEffect::None => applied.push(written.name),
                    | CopiedEffect::Refused => return false,
                }
            }
        }
        if !applied.is_empty() {
            let names = self.scratch.alloc_slice_copy(&applied);
            let previous = self.attributes.copy_filter.replace(names);
            for &list in lists {
                self.entity_attribute_list(subject, list);
            }
            self.attributes.copy_filter = previous;
        }
        true
    }

    /// Gives the variable `destination` the user alignment of the variable
    /// `source` (`copy_alignment`), as GCC replaces it; false when the
    /// declaration asks for another itself.
    fn copy_variable_alignment(
        &mut self,
        destination: usize,
        source: usize,
        lists: &[&'tu AttributeSpecifier<'tu>],
    ) -> bool {
        let alignment = self.copy_alignment(source, lists);
        if alignment == 0 {
            return true;
        }
        // GCC replaces the variable's alignment, its typedef's and below
        // its type's too, as a typedef's alignment may lower it; with one
        // the declarations ask for themselves (`aligned`, `_Alignas`, an
        // earlier copy, all in the record a written `aligned` leaves) the
        // larger stays.
        let recorded = self
            .object_alignments
            .get(&destination)
            .copied()
            .unwrap_or((0, false));
        let alignment = alignment.max(recorded.0);
        let ty = self.bindings[destination].ty;
        self.bindings[destination].ty = ty.with_alignment(alignment);
        self.declares_alignment(destination);
        // Through that record, so that the object's later declarations keep
        // it, as GCC's do.
        _ = self
            .object_alignments
            .insert(destination, (recorded.0.max(alignment), recorded.1));
        true
    }

    /// GCC's `copy` on the typedef `typedef`, naming the function or
    /// variable `source`: GCC applies what the source was declared with to
    /// the typedef, newest declaration first, then the attributes of the
    /// source's type (or of the type it points to). A typedef's alignment
    /// may fall, so the oldest `aligned` the source's declarations write
    /// wins, and the alignment a structure, union or enumeration type asks
    /// for wins over it; `packed` GCC ignores on a typedef, with its
    /// warning. False, to be refused, when the source carries anything else
    /// (GCC rejects `section` there, for one) or the typedef asks for
    /// another alignment itself.
    fn copy_typedef(&mut self, typedef: usize, source: usize) -> bool {
        if self.function_source_carries(source) {
            return false;
        }
        let mut lists = ArenaVec::new_in(self.scratch);
        self.copied_lists(source, COPY_DEPTH, &mut lists);
        if lists.iter().any(|list| {
            self.written_attributes(list)
                .iter()
                .any(|written| !matches!(written.name, "aligned" | "copy"))
        }) {
            return false;
        }
        let declared = lists
            .iter()
            .map(|list| self.written_attribute_alignment(list))
            .find(|&alignment| alignment != 0)
            .unwrap_or(0);
        let tag = self.copied_tag(self.bindings[source].ty, true).map(|tag| {
            (
                self.types.tags[tag].alignment.get(),
                self.types.tags[tag].packed.get(),
            )
        });
        let alignment = match tag {
            | Some((alignment, _)) if alignment != 0 => alignment,
            | _ => declared,
        };
        let ty = self.bindings[typedef].ty;
        if ty.alignment != 0 && alignment != 0 && ty.alignment != alignment {
            return false;
        }
        if tag.is_some_and(|(_, packed)| packed) {
            let at = self.declaration_caret(self.bindings[typedef].name.source_vectors);
            self.attribute_warning(
                crate::configuration::DiagnosticGroup::GccAttributes,
                "'packed' attribute ignored",
                at,
            );
        }
        if alignment != 0 {
            self.bindings[typedef].ty = ty.with_alignment(alignment);
        }
        true
    }

    /// The user alignment GCC's `copy` carries from the variable `source`,
    /// declared with `lists`: when a declaration asks for one with
    /// `aligned`, the variable's alignment (which its type's can raise),
    /// else that of its structure or union type, or of the one a pointer
    /// points to (not an array's element), when the type asks for one; 0
    /// for none. `_Alignas` and a typedef's alignment are not carried.
    fn copy_alignment(&self, source: usize, lists: &[&'tu AttributeSpecifier<'tu>]) -> u32 {
        let declared = lists
            .iter()
            .map(|list| self.written_attribute_alignment(list))
            .max()
            .unwrap_or(0);
        let ty = self.bindings[source].ty;
        if declared != 0 {
            let effective = self
                .types
                .alignment(ty)
                .and_then(|alignment| u32::try_from(alignment).ok())
                .unwrap_or(0);
            return declared.max(effective);
        }
        self.copied_tag(ty, true)
            .map_or(0, |tag| self.types.tags[tag].alignment.get())
    }

    /// The structure, union or enumeration `ty` is, through qualifiers and
    /// `_Atomic`, and with `pointer` through one pointer.
    fn copied_tag(&self, ty: TypeId, pointer: bool) -> Option<usize> {
        let ty = self.types.non_atomic(ty).unqualified();
        match self.types.nodes[ty.index] {
            | TypeKind::Tag(tag) => Some(tag),
            | TypeKind::Pointer(target) if pointer => self.copied_tag(target, false),
            | _ => None,
        }
    }

    /// GCC's `copy` among a member's attribute lists (`extensions`,
    /// `attributes` and its declarator's, as `lists`): the alignment and
    /// packing it carries, as `(alignment, packed)`, given the member's
    /// type `ty`, its own `packed` and its explicit alignment; `None` when
    /// it carries nothing. A `copy` bcc does not carry here is left to
    /// `finish_copies`.
    pub(in crate::translation_phases::semantic_analysis) fn member_copy(
        &mut self,
        lists: &[&'tu AttributeSpecifier<'tu>],
        ty: TypeId,
        bit_field: bool,
        anonymous: bool,
        packed: bool,
        explicit: u32,
    ) -> Option<(u32, bool)> {
        if !self.gcc_identity() {
            return None;
        }
        let mut result = None;
        for &list in lists {
            if list.recovered || self.copy_in_type_position(list) {
                continue;
            }
            for attribute in self.written_attributes(list) {
                if attribute.name != "copy" || bit_field {
                    continue;
                }
                // An anonymous structure or union member declares no
                // member of its own: GCC gives `copy` to its type, which
                // changes only when the source's type carries attributes.
                if anonymous {
                    let packs = self.copy_binding(attribute).is_some_and(|source| {
                        self.bindings[source].kind != BindingKind::Function
                            && self
                                .copied_tag(self.bindings[source].ty, true)
                                .is_some_and(|tag| self.types.tags[tag].packed.get())
                    });
                    if !packs && !self.copy_retypes(list, attribute) {
                        self.handled(list);
                    }
                    continue;
                }
                let Some(source) = self.copy_binding(attribute) else {
                    continue;
                };
                if self.function_source_carries(source) {
                    continue;
                }
                let mut sources = ArenaVec::new_in(self.scratch);
                self.copied_lists(source, COPY_DEPTH, &mut sources);
                // A member takes the alignment and packing below; of what
                // else GCC copies or ignores on a member, bcc carries
                // nothing but what changes nothing on one (`MEMBER_INERT`),
                // and of a function's nothing but its alignment.
                let function = self.bindings[source].kind == BindingKind::Function;
                if sources.iter().any(|list| {
                    self.written_attributes(list).iter().any(|written| {
                        written.name != "copy"
                            && written.name != "aligned"
                            && (function
                                || catalog::gcc_copy_unmatched(CopyKind::Member, written.name)
                                || catalog::gcc_copies(CopyKind::Member, written.name)
                                    && !MEMBER_INERT.contains(&written.name))
                    })
                }) {
                    continue;
                }
                let (alignment, packs) = if function {
                    let alignment = sources
                        .iter()
                        .map(|list| self.written_attribute_alignment(list))
                        .max()
                        .unwrap_or(0);
                    (alignment, false)
                } else {
                    if sources.iter().any(|list| {
                        self.written_attributes(list)
                            .iter()
                            .any(|a| a.name == "hardbool")
                    }) {
                        continue;
                    }
                    let packs = self
                        .copied_tag(self.bindings[source].ty, false)
                        .is_some_and(|tag| self.types.tags[tag].packed.get());
                    (self.copy_alignment(source, &sources), packs)
                };
                let natural = if packed || packs {
                    1
                } else {
                    self.types.alignment(ty.with_alignment(0)).unwrap_or(1)
                };
                if alignment != 0
                    && (u64::from(alignment) < natural || explicit != 0 && explicit != alignment)
                {
                    continue;
                }
                self.handled(list);
                result = Some((alignment, packs));
            }
        }
        result
    }

    /// Where a copied attribute's effect lives in bcc.
    fn copied_effect(
        &self,
        syntax: AttributeSyntax,
        namespace: Option<&str>,
        name: &str,
    ) -> CopiedEffect {
        if name == "aligned" || name == "tls_model" {
            // A function's code alignment is an entity attribute, and
            // `tls_model` gets its warnings (`gcc_tls_model`) as written.
            return CopiedEffect::Applied;
        }
        if refused_when_copied(name) {
            return CopiedEffect::Refused;
        }
        let target = self.context.configuration.target();
        let windows = matches!(target, Target::WindowsGnu | Target::WindowsMsvc);
        match catalog::rule(syntax, namespace, name, self.context.configuration) {
            | Some(Rule::Convention(Convention::Microsoft)) if windows => CopiedEffect::None,
            | Some(Rule::Convention(Convention::SystemV)) if !windows => CopiedEffect::None,
            | Some(
                Rule::Convention(Convention::Microsoft | Convention::SystemV | Convention::Other)
                | Rule::Representation
                | Rule::RecordLayout
                | Rule::Unsupported(_)
                // Dropped with a warning when written.
                | Rule::Ignored,
            ) => CopiedEffect::Refused,
            | Some(
                Rule::Convention(Convention::Default | Convention::X86 | Convention::Pascal)
                | Rule::Accepted,
            )
            | None => CopiedEffect::None,
            | Some(_) => CopiedEffect::Applied,
        }
    }
}

/// Whether GCC 14 takes the attribute `name` on an ordinary variable (it
/// copies it, ignores it on a copy, or it is one of the variable's own),
/// rather than on the function type a variable may hold.
fn variable_attribute(name: &str) -> bool {
    !matches!(name, "const" | "noreturn" | "volatile")
        && (catalog::gcc_copies(CopyKind::Variable, name)
            || catalog::gcc_copy_unmatched(CopyKind::Variable, name)
            || matches!(
                name,
                "deprecated" | "unavailable" | "weak" | "visibility" | "alias" | "weakref" | "copy"
            ))
}

/// What GCC's `copy` carries to a member that has no effect on one in bcc,
/// written or copied: no type-based alias analysis, no Objective-C, no
/// patching of a member, and no `-Wunused` for members.
const MEMBER_INERT: &[&str] = &[
    "may_alias",
    "objc_nullability",
    "patchable_function_entry",
    "unused",
];

/// Whether bcc refuses a `copy` carrying the attribute `name`: a
/// representation, or what GCC gives a symbol and bcc gives no declaration
/// (section flags, placement, symbol versions, stack scrubbing).
fn refused_when_copied(name: &str) -> bool {
    matches!(
        name,
        "hardbool"
            | "scalar_storage_order"
            | "retain"
            | "noinit"
            | "persistent"
            | "symver"
            | "strub"
    )
}

/// Where a copied attribute's effect lives in bcc.
enum CopiedEffect {
    /// Applied as though written on the declaration.
    Applied,
    /// No effect bcc gives: a hint, a diagnostic, the target's own
    /// convention.
    None,
    /// An effect bcc gives only where it is written: refused by name.
    Refused,
}
