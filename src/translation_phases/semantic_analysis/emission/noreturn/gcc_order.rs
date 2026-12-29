//! Whether GCC applies a function declaration's `noreturn`, which depends on
//! the order GCC applies the declaration's attributes in and on the
//! attributes `noreturn` excludes.
//!
//! GCC (`decl_attributes`, through `c_decl_attributes` in `c-decl.cc`)
//! applies a declaration's attributes one at a time and ignores one that
//! conflicts with one already applied to the declaration, or to the
//! declarations of the same function before it, with "ignoring attribute
//! 'X' because it conflicts with attribute 'Y'" (`-Wattributes`).
//! `noreturn` and `const`, `pure`, `returns_twice`, `malloc`, `alloc_size`,
//! `alloc_align` and `warn_unused_result` exclude each other, as `const`
//! and `pure` do, and each of those two and the allocation attributes (GCC
//! manual, "Common Function Attributes"). The order is not the source's:
//!
//! 1. lists in a function type's position (a standard list after the parameter
//!    list), whose function type attributes go to the declared function's type
//!    while GCC reads the declarator;
//! 2. what the GNU lists after a `*` pass on to the declaration, then standard
//!    lists after the declared name. A list after a `*` applies to that pointer
//!    type: an attribute that needs a declaration passes on when a function, an
//!    array or the name follows the pointer (`ATTR_FLAG_FUNCTION_NEXT` and its
//!    siblings), and a function type attribute when a function follows, unless
//!    the pointer points to a function, whose type takes it; the others stay.
//!    What passed on is tried again at each later pointer with a list, from the
//!    derivation GCC applies first (`grokdeclarator`);
//! 3. GNU lists after the declarator;
//! 4. the lists among the declaration specifiers, a run of lists that no other
//!    token separates forming one group, later groups first and each in order
//!    (`declspecs_add_attrs` prepends a group).
//!
//! An attribute
//! GCC's handler rejects is not applied and excludes nothing: `malloc`,
//! `alloc_size` and `alloc_align` on a function that does not return a
//! pointer, `warn_unused_result` on one that returns `void`. A standard
//! `[[noreturn]]` is applied whatever came before, and excludes what comes
//! after; `_Noreturn` is no attribute.
//!
//! GCC checks a new attribute against the declaration's own attributes
//! (`DECL_ATTRIBUTES`), and against its type's only while it has none of its
//! own, then against the earlier declarations' own attributes, or their
//! type's while they have none, and their type's again
//! (`diag_attr_exclusions`). So `cold` before `warn_unused_result,
//! noreturn` lets `noreturn` apply, and a conflict with an earlier
//! declaration's type attribute is reported twice when that declaration
//! has no attribute of its own. Each warning names the conflicting
//! attributes in GCC's table order (alphabetical) and, after an earlier
//! declaration, points to its name ("previous declaration here"); it stands
//! at the first token of the line of the token after the declarator.
//!
//! `scripts/gcc_noreturn_order.py` measures all of this against GCC 14
//! (`tests/fixtures/semantic/gcc-noreturn-order.list`), which the `class.`
//! cases do for the attributes GCC keeps as the declaration's own
//! ([`OWN_ATTRIBUTES`]).
//! GNU extension: GCC manual, "Common Function Attributes", `noreturn`,
//! `const`, `pure`; "Attribute Syntax".

