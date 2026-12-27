//! What the type of a declaration carries for GCC's `copy`, read from the
//! declaration as written, under GCC's identity: GCC's `copy` gives what it
//! is written on the attributes of the type of what it names, or of the
//! type that type points to (`handle_copy_attribute`), and bcc carries only
//! the classes GCC 14's effect list measured (`catalog/copy_types.rs`).
//!
//! Each declaration of a function, a variable or a typedef records its
//! marks ([`TypeMark`]): every attribute written anywhere in its type, at
//! every level, through the typedefs it names (each typedef's own marks
//! and the attributes its declaration writes), the structures, unions and
//! enumerations it names (their attributes are read when a `copy` asks, so
//! a later definition counts), pointer, array and function declarators,
//! parameters and the result, `typeof` and `_Atomic`. Bindings are keyed
//! by declaration, never by type: bcc's types are structural, and two
//! equal types written through different typedefs are different sources.
//! GNU extension: GCC manual, "Common Variable Attributes", `copy`.

use super::super::{
    super::{
        Analyzer,
        AttributeSpecifier,
        BindingKind,
        DeclarationSpecifiers,
        Declarator,
        DirectDeclarator,
        ExpressionType,
        ExtendedType,
        Namespace,
        SpecifierExtension,
        SpecifierExtensionKind,
        SyntaxOperand,
        TypeName,
        TypeSpecifiers,
        types::TagKind,
    },
    catalog::{
        self,
        CopyDestination,
        MarkLevel,
        MarkTag,
        TagDepth,
    },
};
use crate::{
    translation_phases::parsing::{
        AttributePosition,
        AttributeSyntax,
    },
    util::bump::ArenaVec,
};

/// Something the type of a declaration carries for `copy`.
#[derive(Clone, Copy, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum TypeMark<'s> {
    /// An attribute written in the type, at `MarkLevel::Typedef` or
    /// `MarkLevel::Other`.
    Attribute(&'s str, MarkLevel),
    /// A structure, union or enumeration the type reaches, by tag index;
    /// `None` where it is deeper than [`TagDepth`] names.
    Tag(usize, Option<TagDepth>),
}

