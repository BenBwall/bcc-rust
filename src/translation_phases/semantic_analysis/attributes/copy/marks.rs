//! What the type of a declaration carries for GCC's `copy`, read from the
//! declaration as written, under GCC's identity. GCC's `copy` gives what it
//! is written on the attributes of one type: the type of what it names, or
//! the type that points to (`handle_copy_attribute`); of a function, its
//! own function type, never its parameters' or result's. The effect list
//! measures which levels GCC reads for each kind of source (the `level.`
//! probes, `catalog/copy_types.rs`): what a level GCC does not read carries
//! is dropped, and of the levels it reads bcc carries only the classes the
//! effect list measured and refuses the rest.
//!
//! Each declaration of a function, a variable or a typedef records its
//! marks ([`TypeMark`]): every attribute written anywhere in its type, with
//! the path from the declared type to the type it is written on ([`Path`]),
//! through the typedefs it names (each typedef's own marks and the
//! attributes its declaration writes), the structures, unions and
//! enumerations it names (their attributes are read when a `copy` asks, so
//! a later definition counts), pointer, array and function declarators,
//! parameters and the result, `typeof` and `_Atomic`. Bindings are keyed
//! by declaration, never by type: bcc's types are structural, and two
//! equal types written through different typedefs are different sources.
//! An attribute whose exact place bcc does not track is put on the
//! outermost type it may be on, never deeper.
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
        CopySource,
        MarkCarrier,
        MarkTag,
        TypeLevel,
    },
};
use crate::{
    translation_phases::parsing::{
        AttributePosition,
        AttributeSyntax,
    },
    util::bump::ArenaVec,
};

/// Something the type of a declaration carries for `copy`, and where.
#[derive(Clone, Copy, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum TypeMark<'s> {
    /// An attribute written on a typedef (`MarkCarrier::Typedef`) or
    /// anywhere else in the type (`MarkCarrier::Other`).
    Attribute(&'s str, MarkCarrier, Path),
    /// A structure, union or enumeration the type reaches, by tag index.
    Tag(usize, Path),
}

/// A step from a type to a type in it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Pointer,
    Array,
    Result,
    Parameter,
}

/// The path from a declared type to a type in it: its first two steps,
/// which decide its [`TypeLevel`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(in crate::translation_phases::semantic_analysis) struct Path {
    steps: [Option<Step>; 2],
}

impl Path {
    /// This path, then `step`.
    fn then(self, step: Step) -> Self {
        self.join(Self {
            steps: [Some(step), None],
        })
    }

    /// This path, then `inner`.
    fn join(self, inner: Self) -> Self {
        let mut steps = self.steps;
        let mut next = inner.steps.into_iter().flatten();
        for slot in &mut steps {
            if slot.is_none() {
                *slot = next.next();
            }
        }
        Self { steps }
    }