use super::super::super::{
    Analyzer,
    AttributeSpecifier,
    BindingKind,
    Scalar,
    SpecifierExtension,
    SpecifierExtensionKind,
    TypeId,
    TypeKind,
    attributes::{
        WrittenAttribute,
        written_attributes,
    },
    errors::SemanticErrorKind,
    scopes::Namespace,
};
use crate::{
    configuration::DiagnosticGroup,
    diagnostics::format_in,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            AttributePosition,
            AttributeSyntax,
            declaration_syntax::{
                DeclarationSpecifiers,
                Declarator,
                DirectDeclarator,
                TypeSpecifiers,
            },
        },
    },
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Applies the attributes of a declaration of the function `binding`
    /// (specifiers `spec`, `declarator`) as GCC does after its earlier
    /// declaration `previous`, records what it applied, reports the
    /// attributes it ignores for a conflict, and returns what the
    /// declaration gives the function.
    pub(super) fn gcc_function_attributes(
        &mut self,
        binding: usize,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
        previous: Option<usize>,
    ) -> Applied {
        let earlier = previous.map(|previous| {
            self.functions
                .emission
                .gcc_applied
                .get(&previous)
                .copied()
                .unwrap_or_default()
        });
        let result = self.result_class(self.bindings[binding].ty);
        let mut current = Applied::default();
        let mut conflicts: ArenaVec<'_, Conflict> = ArenaVec::new_in(self.scratch);
        for step in self.gcc_steps(spec, declarator) {
            current.apply(step, earlier, result, &mut conflicts);
        }
        if !conflicts.is_empty() {
            self.report_conflicts(declarator, previous, &conflicts);
        }
        let merged = earlier.map_or(current, |earlier| earlier.merge(current));
        _ = self.functions.emission.gcc_applied.insert(binding, merged);
        merged
    }

    /// What a function of type `ty` returns, as GCC's handlers ask.
    fn result_class(&self, ty: TypeId) -> Result {
        let TypeKind::Function { result, .. } = self.types.nodes[self.types.non_atomic(ty).index]
        else {
            return Result::Other;
        };
        match self.types.nodes[self.types.non_atomic(result).index] {
            | TypeKind::Scalar(Scalar::Void) => Result::Void,
            | TypeKind::Pointer(_) => Result::Pointer,
            | _ => Result::Other,
        }
    }

    /// The attributes of a declaration in the order GCC applies them (see
    /// the module documentation).
    fn gcc_steps(
        &self,
        spec: DeclarationSpecifiers<'tu>,
        declarator: Declarator<'tu>,
    ) -> ArenaVec<'_, Step> {
        let mut lists = DeclaratorSteps {
            typed:   ArenaVec::new_in(self.scratch),
            passed:  ArenaVec::new_in(self.scratch),
            named:   ArenaVec::new_in(self.scratch),
            postfix: ArenaVec::new_in(self.scratch),
        };
        let base_function = match spec.type_specifiers {
            | TypeSpecifiers::TypedefName(name) => self
                .lookup(Namespace::Ordinary, name.name)
                .is_some_and(|entry| {
                    let ty = self.types.non_atomic(self.bindings[entry.binding].ty);
                    matches!(self.types.nodes[ty.index], TypeKind::Function { .. })
                }),
            | _ => false,
        };
        self.declarator_steps(declarator, base_function, &mut lists);
        let specifiers = chain_lists(self.scratch, spec.extensions);
        let mut groups: ArenaVec<'_, (usize, usize)> = ArenaVec::new_in(self.scratch);
        for (index, list) in specifiers.iter().enumerate() {
            let joins = index > 0 && {
                let before = specifiers[index - 1];
                before.syntax == list.syntax && adjacent(before.source_vectors, list.source_vectors)
            };
            match groups.last_mut() {
                | Some(group) if joins => group.1 = index + 1,
                | _ => groups.push((index, index + 1)),
            }
        }
        let mut steps = lists.typed;
        steps.extend(lists.passed.iter().map(|&(step, _)| step));
        steps.extend(lists.named);
        steps.extend(lists.postfix);
        for &(start, end) in groups.iter().rev() {
            for &list in &specifiers[start..end] {
                // A standard list after a specifier belongs to the type.
                if list.syntax == AttributeSyntax::Standard
                    && list.position != AttributePosition::Entity
                {
                    continue;
                }
                self.push_steps(&mut steps, list, Place::Own);
            }
        }
        steps
    }

    /// Collects the steps of `declarator` into `lists` as GCC reads its
    /// derivations, from the one applied to the specifiers' type first
    /// (`grokdeclarator`): a list after a `*` applies to that pointer type,
    /// and passes on what needs the next derivation (a declaration
    /// attribute when a function, an array or the name follows, a function
    /// type attribute when a function follows and the pointer does not
    /// point to one); what an earlier pointer passed on is tried again at
    /// each later pointer with a list. `before_function` says whether the
    /// derivation before the declarator's first is a function type.
    fn declarator_steps(
        &self,
        declarator: Declarator<'tu>,
        before_function: bool,
        lists: &mut DeclaratorSteps<'_>,
    ) {
        let levels = declarator.pointer.levels.as_slice();
        let after_levels = direct_next(declarator);
        for (index, level) in levels.iter().enumerate() {
            let written = chain_lists(self.scratch, level.attributes);
            if written.is_empty() {
                continue;
            }
            let points_to_function = index == 0 && before_function;
            // Standard lists pass nothing on.
            let next = if index + 1 < levels.len()
                || !written
                    .iter()
                    .any(|list| list.syntax == AttributeSyntax::Gnu)
            {
                Next::Pointer
            } else {
                after_levels
            };
            for &list in &written {
                if list.syntax == AttributeSyntax::Gnu {
                    self.push_pointer_steps(&mut lists.passed, list);
                }
            }
            lists.passed.retain(|&(_, pass)| match pass {
                | Pass::Declaration => next != Next::Pointer,
                | Pass::FunctionType => !points_to_function && next == Next::Function,
                | Pass::Stays => false,
            });
        }
        let mut suffixes = 0;
        let mut first_suffix_function = false;
        let mut inner = None;
        for direct in declarator.kind {
            match *direct {
                | DirectDeclarator::Function { .. }
                | DirectDeclarator::KAndRStyleFunction { .. } => {
                    first_suffix_function |= suffixes == 0;
                    suffixes += 1;
                },
                | DirectDeclarator::Array { .. } => suffixes += 1,
                | DirectDeclarator::Parenthesized(group) => inner = Some(group.declarator),
                | DirectDeclarator::Attributes(list) => match list.syntax {
                    | AttributeSyntax::Gnu => self.push_steps(&mut lists.postfix, list, Place::Own),
                    // A standard list after the function's own parameter
                    // list gives its type a function type attribute.
                    | AttributeSyntax::Standard if suffixes == 1 && inner.is_none() =>
                        self.push_steps(&mut lists.typed, list, Place::FunctionType),
                    | AttributeSyntax::Standard if suffixes == 0 =>
                        self.push_steps(&mut lists.named, list, Place::Own),
                    | AttributeSyntax::Standard | AttributeSyntax::Msvc => {},
                },
                | _ => {},
            }
        }
        if let Some(inner) = inner {
            let before = if suffixes > 0 {
                first_suffix_function
            } else {
                levels.is_empty() && before_function
            };
            self.declarator_steps(inner, before, lists);
        }
    }

    /// Appends the steps of the attributes of `list`, written at `place`.
    fn push_steps(
        &self,
        steps: &mut ArenaVec<'_, Step>,
        list: &'tu AttributeSpecifier<'tu>,
        place: Place,
    ) {
        if list.recovered || list.syntax == AttributeSyntax::Msvc {
            return;
        }
        for attribute in written_attributes(list, self.context) {
            let Some(step) = self.attribute_step(list, attribute) else {
                continue;
            };
            // Only a function type attribute applies to a function type.
            if place == Place::FunctionType
                && !matches!(step, Step::Tracked(tracked) if tracked.on_type())
            {
                continue;
            }
            steps.push(step);
        }
    }

    /// Appends the steps of the GNU attributes of `list`, written after a
    /// `*`, with how each fares there.
    fn push_pointer_steps(
        &self,
        steps: &mut ArenaVec<'_, (Step, Pass)>,
        list: &'tu AttributeSpecifier<'tu>,
    ) {
        if list.recovered {
            return;
        }
        for attribute in written_attributes(list, self.context) {
            let pass = match self.attribute_step(list, attribute) {
                | Some(Step::Tracked(tracked)) if tracked.on_type() => Pass::FunctionType,
                | Some(Step::Tracked(_)) => Pass::Declaration,
                | Some(Step::Other { own: true, .. })
                    if !STAYING_ATTRIBUTES.contains(&attribute.name) =>
                    Pass::Declaration,
                | _ => Pass::Stays,
            };
            if let Some(step) = self.attribute_step(list, attribute) {
                steps.push((step, pass));
            }
        }
    }

    /// The step of `attribute`, written in `list`. GCC ignores an attribute
    /// it does not know, or in a namespace other than `gnu`.
    fn attribute_step(
        &self,
        list: &'tu AttributeSpecifier<'tu>,
        attribute: WrittenAttribute<'_>,
    ) -> Option<Step> {
        Some(match attribute.namespace {
            | None if list.syntax == AttributeSyntax::Standard => match attribute.name {
                | "noreturn" | "Noreturn" => Step::StandardNoreturn,
                | "maybe_unused" | "nodiscard" => Step::Other {
                    own:    true,
                    copied: true,
                },
                | _ => Step::Other {
                    own:    false,
                    copied: false,
                },
            },
            | None | Some("gnu") => match attribute.name {
                | "copy" => {
                    let source = self
                        .copy_binding(attribute)
                        .filter(|&source| self.bindings[source].kind == BindingKind::Function)?;
                    Step::Copy {
                        source,
                        applied: self.functions.emission.gcc_applied.get(&source).copied(),
                        volatile: self.functions.emission.noreturn.contains_key(&source),
                    }
                },
                | name => Tracked::named(name).map_or_else(
                    || {
                        let own = OWN_ATTRIBUTES.contains(&name);
                        Step::Other {
                            own,
                            copied: own && !NOT_COPIED.contains(&name),
                        }
                    },
                    Step::Tracked,
                ),
            },
            | Some(_) => return None,
        })
    }

    /// Reports the attributes GCC ignores for `conflicts`, at the line
    /// GCC gives (the module documentation), each with a note at the name
    /// of the declaration GCC checked it against: `previous`, or the source
    /// of the `copy` that brought it.
    fn report_conflicts(
        &mut self,
        declarator: Declarator<'tu>,
        previous: Option<usize>,
        conflicts: &[Conflict],
    ) {
        let last = Context::last_source_vector(declarator.source_vectors);
        let after = self.context.following_token_vector(last).unwrap_or(last);
        let at = self.context.first_token_on_line(after);
        for &Conflict {
            ignored,
            kept,
            copied,
        } in conflicts
        {
            let note = copied
                .or(previous)
                .map(|declaration| self.bindings[declaration].name.source_vectors);
            let text = format_in!(
                self.scratch,
                "ignoring attribute '{}' because it conflicts with attribute '{}'",
                ignored.name(),
                kept.name(),
            );
            let text = self.context.string_cache.intern(text);
            self.group_diagnostic(
                DiagnosticGroup::GccAttributes,
                SemanticErrorKind::AttributeWarning(DiagnosticGroup::GccAttributes),
                at,
                Some(text),
                note,
            );
        }
    }
}