/// A step from a declaration's specifiers to its type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Derivation {
    Pointer,
    Array,
    Function,
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Records, under GCC's identity, the marks of the type the declaration
    /// of `binding` writes with `specifiers` and `declarator`: a function's
    /// or a variable's for its entity, merged over its declarations; a
    /// typedef's for that typedef, with the attributes its declaration
    /// writes, which GCC gives the type.
    pub(in crate::translation_phases::semantic_analysis) fn record_copy_type_marks(
        &mut self,
        binding: usize,
        specifiers: DeclarationSpecifiers<'tu>,
        declarator: Option<Declarator<'tu>>,
    ) {
        if !self.gcc_identity() {
            return;
        }
        let mut marks = ArenaVec::new_in(self.scratch);
        let declared = matches!(
            self.bindings[binding].kind,
            BindingKind::Function | BindingKind::Object
        )
        .then(|| self.entity_of(binding));
        self.attributes.copy_marking = declared;
        self.declaration_marks(specifiers, declarator, &mut marks);
        self.attributes.copy_marking = None;
        match self.bindings[binding].kind {
            | BindingKind::Typedef => {
                for list in self.declaration_attribute_lists(specifiers.extensions, declarator) {
                    for written in self.written_attributes(list) {
                        marks.push(TypeMark::Attribute(written.name, MarkLevel::Typedef));
                    }
                }
                let marks = self.scratch.alloc_slice_copy(&marks);
                _ = self.attributes.copy_typedef_marks.insert(binding, marks);
            },
            | BindingKind::Function | BindingKind::Object => {
                let entity = self.entity_of(binding);
                if let Some(&earlier) = self.attributes.copy_marks.get(&entity) {
                    marks.extend_from_slice(earlier);
                }
                let marks = self.scratch.alloc_slice_copy(&marks);
                _ = self.attributes.copy_marks.insert(entity, marks);
            },
            | _ => {},
        }
    }

    /// Records, under GCC's identity, the tag a structure, union or
    /// enumeration specifier names, and the attributes its lists write.
    pub(in crate::translation_phases::semantic_analysis) fn record_copy_tag(
        &mut self,
        specifier: usize,
        tag: usize,
        chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        if !self.gcc_identity() {
            return;
        }
        _ = self.attributes.copy_tag_specifiers.insert(specifier, tag);
        let mut names = ArenaVec::new_in(self.scratch);
        if let Some(&earlier) = self.attributes.copy_tag_names.get(&tag) {
            names.extend_from_slice(earlier);
        }
        for item in std::iter::successors(chain, |item| item.next) {
            if let SpecifierExtensionKind::Attributes(list) = item.kind {
                names.extend(
                    self.written_attributes(list)
                        .iter()
                        .map(|written| written.name),
                );
            }
        }
        let names = self.scratch.alloc_slice_copy(&names);
        _ = self.attributes.copy_tag_names.insert(tag, names);
    }

    /// Whether the type of the function or variable `source` carries any
    /// attribute at any level.
    pub(super) fn copy_type_carries(&mut self, source: usize) -> bool {
        let entity = self.entity_of(source);
        let marks = self
            .attributes
            .copy_marks
            .get(&entity)
            .copied()
            .unwrap_or(&[]);
        marks.iter().any(|&mark| match mark {
            | TypeMark::Attribute(..) => true,
            | TypeMark::Tag(tag, _) => !self.tag_attributes(tag).is_empty(),
        })
    }

    /// Whether every attribute the type of `source` carries is, where it
    /// is written, a class GCC 14's effect list measured for a variable's
    /// `copy` onto `destination` (`catalog::gcc_copy_type_measured`): bcc
    /// refuses every other, and from a function anything its type carries.
    pub(super) fn copy_type_measured(
        &mut self,
        source: usize,
        destination: CopyDestination,
    ) -> bool {
        let entity = self.entity_of(source);
        let marks = self
            .attributes
            .copy_marks
            .get(&entity)
            .copied()
            .unwrap_or(&[]);
        let object = self.bindings[source].kind == BindingKind::Object;
        marks.iter().all(|&mark| match mark {
            | TypeMark::Attribute(name, level) =>
                object && catalog::gcc_copy_type_measured(name, level, destination),
            | TypeMark::Tag(tag, depth) => {
                let kind = match self.types.tags[tag].kind {
                    | TagKind::Struct => MarkTag::Struct,
                    | TagKind::Union => MarkTag::Union,
                    | TagKind::Enum => MarkTag::Enum,
                };
                self.tag_attributes(tag).iter().all(|&name| {
                    object
                        && depth.is_some_and(|depth| {
                            catalog::gcc_copy_type_measured(
                                name,
                                MarkLevel::Tag(kind, depth),
                                destination,
                            )
                        })
                })
            },
        })
    }

    /// The attributes the tag `tag` carries: those its specifiers' lists
    /// write, and those its layout records however written.
    fn tag_attributes(&self, tag: usize) -> ArenaVec<'s, &'s str> {
        let record = self.types.tags[tag];
        let mut names = ArenaVec::new_in(self.scratch);
        if let Some(&written) = self.attributes.copy_tag_names.get(&tag) {
            names.extend_from_slice(written);
        }
        let facts = [
            (record.alignment.get() != 0, "aligned"),
            (record.packed.get(), "packed"),
            (record.transparent.get(), "transparent_union"),
            (record.reverse_storage.get(), "scalar_storage_order"),
            (record.hardbool.get().is_some(), "hardbool"),
            (record.microsoft_layout.get().is_some(), "ms_struct"),
        ];
        names.extend(
            facts
                .into_iter()
                .filter_map(|(holds, name)| holds.then_some(name)),
        );
        names
    }

    /// The marks of the type `specifiers` and `declarator` give.
    fn declaration_marks(
        &mut self,
        specifiers: DeclarationSpecifiers<'tu>,
        declarator: Option<Declarator<'tu>>,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        let mut base = ArenaVec::new_in(self.scratch);
        self.specifier_marks(specifiers, &mut base);
        let mut derivations = ArenaVec::new_in(self.scratch);
        if let Some(declarator) = declarator {
            derivations_of(declarator, &mut derivations);
            self.declarator_marks(declarator, false, marks);
        }
        marks.extend(base.iter().map(|&mark| derived(mark, &derivations)));
    }

    /// The marks the specifiers give the base type: the lists after a
    /// specifier, a calling convention keyword, the typedef, tag, `typeof`
    /// or `_Atomic` type named.
    fn specifier_marks(
        &mut self,
        specifiers: DeclarationSpecifiers<'tu>,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        for item in std::iter::successors(specifiers.extensions, |item| item.next) {
            match item.kind {
                | SpecifierExtensionKind::Attributes(list)
                    if list.syntax == AttributeSyntax::Standard
                        && list.position != AttributePosition::Entity =>
                    self.other_marks(list, marks),
                | SpecifierExtensionKind::MsModifier(_) =>
                    marks.push(TypeMark::Attribute("ms_modifier", MarkLevel::Other)),
                | _ => {},
            }
        }
        match specifiers.type_specifiers {
            | TypeSpecifiers::TypedefName(name) => {
                if let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
                    && let Some(&typedef) = self.attributes.copy_typedef_marks.get(&entry.binding)
                {
                    marks.extend_from_slice(typedef);
                }
            },
            | TypeSpecifiers::StructOrUnion(record) => {
                self.tag_mark(std::ptr::from_ref(record).addr(), marks);
            },
            | TypeSpecifiers::Enum(enumeration) => {
                self.tag_mark(std::ptr::from_ref(enumeration).addr(), marks);
            },
            | TypeSpecifiers::Extended(extended) => match *extended {
                | ExtendedType::Atomic(name) => self.type_name_marks(name, marks),
                | ExtendedType::Typeof {
                    operand: SyntaxOperand::Type(name),
                    ..
                } => self.type_name_marks(name, marks),
                | ExtendedType::Typeof {
                    operand: SyntaxOperand::Expression(expression),
                    ..
                } => {
                    // The type of a named function or variable carries its
                    // marks, and a function's attributes GCC gives its
                    // type; any other expression's type bcc does not read.
                    let named = match expression.kind {
                        | ExpressionType::Identifier(name) => self
                            .lookup(Namespace::Ordinary, name.name)
                            .map(|entry| entry.binding)
                            .filter(|&binding| {
                                matches!(
                                    self.bindings[binding].kind,
                                    BindingKind::Function | BindingKind::Object
                                )
                            }),
                        | _ => None,
                    };
                    let named = named.map(|binding| (binding, self.entity_of(binding)));
                    match named {
                        // A redeclaration through `typeof` of the entity it
                        // declares (glibc's `hidden_proto`) adds nothing to
                        // what its type carries.
                        | Some((_, entity)) if self.attributes.copy_marking == Some(entity) => {},
                        | Some((binding, entity)) => {
                            if let Some(&named) = self.attributes.copy_marks.get(&entity) {
                                marks.extend_from_slice(named);
                            }
                            if self.bindings[binding].kind == BindingKind::Function
                                && self.attributes.written_lists.contains_key(&entity)
                            {
                                marks.push(TypeMark::Attribute("typeof", MarkLevel::Other));
                            }
                        },
                        | None => marks.push(TypeMark::Attribute("typeof", MarkLevel::Other)),
                    }
                },
                | ExtendedType::Inferred | ExtendedType::AutoType =>
                    marks.push(TypeMark::Attribute("auto", MarkLevel::Other)),
                | _ => {},
            },
            | _ => {},
        }
    }

    /// The mark of the tag the specifier at `specifier` named, directly.
    fn tag_mark(&self, specifier: usize, marks: &mut ArenaVec<'s, TypeMark<'s>>) {
        if let Some(&tag) = self.attributes.copy_tag_specifiers.get(&specifier) {
            marks.push(TypeMark::Tag(tag, Some(TagDepth::Direct)));
        }
    }

    /// The marks of a type name.
    fn type_name_marks(
        &mut self,
        name: &'tu TypeName<'tu>,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        self.declaration_marks(name.declaration_specifiers, name.declarator, marks);
    }

    /// The marks `declarator` writes itself, all `MarkLevel::Other`: lists
    /// after a `*`, at the start of or inside parentheses, a standard list
    /// after an array or function declarator, a calling convention keyword,
    /// and every mark of each parameter. A GNU list after the declarator,
    /// and a standard one after its name, are the declaration's.
    fn declarator_marks(
        &mut self,
        declarator: Declarator<'tu>,
        inside: bool,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        for level in declarator.pointer.levels {
            for item in std::iter::successors(level.attributes, |item| item.next) {
                if let SpecifierExtensionKind::Attributes(list) = item.kind {
                    self.other_marks(list, marks);
                }
            }
        }
        for direct in declarator.kind {
            match *direct {
                | DirectDeclarator::Attributes(list) => {
                    let declaration = if list.syntax == AttributeSyntax::Standard {
                        list.position == AttributePosition::Entity
                    } else {
                        !inside
                    };
                    if !declaration {
                        self.other_marks(list, marks);
                    }
                },
                | DirectDeclarator::MsModifier(..) =>
                    marks.push(TypeMark::Attribute("ms_modifier", MarkLevel::Other)),
                | DirectDeclarator::Parenthesized(group) =>
                    self.declarator_marks(group.declarator, true, marks),
                | DirectDeclarator::Function { parameter_list, .. } =>
                    for parameter in parameter_list {
                        let mut found = ArenaVec::new_in(self.scratch);
                        self.declaration_marks(
                            parameter.declaration_specifiers,
                            parameter.declarator,
                            &mut found,
                        );
                        marks.extend(
                            found
                                .iter()
                                .map(|&mark| derived(mark, &[Derivation::Function])),
                        );
                    },
                | _ => {},
            }
        }
    }

    /// Each attribute `list` writes, as a `MarkLevel::Other` mark.
    fn other_marks(&self, list: &AttributeSpecifier<'tu>, marks: &mut ArenaVec<'s, TypeMark<'s>>) {
        for written in self.written_attributes(list) {
            marks.push(TypeMark::Attribute(written.name, MarkLevel::Other));
        }
    }

    /// Whether the variable `source` holds a function type and an attribute
    /// on any of its declarations that GCC gives that function type, or a
    /// `noreturn` bcc records for it: no copy from one is measured. An
    /// attribute GCC takes on an ordinary variable is the variable's (its
    /// alignment, section, ...: measured); any other written on it reaches
    /// the function type.
    pub(super) fn function_variable_carries(&mut self, source: usize) -> bool {
        if self.bindings[source].kind != BindingKind::Object
            || !self.holds_function_type(self.bindings[source].ty)
        {
            return false;
        }
        if self.functions.emission.noreturn.contains_key(&source) {
            return true;
        }
        let mut lists = ArenaVec::new_in(self.scratch);
        self.copied_lists(source, super::COPY_DEPTH, &mut lists);
        lists.iter().any(|list| {
            self.written_attributes(list)
                .iter()
                .any(|written| written.name != "copy" && !super::variable_attribute(written.name))
        })
    }
}

