//! GCC's `copy` under its identity: the attributes the named declaration
//! (or, for a structure definition, the structure type `(struct S *)0`
//! points to) was declared with apply to the declaration `copy` is written
//! on, exactly those GCC 14 copies for that kind of declaration
//! (`catalog/copy.rs`, measured). bcc applies each as though it were written
//! there: the entity attributes through their own handlers
//! (`entity_attribute_list`), `aligned` and `packed` through layout
//! (`Analyzer::copied_layout`). A copied attribute whose effect lives
//! elsewhere (a calling convention other than the target's own, a
//! representation, a record's bit-field layout or byte order, `hardbool`),
//! or an argument bcc does not resolve, is refused by name, so that no
//! effect a call or a layout needs is dropped. Clang does not know `copy`.
//! GNU extension: GCC manual, "Common Function Attributes", "Common
//! Variable Attributes" and "Common Type Attributes", `copy`.

use super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        BindingKind,
        Namespace,
        facts::UnsupportedAttribute,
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
        parsing::AttributeSyntax,
        preprocessing::{
            KeywordTokenType,
            OperatorTokenType,
            TokenType,
        },
    },
    util::bump::ArenaVec,
};

/// What a `copy` argument names.
#[derive(Clone, Copy)]
pub(super) enum CopySource {
    /// A function or object, by its binding.
    Binding(usize),
    /// A structure or union type, by its tag.
    Tag(usize),
}

/// One attribute list written on a declaration, recorded for `copy` under
/// GCC's identity: the lists of a binding, newest first.
pub(in crate::translation_phases::semantic_analysis) struct WrittenList<'tu, 's> {
    pub(super) list: &'tu AttributeSpecifier<'tu>,
    pub(super) next: Option<&'s WrittenList<'tu, 's>>,
}