/// The attribute specifiers of the chain `chain`, in source order.
fn chain_lists<'a, 'tu>(
    scratch: &'a crate::util::bump::Bump,
    chain: Option<&'tu SpecifierExtension<'tu>>,
) -> ArenaVec<'a, &'tu AttributeSpecifier<'tu>> {
    let mut lists = ArenaVec::new_in(scratch);
    let mut chain = chain;
    while let Some(item) = chain {
        if let SpecifierExtensionKind::Attributes(list) = item.kind {
            lists.push(list);
        }
        chain = item.next;
    }
    lists.reverse();
    lists
}

/// Whether the parser tokens of `second` follow those of `first` with no
/// token between them.
fn adjacent(first: SourceVectors, second: SourceVectors) -> bool {
    first.length() > 0
        && second.length() > 0
        && first.arena_tag() == second.arena_tag()
        && first.start_index() + first.length() == second.start_index()
}

/// The declaration attributes GCC keeps on the pointer type after a `*`
/// (`pass.` cases): they do not need a declaration.
const STAYING_ATTRIBUTES: &[&str] = &["aligned", "cold", "hot", "unused", "visibility"];

/// The declaration attributes, other than the tracked ones, that GCC 14
/// keeps among a function declaration's own attributes, as the `class.`
/// cases measure them; any other attribute it keeps on the type or drops.
const OWN_ATTRIBUTES: &[&str] = &[
    "aligned",
    "cold",
    "constructor",
    "destructor",
    "expected_throw",
    "externally_visible",
    "fentry_name",
    "fentry_section",
    "flatten",
    "hot",
    "leaf",
    "naked",
    "no_icf",
    "no_instrument_function",
    "no_profile_instrument_function",
    "no_reorder",
    "no_sanitize_address",
    "no_sanitize_undefined",
    "no_split_stack",
    "no_stack_limit",
    "no_stack_protector",
    "noclone",
    "noinline",
    "noipa",
    "noplt",
    "nothrow",
    "optimize",
    "patchable_function_entry",
    "retain",
    "section",
    "simd",
    "stack_protect",
    "tainted_args",
    "target",
    "unused",
    "used",
    "visibility",
    "warning",
    "weak",
    "zero_call_used_regs",
];