    /// Where the type this path reaches is.
    fn level(self) -> TypeLevel {
        match self.steps {
            | [None, _] => TypeLevel::Direct,
            | [Some(Step::Pointer), None] => TypeLevel::Pointee,
            | [Some(Step::Pointer), Some(Step::Pointer)] => TypeLevel::Pointee2,
            | [Some(Step::Pointer), Some(Step::Array)] => TypeLevel::PointeeElement,
            | [Some(Step::Pointer), Some(Step::Result)] => TypeLevel::PointeeResult,
            | [Some(Step::Pointer), Some(Step::Parameter)] => TypeLevel::PointeeParameter,
            | [Some(Step::Array), _] => TypeLevel::Element,
            | [Some(Step::Result), _] => TypeLevel::Result,
            | [Some(Step::Parameter), _] => TypeLevel::Parameter,
        }
    }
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
        self.declaration_marks(specifiers, declarator, Path::default(), &mut marks);
        self.attributes.copy_marking = None;
        match self.bindings[binding].kind {
            | BindingKind::Typedef => {
                for list in self.declaration_attribute_lists(specifiers.extensions, declarator) {
                    for written in self.written_attributes(list) {
                        marks.push(TypeMark::Attribute(
                            written.name,
                            MarkCarrier::Typedef,
                            Path::default(),
                        ));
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

    /// Whether the type of the function or variable `source` carries an
    /// attribute at a level GCC's `copy` reads.
    pub(super) fn copy_type_carries(&mut self, source: usize) -> bool {
        let (kind, marks) = self.source_marks(source);
        marks.iter().any(|&mark| {
            catalog::gcc_copy_reads(kind, mark_path(mark).level()) != Some(false)
                && self.mark_carries(mark)
        })
    }

    /// Whether every attribute the type of `source` carries at a level
    /// GCC's `copy` reads is, where it is written, a class GCC 14's effect
    /// list measured for a variable's `copy` onto `destination`
    /// (`catalog::gcc_copy_type_measured`): bcc refuses every other, and
    /// from a function anything its own type carries.
    pub(super) fn copy_type_measured(
        &mut self,
        source: usize,
        destination: CopyDestination,
    ) -> bool {
        let (kind, marks) = self.source_marks(source);
        let object = kind == CopySource::Object;
        marks.iter().all(|&mark| {
            let level = mark_path(mark).level();
            match catalog::gcc_copy_reads(kind, level) {
                | Some(false) => true,
                | None => !self.mark_carries(mark),
                | Some(true) => match mark {
                    | TypeMark::Attribute(name, carrier, _) =>
                        object && catalog::gcc_copy_type_measured(name, carrier, level, destination),
                    | TypeMark::Tag(tag, _) => {
                        let carrier = MarkCarrier::Tag(match self.types.tags[tag].kind {
                            | TagKind::Struct => MarkTag::Struct,
                            | TagKind::Union => MarkTag::Union,
                            | TagKind::Enum => MarkTag::Enum,
                        });
                        self.tag_attributes(tag).iter().all(|&name| {
                            object
                                && catalog::gcc_copy_type_measured(name, carrier, level, destination)
                        })
                    },
                },
            }
        })
    }

    /// The kind of source `source` is, and its marks.
    fn source_marks(&mut self, source: usize) -> (CopySource, &'s [TypeMark<'s>]) {
        let entity = self.entity_of(source);
        let kind = if self.bindings[source].kind == BindingKind::Function {
            CopySource::Function
        } else {
            CopySource::Object
        };
        let marks = self
            .attributes
            .copy_marks
            .get(&entity)
            .copied()
            .unwrap_or(&[]);
        (kind, marks)
    }

    /// Whether `mark` carries an attribute.
    fn mark_carries(&self, mark: TypeMark<'s>) -> bool {
        match mark {
            | TypeMark::Attribute(..) => true,
            | TypeMark::Tag(tag, _) => !self.tag_attributes(tag).is_empty(),
        }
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

    /// The marks of the type `specifiers` and `declarator` give, at
    /// `prefix` from the declared type.
    fn declaration_marks(
        &mut self,
        specifiers: DeclarationSpecifiers<'tu>,
        declarator: Option<Declarator<'tu>>,
        prefix: Path,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        let base = match declarator {
            | Some(declarator) => self.declarator_marks(declarator, prefix, false, marks),
            | None => prefix,
        };
        self.specifier_marks(specifiers, prefix, base, marks);
    }

    /// The marks the specifiers give the base type, at `base`: the lists
    /// after a specifier, the typedef, tag, `typeof` or `_Atomic` type
    /// named; a calling convention keyword, at `prefix`.
    fn specifier_marks(
        &mut self,
        specifiers: DeclarationSpecifiers<'tu>,
        prefix: Path,
        base: Path,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        for item in std::iter::successors(specifiers.extensions, |item| item.next) {
            match item.kind {
                | SpecifierExtensionKind::Attributes(list)
                    if list.syntax == AttributeSyntax::Standard
                        && list.position != AttributePosition::Entity =>
                    self.other_marks(list, base, marks),
                | SpecifierExtensionKind::MsModifier(_) => marks.push(TypeMark::Attribute(
                    "ms_modifier",
                    MarkCarrier::Other,
                    prefix,
                )),
                | _ => {},
            }
        }
        let joined = |marks: &mut ArenaVec<'s, TypeMark<'s>>, found: &[TypeMark<'s>]| {
            marks.extend(found.iter().map(|&mark| match mark {
                | TypeMark::Attribute(name, carrier, path) =>
                    TypeMark::Attribute(name, carrier, base.join(path)),
                | TypeMark::Tag(tag, path) => TypeMark::Tag(tag, base.join(path)),
            }));
        };
        match specifiers.type_specifiers {
            | TypeSpecifiers::TypedefName(name) => {
                if let Some(entry) = self.lookup(Namespace::Ordinary, name.name)
                    && let Some(&typedef) = self.attributes.copy_typedef_marks.get(&entry.binding)
                {
                    joined(marks, typedef);
                }
            },
            | TypeSpecifiers::StructOrUnion(record) => {
                self.tag_mark(std::ptr::from_ref(record).addr(), base, marks);
            },
            | TypeSpecifiers::Enum(enumeration) => {
                self.tag_mark(std::ptr::from_ref(enumeration).addr(), base, marks);
            },
            | TypeSpecifiers::Extended(extended) => match *extended {
                | ExtendedType::Atomic(name)
                | ExtendedType::Typeof {
                    operand: SyntaxOperand::Type(name),
                    ..
                } => self.type_name_marks(name, base, marks),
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
                                joined(marks, named);
                            }
                            if self.bindings[binding].kind == BindingKind::Function
                                && self.attributes.written_lists.contains_key(&entity)
                            {
                                marks.push(TypeMark::Attribute("typeof", MarkCarrier::Other, base));
                            }
                        },
                        | None =>
                            marks.push(TypeMark::Attribute("typeof", MarkCarrier::Other, base)),
                    }
                },
                | ExtendedType::Inferred | ExtendedType::AutoType =>
                    marks.push(TypeMark::Attribute("auto", MarkCarrier::Other, base)),
                | _ => {},
            },
            | _ => {},
        }
    }