/// The steps from the specifiers to the type `declarator` declares, in
/// that order: its pointers, then its suffixes from the last, then those of
/// the declarator its parentheses hold.
fn derivations_of(declarator: Declarator<'_>, derivations: &mut ArenaVec<'_, Derivation>) {
    derivations.extend(
        declarator
            .pointer
            .levels
            .iter()
            .map(|_| Derivation::Pointer),
    );
    let mut inner = None;
    for direct in declarator.kind.iter().rev() {
        match *direct {
            | DirectDeclarator::Array { .. } => derivations.push(Derivation::Array),
            | DirectDeclarator::Function { .. } | DirectDeclarator::KAndRStyleFunction { .. } =>
                derivations.push(Derivation::Function),
            | DirectDeclarator::Parenthesized(group) => inner = Some(group.declarator),
            | _ => {},
        }
    }
    if let Some(inner) = inner {
        derivations_of(inner, derivations);
    }
}

/// `mark`, of a type, in the type `derivations` derive from it: a tag
/// directly reached becomes one a pointer points to, or an array's element,
/// after exactly that step; anything else derived is `MarkLevel::Other`.
fn derived<'s>(mark: TypeMark<'s>, derivations: &[Derivation]) -> TypeMark<'s> {
    if derivations.is_empty() {
        return mark;
    }
    match mark {
        | TypeMark::Attribute(name, _) => TypeMark::Attribute(name, MarkLevel::Other),
        | TypeMark::Tag(tag, depth) => TypeMark::Tag(
            tag,
            match (depth, derivations) {
                | (Some(TagDepth::Direct), [Derivation::Pointer]) => Some(TagDepth::Pointer),
                | (Some(TagDepth::Direct), [Derivation::Array]) => Some(TagDepth::Element),
                | _ => None,
            },
        ),
    }
}