/// The declaration attributes GCC's `copy` leaves behind, which name the
/// source's linkage, inlining or visibility (GCC manual, "Common Function
/// Attributes", `copy`).
const NOT_COPIED: &[&str] = &[
    "alias",
    "always_inline",
    "gnu_inline",
    "ifunc",
    "noinline",
    "visibility",
    "weak",
    "weakref",
];

/// An attribute GCC ignored for a conflict with one it had applied, and
/// the function a `copy` brought it from.
#[derive(Clone, Copy)]
struct Conflict {
    ignored: Tracked,
    kept:    Tracked,
    copied:  Option<usize>,
}

/// Where an attribute list stands, for what of it applies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// Among the specifiers, after the declarator, or after the name.
    Own,
    /// A standard list after the function's parameter list.
    FunctionType,
}

/// The steps of a declarator's lists, by when GCC applies them.
struct DeclaratorSteps<'a> {
    typed:   ArenaVec<'a, Step>,
    /// What the lists after a `*` pass on, with how each fares at a later
    /// pointer.
    passed:  ArenaVec<'a, (Step, Pass)>,
    named:   ArenaVec<'a, Step>,
    postfix: ArenaVec<'a, Step>,
}

/// What follows a pointer among GCC's derivations, which decides what its
/// list passes on (`ATTR_FLAG_FUNCTION_NEXT`, `ATTR_FLAG_ARRAY_NEXT`,
/// `ATTR_FLAG_DECL_NEXT`, or none).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Pointer,
    Function,
    Array,
    Name,
}