/// How deep a chain of `copy` attributes is followed for an alignment.
const COPY_DEPTH: u32 = 8;

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Records, under GCC's identity, the attribute lists the declaration
    /// of `binding` writes, which a later `copy` naming it reads.
    pub(super) fn record_written_lists(
        &mut self,
        binding: usize,
        lists: &[&'tu AttributeSpecifier<'tu>],
    ) {
        for &list in lists {
            let next = self.attributes.written_lists.get(&binding).copied();
            let node = self.scratch.alloc(WrittenList { list, next });
            _ = self.attributes.written_lists.insert(binding, node);
        }
    }

    /// What `attribute`'s argument names: an identifier naming a function
    /// or object, or `(struct T *)` or `(union T *)` cast of an expression,
    /// GCC's way of naming a type.
    pub(super) fn copy_source(&self, attribute: WrittenAttribute<'_>) -> Option<CopySource> {
        let arguments = attribute.arguments?;
        if let &[token] = arguments {
            if !matches!(token.kind, TokenType::Identifier) {
                return None;
            }
            let entry = self.lookup(Namespace::Ordinary, token.contents)?;
            return matches!(
                self.bindings[entry.binding].kind,
                BindingKind::Function | BindingKind::Object
            )
            .then_some(CopySource::Binding(entry.binding));
        }
        let operator = |index: usize, wanted: OperatorTokenType| {
            arguments
                .get(index)
                .is_some_and(|token| matches!(token.kind, TokenType::Operator(op) if op == wanted))
        };
        let tagged = arguments.get(1).is_some_and(|token| {
            matches!(
                token.kind,
                TokenType::Keyword(KeywordTokenType::Struct | KeywordTokenType::Union)
            )
        });
        let name = arguments
            .get(2)
            .filter(|token| matches!(token.kind, TokenType::Identifier))?;
        if !(operator(0, OperatorTokenType::OpeningParenthesis)
            && tagged
            && operator(3, OperatorTokenType::Asterisk)
            && operator(4, OperatorTokenType::ClosingParenthesis)
            && arguments.len() > 5)
        {
            return None;
        }
        let entry = self.lookup(Namespace::Tag, name.contents)?;
        Some(CopySource::Tag(entry.binding))
    }

    /// GCC's `copy` written on `subject`: applies the source's attributes
    /// GCC copies, or refuses what bcc cannot carry.
    pub(super) fn copy_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        let Some(source) = self.copy_source(attribute) else {
            self.refuse(UnsupportedAttribute::CopiedAttribute, attribute.source);
            return;
        };
        // A type's attributes reach a structure definition through its
        // layout (`check_type_copy`).
        let CopySource::Binding(source) = source else {
            return;
        };
        let function = self.bindings[source].kind == BindingKind::Function;
        let kind = match subject {
            | Subject::Function { .. } if function => CopyKind::Function,
            | Subject::Object { .. } if !function => CopyKind::Variable,
            | Subject::Member(_) if !function => CopyKind::Member,
            // GCC ignores `copy` naming a declaration of another kind.
            | _ => {
                self.ignored(attribute);
                return;
            },
        };
        let mut next = self.attributes.written_lists.get(&source).copied();
        let mut lists = ArenaVec::new_in(self.scratch);
        while let Some(node) = next {
            lists.push(node.list);
            next = node.next;
        }
        lists.reverse();
        let mut reapplied = ArenaVec::new_in(self.scratch);
        for &list in &lists {
            for written in self.written_attributes(list) {
                if !catalog::gcc_copies(kind, written.name) {
                    continue;
                }
                match self.copied_effect(list.syntax, written.namespace, written.name) {
                    | CopiedEffect::Applied => reapplied.push(written.name),
                    | CopiedEffect::None => {},
                    | CopiedEffect::Refused =>
                        self.refuse(UnsupportedAttribute::CopiedAttribute, attribute.source),
                }
            }
        }
        if reapplied.is_empty() {
            return;
        }
        let previous = self
            .attributes
            .copy_filter
            .replace(self.scratch.alloc_slice_copy(&reapplied));
        for &list in &lists {
            self.entity_attribute_list(subject, list);
        }
        self.attributes.copy_filter = previous;
    }

    /// Where the effect of an attribute `copy` carries lives in bcc.
    fn copied_effect(
        &self,
        syntax: AttributeSyntax,
        namespace: Option<&str>,
        name: &str,
    ) -> CopiedEffect {
        if matches!(name, "aligned") {
            // Layout reads the source (`copied_layout`); a function's code
            // alignment is an entity attribute.
            return CopiedEffect::Applied;
        }
        if matches!(name, "hardbool" | "scalar_storage_order") {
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

    /// Under GCC's rules, the alignment and packing the `copy` at `index` in
    /// `list` gives the declaration it is written on: the `aligned` the
    /// named object was declared with, and the `aligned` and `packed` of its
    /// structure type (or of the structure type named), which layout applies
    /// where it applies them (`packed` to a member or a record).
    pub(in crate::translation_phases::semantic_analysis) fn copied_layout(
        &self,
        list: &AttributeSpecifier<'tu>,
        index: usize,
    ) -> (u32, bool) {
        self.copied_layout_at(list, index, COPY_DEPTH)
    }

    fn copied_layout_at(
        &self,
        list: &AttributeSpecifier<'tu>,
        index: usize,
        depth: u32,
    ) -> (u32, bool) {
        if !self.gcc_identity() || depth == 0 {
            return (0, false);
        }
        let Some(attribute) =
            super::written::written(list, self.context).find(|attribute| attribute.index == index)
        else {
            return (0, false);
        };
        let (mut alignment, tag) = match self.copy_source(attribute) {
            | Some(CopySource::Tag(tag)) => (0, Some(tag)),
            | Some(CopySource::Binding(binding))
                if self.bindings[binding].kind == BindingKind::Object =>
            {
                let mut alignment = 0;
                let mut next = self.attributes.written_lists.get(&binding).copied();
                while let Some(node) = next {
                    alignment = alignment.max(self.written_attribute_alignment(node.list));
                    for (copy, name) in super::known_names(node.list, self.context) {
                        if name == "copy" {
                            alignment =
                                alignment.max(self.copied_layout_at(node.list, copy, depth - 1).0);
                        }
                    }
                    next = node.next;
                }
                let ty = self
                    .types
                    .non_atomic(self.bindings[binding].ty)
                    .unqualified();
                let tag = match self.types.nodes[ty.index] {
                    | TypeKind::Tag(tag) => Some(tag),
                    | _ => None,
                };
                (alignment, tag)
            },
            | _ => (0, None),
        };
        let mut packed = false;
        if let Some(tag) = tag {
            // GCC carries a type's alignment onto a variable, a member or a
            // record, and its packing onto a member or a record, which are
            // the declarations layout gives packing to.
            let record = &self.types.tags[tag];
            if catalog::gcc_copies(CopyKind::VariableFromType, "aligned") {
                alignment = alignment.max(record.alignment.get());
            }
            packed = record.packed.get()
                && (catalog::gcc_copies(CopyKind::MemberFromType, "packed")
                    || catalog::gcc_copies(CopyKind::Type, "packed"));
        }
        (alignment, packed)
    }

    /// Under GCC's rules, the record bit-field layout or byte order a `copy`
    /// written on a structure definition would carry from the type it names,
    /// which bcc does not carry: refused by name.
    pub(super) fn check_type_copy(&mut self, attribute: WrittenAttribute<'_>) {
        if !self.gcc_identity() {
            return;
        }
        if let Some(CopySource::Tag(tag)) = self.copy_source(attribute) {
            let record = &self.types.tags[tag];
            if record.microsoft_layout.get().is_some()
                && (catalog::gcc_copies(CopyKind::Type, "ms_struct")
                    || catalog::gcc_copies(CopyKind::Type, "gcc_struct"))
                || record.reverse_storage.get()
                    && catalog::gcc_copies(CopyKind::Type, "scalar_storage_order")
            {
                self.refuse(UnsupportedAttribute::CopiedAttribute, attribute.source);
            }
        }
    }
}

/// Where a copied attribute's effect lives in bcc.
enum CopiedEffect {
    /// Applied as though written on the declaration.
    Applied,
    /// No effect bcc gives: a hint, a diagnostic, the target's own
    /// convention.
    None,
    /// An effect bcc cannot carry through `copy`: refused by name.
    Refused,
}
