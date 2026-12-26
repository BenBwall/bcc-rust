//! GCC's `copy` under its identity, as GCC 14 applies it, measured by its
//! effect (`tests/fixtures/semantic/gcc-copy/`, recorded from GCC 14's
//! code): bcc carries the effect in the cases it can prove and refuses the
//! rest by name, so that no `copy` silently differs from GCC.
//!
//! - In a type position (a standard `[[gnu::copy]]` after a specifier or a
//!   declarator, or in a type name) GCC ignores it without a word: so does bcc.
//! - On a function naming a function (`f` or `&f`), the attributes GCC copies
//!   (`catalog/copy.rs`) that the named function was declared with, on any of
//!   its declarations and through a `copy` of its own, apply as though written:
//!   through their own handling (`entity_attribute_list`).
//! - On a variable naming a variable, the same, and the variable takes the
//!   named one's user alignment in place of its own: the alignment its
//!   declarations ask for (`aligned`, then never below its type's), or else
//!   that of its structure or union type, or of the one it points to
//!   (`copy_alignment`).
//! - On a member naming a variable, that alignment, and the packing of the
//!   variable's structure, union or enumeration type; naming a function, the
//!   function's code alignment.
//!
//! Everything else is refused by name when code is generated: another form
//! of argument, a structure, union or enumeration definition, a typedef, a
//! bit-field, a parameter, a source of another kind, an alignment below
//! the destination type's (which GCC gives and bcc cannot), and a copied
//! attribute whose effect bcc gives only where it is written (a calling
//! convention, a representation, `hardbool`). Clang does not know `copy`.
//! GNU extension: GCC manual, "Common Function Attributes", "Common
//! Variable Attributes" and "Common Type Attributes", `copy`.

use super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        BindingKind,
        Namespace,
        SemanticErrorKind,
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

    /// Whether `specifier` is written where GCC takes `copy` for a type's
    /// and ignores it: a standard list after a specifier or a declarator, or
    /// a list in a type name.
    pub(super) fn copy_in_type_position(&self, specifier: &AttributeSpecifier<'tu>) -> bool {
        specifier.syntax == AttributeSyntax::Standard
            && specifier.position != AttributePosition::Entity
            || self
                .attributes
                .type_name_lists
                .contains_key(&std::ptr::from_ref(specifier).addr())
    }

    /// Notes, under GCC's identity, a `copy` in `specifier`: refused when
    /// the unit ends unless a case bcc carries handled it
    /// (`finish_copies`), and ignored in a type position, as GCC does.
    pub(super) fn note_copy(
        &mut self,
        specifier: &AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) {
        if !self.gcc_identity() || self.copy_in_type_position(specifier) {
            return;
        }
        self.attributes
            .copy_lists
            .push((std::ptr::from_ref(specifier).addr(), attribute.source));
        // A source with nothing GCC copies changes nothing wherever the
        // attribute is written; on a statement GCC warns that it ignores it.
        if let Some(source) = self.copy_binding(attribute)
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
        for &(list, source) in &lists {
            if !self.attributes.copy_handled.contains_key(&list) {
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
        if self.attributes.written_lists.contains_key(&entity) {
            return false;
        }
        self.bindings[binding].kind == BindingKind::Function
            || self.copy_alignment(binding, &[]) == 0
                && self
                    .copied_tag(self.bindings[binding].ty, false)
                    .is_none_or(|tag| !self.types.tags[tag].packed.get())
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
        let function = self.bindings[source].kind == BindingKind::Function;
        if function != (kind == CopyKind::Function) {
            // GCC ignores `copy` naming a declaration of the other kind.
            self.handled(specifier);
            let at = self.attributes.declaration_start.map_or(
                attribute.source,
                crate::translation_phases::Context::first_token_vector,
            );
            self.attribute_warning(
                crate::configuration::DiagnosticGroup::GccAttributes,
                "'copy' attribute ignored on a declaration of a different kind than referenced \
                 symbol",
                at,
            );
            return;
        }
        let mut lists = ArenaVec::new_in(self.scratch);
        self.copied_lists(source, COPY_DEPTH, &mut lists);
        if !self.copy_entity_attributes(subject, kind, &lists) {
            return;
        }
        if kind == CopyKind::Variable && !self.copy_variable_alignment(destination, source, &lists)
        {
            return;
        }
        self.handled(specifier);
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
                match self.copied_effect(list.syntax, written.namespace, written.name) {
                    | CopiedEffect::Applied => applied.push(written.name),
                    | CopiedEffect::None => {},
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
        // GCC replaces the variable's alignment, below its type's too, as
        // a typedef's alignment may lower it; one the declaration asks for
        // itself bcc does not override.
        let ty = self.bindings[destination].ty;
        if ty.alignment != 0 && ty.alignment != alignment {
            return false;
        }
        self.bindings[destination].ty = ty.with_alignment(alignment);
        self.declares_alignment(destination);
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
                let Some(source) = self.copy_binding(attribute) else {
                    continue;
                };
                let mut sources = ArenaVec::new_in(self.scratch);
                self.copied_lists(source, COPY_DEPTH, &mut sources);
                let (alignment, packs) = if self.bindings[source].kind == BindingKind::Function {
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
                | Rule::Unsupported(_),
            ) => CopiedEffect::Refused,
            | Some(
                Rule::Convention(Convention::Default | Convention::X86 | Convention::Pascal)
                | Rule::Accepted
                | Rule::Ignored,
            )
            | None => CopiedEffect::None,
            | Some(_) => CopiedEffect::Applied,
        }
    }
}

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