/// How an attribute after a `*` fares: passed on as one that needs a
/// declaration (`decl_required`), passed on as a function type attribute
/// unless the pointer points to a function (whose type takes it), or kept
/// on the pointer type.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Declaration,
    FunctionType,
    Stays,
}

/// What follows the pointers of `declarator`: its last suffix (the
/// derivation GCC applies first), else its name, else what the
/// parenthesized declarator inside it starts with.
fn direct_next(declarator: Declarator<'_>) -> Next {
    let mut last_suffix = None;
    let mut inner = None;
    for direct in declarator.kind {
        match *direct {
            | DirectDeclarator::Function { .. } | DirectDeclarator::KAndRStyleFunction { .. } =>
                last_suffix = Some(Next::Function),
            | DirectDeclarator::Array { .. } => last_suffix = Some(Next::Array),
            | DirectDeclarator::Parenthesized(group) => inner = Some(group.declarator),
            | _ => {},
        }
    }
    match (last_suffix, inner) {
        | (Some(next), _) => next,
        | (None, Some(inner)) if !inner.pointer.levels.is_empty() => Next::Pointer,
        | (None, Some(inner)) => direct_next(inner),
        | (None, None) => Next::Name,
    }
}

/// One attribute, as GCC applies it.
#[derive(Clone, Copy)]
#[expect(
    variant_size_differences,
    reason = "a declaration's steps are few and live in scratch memory"
)]
enum Step {
    Tracked(Tracked),
    StandardNoreturn,
    /// Another attribute, which GCC keeps among the declaration's own
    /// (`own`) or not, and copies with them (`copied`) or not.
    Other {
        own:    bool,
        copied: bool,
    },
    /// `copy` of the function `source`: what GCC applied to it, applied
    /// again here and checked against it, and whether it does not return,
    /// which GCC carries whatever the attributes do (`TREE_THIS_VOLATILE`
    /// in `handle_copy_attribute`).
    Copy {
        source:   usize,
        applied:  Option<Applied>,
        volatile: bool,
    },
}