    /// The mark of the tag the specifier at `specifier` named, at `path`.
    fn tag_mark(&self, specifier: usize, path: Path, marks: &mut ArenaVec<'s, TypeMark<'s>>) {
        if let Some(&tag) = self.attributes.copy_tag_specifiers.get(&specifier) {
            marks.push(TypeMark::Tag(tag, path));
        }
    }

    /// The marks of a type name, at `prefix`.
    fn type_name_marks(
        &mut self,
        name: &'tu TypeName<'tu>,
        prefix: Path,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        self.declaration_marks(name.declaration_specifiers, name.declarator, prefix, marks);
    }

    /// The marks `declarator` writes itself, the type it declares at
    /// `prefix`, and the path to the type its specifiers give: its
    /// parentheses' declarator is outermost, then its suffixes in order,
    /// then its pointers. A parameter's marks are at the function type's
    /// parameter step; a list after an array or function declarator is on
    /// that type; a list after a `*`, at the start of or inside
    /// parentheses, and a calling convention keyword are put on the
    /// outermost type they may be on. A GNU list after the declarator, and
    /// a standard one after its name, are the declaration's.
    fn declarator_marks(
        &mut self,
        declarator: Declarator<'tu>,
        prefix: Path,
        inside: bool,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) -> Path {
        let mut path = prefix;
        if let Some(group) = declarator.kind.iter().find_map(|direct| match *direct {
            | DirectDeclarator::Parenthesized(group) => Some(group),
            | _ => None,
        }) {
            path = self.declarator_marks(group.declarator, prefix, true, marks);
        }
        let mut node = prefix;
        for direct in declarator.kind {
            match *direct {
                | DirectDeclarator::Attributes(list) => {
                    let declaration = if list.syntax == AttributeSyntax::Standard {
                        list.position == AttributePosition::Entity
                    } else {
                        !inside
                    };
                    if !declaration {
                        self.other_marks(list, node, marks);
                    }
                },
                | DirectDeclarator::MsModifier(..) => marks.push(TypeMark::Attribute(
                    "ms_modifier",
                    MarkCarrier::Other,
                    prefix,
                )),
                | DirectDeclarator::Array { .. } => {
                    node = path;
                    path = path.then(Step::Array);
                },
                | DirectDeclarator::Function { parameter_list, .. } => {
                    node = path;
                    for parameter in parameter_list {
                        self.declaration_marks(
                            parameter.declaration_specifiers,
                            parameter.declarator,
                            path.then(Step::Parameter),
                            marks,
                        );
                    }
                    path = path.then(Step::Result);
                },
                | DirectDeclarator::KAndRStyleFunction { .. } => {
                    node = path;
                    path = path.then(Step::Result);
                },
                | _ => {},
            }
        }
        for level in declarator.pointer.levels {
            for item in std::iter::successors(level.attributes, |item| item.next) {
                if let SpecifierExtensionKind::Attributes(list) = item.kind {
                    self.other_marks(list, path, marks);
                }
            }
        }
        for _ in declarator.pointer.levels {
            path = path.then(Step::Pointer);
        }
        path
    }

    /// Each attribute `list` writes, as a `MarkCarrier::Other` mark at
    /// `path`.
    fn other_marks(
        &self,
        list: &AttributeSpecifier<'tu>,
        path: Path,
        marks: &mut ArenaVec<'s, TypeMark<'s>>,
    ) {
        for written in self.written_attributes(list) {
            marks.push(TypeMark::Attribute(written.name, MarkCarrier::Other, path));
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

/// Where `mark` is.
fn mark_path(mark: TypeMark<'_>) -> Path {
    match mark {
        | TypeMark::Attribute(_, _, path) | TypeMark::Tag(_, path) => path,
    }
}