/// What a function returns, as the handlers of `malloc`, the allocation
/// attributes and `warn_unused_result` ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Result {
    Void,
    Pointer,
    Other,
}

/// The attributes the exclusions relate, in the order of GCC's exclusion
/// tables (`c-attribs.cc`), which is alphabetical.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tracked {
    AllocAlign,
    AllocSize,
    Const,
    Malloc,
    Noreturn,
    Pure,
    ReturnsTwice,
    WarnUnusedResult,
}

const TRACKED: [Tracked; 8] = [
    Tracked::AllocAlign,
    Tracked::AllocSize,
    Tracked::Const,
    Tracked::Malloc,
    Tracked::Noreturn,
    Tracked::Pure,
    Tracked::ReturnsTwice,
    Tracked::WarnUnusedResult,
];

impl Tracked {
    fn named(name: &str) -> Option<Self> {
        TRACKED.into_iter().find(|tracked| tracked.name() == name)
    }

    const fn name(self) -> &'static str {
        match self {
            | Self::AllocAlign => "alloc_align",
            | Self::AllocSize => "alloc_size",
            | Self::Const => "const",
            | Self::Malloc => "malloc",
            | Self::Noreturn => "noreturn",
            | Self::Pure => "pure",
            | Self::ReturnsTwice => "returns_twice",
            | Self::WarnUnusedResult => "warn_unused_result",
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The attributes this one excludes, and that exclude it.
    const fn excludes(self) -> u8 {
        const fn bits(list: &[Tracked]) -> u8 {
            let mut bits = 0;
            let mut index = 0;
            while index < list.len() {
                bits |= list[index].bit();
                index += 1;
            }
            bits
        }
        match self {
            | Self::Noreturn => bits(&[
                Self::AllocAlign,
                Self::AllocSize,
                Self::Const,
                Self::Malloc,
                Self::Pure,
                Self::ReturnsTwice,
                Self::WarnUnusedResult,
            ]),
            | Self::Const => bits(&[
                Self::AllocAlign,
                Self::AllocSize,
                Self::Malloc,
                Self::Noreturn,
                Self::Pure,
            ]),
            | Self::Pure => bits(&[
                Self::AllocAlign,
                Self::AllocSize,
                Self::Const,
                Self::Malloc,
                Self::Noreturn,
            ]),
            | Self::Malloc | Self::AllocSize | Self::AllocAlign =>
                bits(&[Self::Const, Self::Noreturn, Self::Pure]),
            | Self::ReturnsTwice | Self::WarnUnusedResult => bits(&[Self::Noreturn]),
        }
    }

    /// Whether GCC keeps the attribute on the function type rather than
    /// among the declaration's own attributes.
    const fn on_type(self) -> bool {
        matches!(
            self,
            Self::AllocAlign | Self::AllocSize | Self::WarnUnusedResult
        )
    }

    /// Whether GCC's handler applies the attribute to a function returning
    /// `result`.
    fn applies(self, result: Result) -> bool {
        match self {
            | Self::Malloc | Self::AllocSize | Self::AllocAlign => result == Result::Pointer,
            | Self::WarnUnusedResult => result != Result::Void,
            | _ => true,
        }
    }
}

/// The tracked attributes GCC has applied to a function's declarations: its
/// own and its type's, and whether it has any attribute of its own.
#[derive(Clone, Copy, Default)]
pub(in crate::translation_phases::semantic_analysis) struct Applied {
    own:     u8,
    typed:   u8,
    any_own: bool,
    /// Whether a GNU `noreturn` was applied, or a `copy` of a function
    /// that does not return, which makes the function type `noreturn` (a
    /// standard one only the declaration).
    gnu:     bool,
    /// Whether it has an attribute of its own that GCC's `copy` copies.
    copied:  bool,
}

impl Applied {
    /// Whether a GNU `noreturn` was applied.
    pub(super) const fn typed_noreturn(self) -> bool {
        self.gnu
    }

    /// Whether `tracked` was applied.
    pub(super) const fn has(self, tracked: Tracked) -> bool {
        (self.own | self.typed) & tracked.bit() != 0
    }

    /// Both declarations' attributes, `later`'s after these.
    const fn merge(self, later: Self) -> Self {
        Self {
            own:     self.own | later.own,
            typed:   self.typed | later.typed,
            any_own: self.any_own || later.any_own,
            gnu:     self.gnu || later.gnu,
            copied:  self.copied || later.copied,
        }
    }

    /// Applies `step` to a function returning `result` after the earlier
    /// declarations' attributes `earlier`, appending to `conflicts` each
    /// attribute GCC ignores.
    fn apply(
        &mut self,
        step: Step,
        earlier: Option<Self>,
        result: Result,
        conflicts: &mut ArenaVec<'_, Conflict>,
    ) {
        match step {
            | Step::Other { own, copied } => {
                self.any_own |= own;
                self.copied |= copied;
            },
            | Step::StandardNoreturn => {
                self.own |= Tracked::Noreturn.bit();
                self.any_own = true;
                self.copied = true;
            },
            | Step::Tracked(tracked) =>
                self.apply_tracked(tracked, earlier, result, conflicts, None),
            | Step::Copy {
                source,
                applied,
                volatile,
            } => {
                // GCC checks what it copies against the source alone.
                if let Some(applied) = applied {
                    for bits in [applied.own, applied.typed] {
                        for tracked in TRACKED {
                            if bits & tracked.bit() != 0 {
                                self.apply_tracked(
                                    tracked,
                                    Some(applied),
                                    result,
                                    conflicts,
                                    Some(source),
                                );
                            }
                        }
                    }
                    self.any_own |= applied.copied;
                    self.copied |= applied.copied;
                }
                self.gnu |= volatile;
            },
        }
    }

    /// Applies the tracked attribute `tracked` ([`Self::apply`]), brought
    /// by a `copy` of `copied` if it was.
    fn apply_tracked(
        &mut self,
        tracked: Tracked,
        earlier: Option<Self>,
        result: Result,
        conflicts: &mut ArenaVec<'_, Conflict>,
        copied: Option<usize>,
    ) {
        let excluded = tracked.excludes();
        let start = conflicts.len();
        let mut report = |bits: u8| {
            for kept in TRACKED {
                if bits & excluded & kept.bit() != 0 {
                    conflicts.push(Conflict {
                        ignored: tracked,
                        kept,
                        copied,
                    });
                }
            }
        };
        if let Some(earlier) = earlier {
            report(if earlier.any_own {
                earlier.own
            } else {
                earlier.typed
            });
            report(earlier.typed);
        }
        report(if self.any_own { self.own } else { self.typed });
        if conflicts.len() > start || !tracked.applies(result) {
            return;
        }
        if tracked.on_type() {
            self.typed |= tracked.bit();
        } else {
            self.own |= tracked.bit();
            self.any_own = true;
            self.copied = true;
        }
        self.gnu |= tracked == Tracked::Noreturn;
    }
}
