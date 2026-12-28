//! Enumeration specifiers: the tag, its C23 fixed underlying type, each
//! enumerator's value and type, and the enumeration's completion.
//!
//! [`Analyzer::enum_specifier`] declares or finds the tag and schedules the
//! underlying type ([`Analyzer::enum_underlying`]) before the members
//! ([`Analyzer::enum_member`], [`Analyzer::enumerator_done`]). An
//! enumeration with a fixed underlying type is complete from its `:` on, its
//! enumerators have its type and must fit the underlying type. One without
//! takes its compatible integer type from its values when the list ends
//! ([`Analyzer::complete_enumeration`]); an enumerator outside `int` has its
//! expression's type while the list is open and the enumeration's type after
//! it, as GCC and Clang type it in every revision. The members and their
//! values are retained per tag ([`Tag::enumerators`]): C23 compares them for
//! two enumerations of one tag in two scopes, and a definition repeated in
//! the tag's scope with the same members is the same type, whose enumerators
//! are declared again without a redefinition error.
//!
//! C99: §6.7.2.2, pp. 104-105; PDF pp. 116-117.
//! C23 (N3220): §6.7.3.3, pp. 109-111; PDF pp. 122-124; §6.2.7 paragraph 1,
//! pp. 43-44; PDF pp. 56-57; §6.7.3.4 paragraph 1, p. 114; PDF p. 127.

use super::{
    Analyzer,
    BindingKind,
    Duration,
    Integer,
    Layout,
    Linkage,
    RetainedEnumerator,
    SemanticErrorKind,
    SourceVectors,
    Work,
    declarations::compatible_enum_type,
    facts::UnsupportedAttribute,
    types::{
        Tag,
        TagKind,
        TypeId,
        TypeKind,
    },
};
use crate::{
    configuration::RuleSet,
    target::Scalar,
    translation_phases::parsing::{
        SpecifierExtensionKind,
        declaration_syntax::{
            DeclarationSpecifiers,
            EnumSpecifier,
            Enumerator,
            FunctionSpecifiers,
            TypeSpecifiers,
        },
    },
    util::{
        arena_list::ArenaList,
        bump::ArenaVec,
        string_cache::StringCacheId,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Declares, finds or defines the enumeration `s` names and schedules
    /// its fixed underlying type, then its members. `standalone` is a
    /// declaration of the specifier alone, where `enum E : T;` declares the
    /// tag in the current scope.
    /// C23 (N3220): §6.7.3.3 paragraphs 6-8, p. 110; PDF p. 123.
    pub(super) fn enum_specifier(&mut self, s: &'tu EnumSpecifier<'tu>, standalone: bool) {
        let fixed = s.underlying_type.is_some();
        let body = s.enumeration_list.is_some();
        // An unnamed enumeration has nothing to declare without its list.
        let misplaced = fixed && !body && (!standalone || s.name.is_none());
        let before = self.types.tags.len();
        let (tag, define) = self.tag(
            TagKind::Enum,
            s.name,
            body,
            fixed && standalone && !body,
            fixed,
            s.source_vectors,
        );
        let fresh = tag >= before;
        if misplaced {
            self.error(
                SemanticErrorKind::MisplacedEnumUnderlyingType,
                s.source_vectors,
                s.name.map(|name| name.name),
                None,
            );
        }
        // §6.7.3.3p8: every specifier of an enumeration with a fixed
        // underlying type that gives one, and its definition, give it;
        // none of one without gives it. A specifier inside the type of the
        // one that declared the tag sees it as fixed.
        let previous = self.types.tags[tag];
        let previously_fixed =
            previous.underlying.get().is_some() || self.pending_underlying.contains_key(&tag);
        let mismatch = !fresh
            && !previous.tainted.get()
            && previous.kind == TagKind::Enum
            && if previously_fixed {
                !fixed && define
            } else {
                fixed
            };
        if mismatch {
            self.error(
                SemanticErrorKind::EnumFixedMismatch,
                s.source_vectors,
                s.name.map(|name| name.name),
                None,
            );
        }
        self.note_tag_attributes(tag, s.attributes, define);
        self.note_copy_tag_lists(s.attributes, false);
        self.record_copy_tag(std::ptr::from_ref(s).addr(), tag, s.attributes);
        self.tag_availability(tag, s.name, s.attributes, define);
        self.tag_discard(tag, s.attributes);
        let ty = self.types.intern(TypeKind::Tag(tag));
        self.values.push(ty);
        let fixed_type = fixed || previously_fixed;
        let attributes = (define || (fixed_type && previous.kind == TagKind::Enum))
            .then(|| self.layout_attribute_chain(s.attributes));
        if define && let Some(attributes) = attributes {
            // GCC ignores `packed` on an enumeration whose type is fixed.
            self.types.tags[tag]
                .packed
                .set(attributes.packed && !fixed_type);
            if !fixed_type {
                self.types.tags[tag].alignment.set(attributes.alignment);
            }
            self.enum_storage_order(s.attributes);
            let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
            if fixed_type && !clang {
                // GCC 14 ignores a mode beside a fixed underlying type, as
                // it ignores `packed`, whatever the mode, with a warning.
                self.ignored_enum_mode(s.attributes);
            } else if let Some(mode) = self.enum_mode(s.attributes) {
                if fixed_type {
                    // Clang gives the fixed type the mode's width.
                    self.refuse(UnsupportedAttribute::FixedEnumMode, mode.1);
                } else {
                    _ = self.enum_modes.insert(tag, mode);
                }
            }
        }
        if fixed_type
            && previous.kind == TagKind::Enum
            && let Some(attributes) = attributes
        {
            self.fixed_enum_alignment(tag, attributes.alignment);
        }
        self.inapplicable_transparent_union(TagKind::Enum, s.attributes);
        if define && let Some(list) = s.enumeration_list {
            _ = self.defining.insert(tag, ());
            // Clang reports no use in a marked enumeration's body.
            let level = self.tag_availability_level(tag);
            let marked = level != super::attributes::AvailabilityLevel::None;
            if marked {
                self.work.push(Work::Availability(
                    super::attributes::AvailabilityWork::Leave,
                ));
            }
            self.work.push(Work::EnumMembers(tag, list, 0, None));
            if marked {
                self.work.push(Work::Availability(
                    super::attributes::AvailabilityWork::Enter(level),
                ));
            }
        }
        if define && self.unmodeled_extension(s.attributes) {
            self.types.tags[tag].tainted.set(true);
        }
        if let Some(name) = s.underlying_type {
            // A misplaced type still fixes the enumeration it names, as GCC
            // and Clang take it, so its uses do not fail again; a tag of
            // another kind keeps its own type.
            let apply = !mismatch && previous.kind == TagKind::Enum;
            if apply && previous.underlying.get().is_none() {
                _ = self.pending_underlying.insert(tag, ());
            }
            self.work
                .push(Work::EnumUnderlying(tag, apply, name.source_vectors));
            self.work.push(Work::TypeName(name, false));
        }
    }

    /// GCC ignores `aligned` on an enumeration with a fixed underlying type,
    /// wherever it is written; Clang raises the enumeration's alignment by
    /// it from any declaration, the opaque `enum E : T;` included, for the
    /// rest of the unit.
    /// GNU extension: GCC manual, "Common Type Attributes", `aligned`.
    fn fixed_enum_alignment(&mut self, tag: usize, requested: u32) {
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang {
            return;
        }
        let entry = self.types.tags[tag];
        if requested <= entry.alignment.get() {
            return;
        }
        entry.alignment.set(requested);
        if let Some(layout) = entry.layout.get() {
            entry.layout.set(Some(Layout {
                align: layout.align.max(u64::from(requested)),
                ..layout
            }));
        }
    }

    /// Under GCC's rules, refuses another specifier beside `enum E : T` in a
    /// declaration of it alone, which declares the tag (`extern enum E :
    /// int;`); Clang warns that it ignores the specifier, which bcc does
    /// not reproduce.
    /// C23 (N3220): §6.7.3.3 paragraph 6, p. 110; PDF p. 123.
    pub(super) fn bare_enum_declaration(&mut self, spec: DeclarationSpecifiers<'tu>) {
        let TypeSpecifiers::Enum(s) = spec.type_specifiers else {
            return;
        };
        let mut aligned = false;
        let mut extension = spec.extensions;
        while let Some(item) = extension {
            aligned |= matches!(item.kind, SpecifierExtensionKind::Alignment(_));
            extension = item.next;
        }
        if s.underlying_type.is_some()
            && s.enumeration_list.is_none()
            && self.context.configuration.compiler_identity().rules() != RuleSet::Clang
            && (spec.storage_class.is_some()
                || !spec.type_qualifiers.is_empty()
                || spec.function_specifiers != FunctionSpecifiers::default()
                || aligned)
        {
            self.error(
                SemanticErrorKind::MisplacedEnumUnderlyingType,
                spec.source_vectors,
                s.name.map(|name| name.name),
                None,
            );
        }
    }

    /// Takes the type on top of the stack as the fixed underlying type of
    /// `tag`, when `apply`: its unqualified, non-atomic integer type, which
    /// completes the enumeration, or, for one already fixed, a type that
    /// must be compatible with its own.
    /// C23 (N3220): §6.7.3.3 paragraphs 5 and 7, pp. 109-110; PDF pp.
    /// 122-123.
    pub(super) fn enum_underlying(&mut self, tag: usize, apply: bool, source: SourceVectors) {
        _ = self.pending_underlying.remove(&tag);
        let Some(written) = self.values.pop() else {
            return;
        };
        if !apply {
            return;
        }
        let Some((ty, scalar)) = self.underlying_type(written, source) else {
            if self.types.tags[tag].underlying.get().is_none() {
                self.types.tags[tag].tainted.set(true);
            }
            return;
        };
        let entry = self.types.tags[tag];
        if let Some(previous) = entry.underlying.get() {
            if self.types.composite(previous, ty).is_none() {
                self.error(
                    SemanticErrorKind::EnumUnderlyingMismatch,
                    source,
                    entry.name,
                    None,
                );
            }
            return;
        }
        entry.underlying.set(Some(ty));
        entry.compatible.set(scalar);
        entry.complete.set(true);
        entry
            .layout
            .set(self.types.target.scalar(scalar).map(|layout| Layout {
                align: layout.align.max(u64::from(entry.alignment.get())),
                ..layout
            }));
    }

    /// The underlying type `written` gives, without qualifiers, and its
    /// scalar: an integer type that is neither an enumeration nor
    /// bit-precise. GCC drops `_Atomic`, which Clang refuses. A type that
    /// already failed analysis is refused silently.
    /// C23 (N3220): §6.7.3.3 paragraph 5, p. 109; PDF p. 122.
    fn underlying_type(
        &mut self,
        written: TypeId,
        source: SourceVectors,
    ) -> Option<(TypeId, Scalar)> {
        let mut ty = written.unqualified().with_alignment(0);
        if let TypeKind::Atomic(inner) = self.types.nodes[ty.index]
            && self.context.configuration.compiler_identity().rules() != RuleSet::Clang
        {
            ty = inner.unqualified().with_alignment(0);
        }
        match self.types.nodes[ty.index] {
            | TypeKind::Scalar(scalar) if scalar.integer() => Some((ty, scalar)),
            | TypeKind::Unknown | TypeKind::Unmodeled(_) => None,
            | TypeKind::Tag(id) if self.types.tags[id].tainted.get() => None,
            | _ => {
                self.error(
                    SemanticErrorKind::InvalidEnumUnderlyingType,
                    source,
                    None,
                    None,
                );
                None
            },
        }
    }

    /// Schedules the value of the enumerator at `index` of `list`, whose
    /// previous one had the value `previous`, or completes the enumeration
    /// after the last.
    /// C99: §6.7.2.2 paragraph 3, p. 105; PDF p. 117.
    pub(super) fn enum_member(
        &mut self,
        tag: usize,
        list: ArenaList<'tu, Enumerator<'tu>>,
        index: usize,
        previous: Option<Integer>,
    ) {
        let Some(item) = list.as_slice().get(index) else {
            self.complete_enumeration(tag);
            return;
        };
        self.check_extension_chain(item.attributes);
        self.note_gcc_enumerator(item.name);
        self.work.push(Work::EnumeratorDone(
            tag,
            list,
            index,
            self.semantic_errors,
            index != 0 && previous.is_none() && item.expression.is_none(),
        ));
        if let Some(expression) = item.expression {
            self.work.push(Work::Eval(expression.expression()));
            self.constant_expression(
                expression.expression(),
                super::exceptional_constants::ConstantSite::Enumerator(item.name.name),
            );
        } else if self.fixed_scalar(tag).is_some() {
            // The previous value has the underlying type, whose maximum
            // `increment` refuses to pass; `enumerator_done` reports it.
            self.integers.push(
                previous
                    .and_then(Integer::increment)
                    .or_else(|| (index == 0).then_some(Integer::int(0))),
            );
        } else {
            // The next value is computed exactly; `unfixed_enumerator`
            // refuses one past what a 64-bit type holds.
            self.integers.push(
                previous
                    .and_then(Integer::to_i128)
                    .and_then(|value| value.checked_add(1))
                    .map(|value| Integer {
                        value,
                        bits: 128,
                        signed: true,
                        wide: None,
                    })
                    .or_else(|| (index == 0).then_some(Integer::int(0))),
            );
        }
    }

    /// Whether a value converts to `ty` as to `bool`: `bool` itself, or an
    /// enumeration whose fixed underlying type is `bool`, to which a
    /// conversion has the same semantics (§6.7.3.3p16).
    /// C23 (N3220): §6.3.1.2 paragraph 1, p. 47; PDF p. 60; §6.7.3.3
    /// paragraph 16, p. 111; PDF p. 124.
    pub(super) fn converts_as_bool(&self, ty: TypeId) -> bool {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(scalar) => scalar == Scalar::Bool,
            | TypeKind::Tag(id) => self.fixed_scalar(id) == Some(Scalar::Bool),
            | _ => false,
        }
    }

    /// Whether a pointer or `nullptr` converts to `ty` by its truth, as to
    /// `bool`: also to an enumeration whose fixed underlying type is `bool`
    /// under GCC's rules, which convert to it as to `bool`, where Clang's
    /// take it for an integer type.
    /// C23 (N3220): §6.5.17.2 paragraph 1, pp. 91-92; PDF pp. 104-105; §6.7.3.3
    /// paragraph 16, p. 111; PDF p. 124.
    pub(super) fn takes_pointer_truth(&self, ty: TypeId) -> bool {
        let ty = self.types.non_atomic(ty);
        matches!(self.types.nodes[ty.index], TypeKind::Scalar(Scalar::Bool))
            || (self.context.configuration.compiler_identity().rules() != RuleSet::Clang
                && self.converts_as_bool(ty))
    }

    /// Whether a value converts to `ty` by its truth, as to `bool`: `bool`,
    /// an enumeration whose fixed underlying type is `bool`
    /// ([`Self::converts_as_bool`]), or a GCC `hardbool` type
    /// ([`Self::truth_type`]), answered with one read of the type table.
    /// C23 (N3220): §6.3.1.2 paragraph 1, p. 47; PDF p. 60. GNU extension:
    /// GCC manual, "Common Type Attributes", `hardbool`.
    pub(super) fn converts_by_truth(&self, ty: TypeId) -> bool {
        match self.types.nodes[self.types.non_atomic(ty).index] {
            | TypeKind::Scalar(scalar) => scalar == Scalar::Bool,
            | TypeKind::Tag(id) =>
                self.fixed_scalar(id) == Some(Scalar::Bool)
                    || (self.types.any_hardbool && self.types.tags[id].hardbool.get().is_some()),
            | _ => false,
        }
    }

    /// The scalar of `tag`'s fixed underlying type, if it has a valid one.
    pub(super) fn fixed_scalar(&self, tag: usize) -> Option<Scalar> {
        let entry = self.types.tags[tag];
        (entry.underlying.get().is_some() && !entry.tainted.get()).then(|| entry.compatible.get())
    }

    /// Checks the value of the enumerator at `index`, gives it its type and
    /// declares it.
    /// C99: §6.7.2.2 paragraphs 2-3, p. 105; PDF p. 117.
    /// C23 (N3220): §6.7.3.3 paragraphs 3, 12 and 14, pp. 109-111; PDF pp.
    /// 122-124.
    pub(super) fn enumerator_done(
        &mut self,
        tag: usize,
        list: ArenaList<'tu, Enumerator<'tu>>,
        index: usize,
        errors_before: usize,
        invalid_implicit: bool,
    ) {
        let value = self.integers.pop().flatten();
        let item = list.as_slice()[index];
        let (ty, retained, next) = match self.fixed_scalar(tag) {
            | Some(scalar) => {
                let retained =
                    self.fixed_enumerator(item, scalar, value, index != 0 && !invalid_implicit);
                (self.types.intern(TypeKind::Tag(tag)), retained, retained)
            },
            | None => self.unfixed_enumerator(tag, item, value, errors_before, invalid_implicit),
        };
        if self.context.configuration.debug_info().is_some()
            && let Some(value) = retained.and_then(Integer::to_i128)
        {
            self.enumerators.push(RetainedEnumerator {
                tag,
                name: item.name.name,
                value,
            });
        }
        let binding = if let Some(index) = self.redeclared_enumerator(tag, item, retained) {
            self.hold_redeclared(tag, index, ty);
            None
        } else {
            let before = self.bindings.len();
            self.bind(
                item.name,
                ty,
                BindingKind::Enumerator,
                Linkage::None,
                Duration::None,
                retained,
            );
            let unused = self.attribute_chain_exempts(item.attributes);
            self.note_enumerator(tag, item.name, retained, unused);
            // Only a binding this enumerator made is retyped at completion.
            let binding = self
                .lookup(super::scopes::Namespace::Ordinary, item.name.name)
                .map(|entry| entry.binding)
                .filter(|&binding| binding >= before);
            if let Some(binding) = binding {
                self.enumerator_availability(binding, tag, item.attributes);
            }
            binding
        };
        let scratch = self.scratch;
        self.enum_members
            .entry(tag)
            .or_insert_with(|| ArenaVec::new_in(scratch))
            .push(OpenEnumerator {
                name: item.name.name,
                value: retained.map(enumerator_key),
                binding,
                ty,
            });
        self.work
            .push(Work::EnumMembers(tag, list, index + 1, next));
    }

    /// The value of an enumerator of a fixed enumeration whose underlying
    /// type is `scalar`, converted to that type. A value the type does not
    /// hold is an error: GCC requires the value itself to fit, and Clang its
    /// significant bits, so it takes `-1` for an unsigned type.
    /// C23 (N3220): §6.7.3.3 paragraphs 3 and 16, pp. 109-111; PDF pp.
    /// 122-124.
    fn fixed_enumerator(
        &mut self,
        item: Enumerator<'tu>,
        scalar: Scalar,
        value: Option<Integer>,
        follows_value: bool,
    ) -> Option<Integer> {
        let (bits, signed) = self.types.target.integer(scalar)?;
        let Some(value) = value else {
            // An implicit value after the underlying type's maximum.
            if item.expression.is_none() && follows_value {
                self.error(
                    SemanticErrorKind::EnumeratorUnderlyingRange { implicit: true },
                    item.source_vectors,
                    Some(item.name.name),
                    None,
                );
            }
            return None;
        };
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let (bits, signed) = if scalar == Scalar::Bool {
            (1, false)
        } else {
            (bits, signed)
        };
        if !fits_underlying(value, bits, signed, clang) {
            self.error(
                SemanticErrorKind::EnumeratorUnderlyingRange {
                    implicit: item.expression.is_none(),
                },
                item.source_vectors,
                Some(item.name.name),
                None,
            );
        }
        Some(if scalar == Scalar::Bool {
            Integer::boolean(!value.is_zero())
        } else {
            value.cast(bits, signed)
        })
    }

    /// The type, retained value and value carried to the next enumerator of
    /// an enumerator of an enumeration without a fixed underlying type. Its
    /// type is `int` for a value `int` holds, and otherwise its
    /// expression's type, or for an implicit value the previous
    /// enumerator's type, or the next wider type of its signedness when
    /// that does not hold it; [`Self::complete_enumeration`] gives it the
    /// enumeration's type afterwards.
    /// C99: §6.7.2.2 paragraphs 2-4, p. 105; PDF p. 117 (implementation
    /// defined); C23 (N3220): §6.7.3.3 paragraph 12, pp. 110-111; PDF pp.
    /// 123-124.
    fn unfixed_enumerator(
        &mut self,
        tag: usize,
        item: Enumerator<'tu>,
        mut value: Option<Integer>,
        errors_before: usize,
        invalid_implicit: bool,
    ) -> (TypeId, Option<Integer>, Option<Integer>) {
        // The enum ABI still selects a standard integer type, at most
        // 64 bits, or a GNU `mode(TI)` one of 128. Do not truncate a
        // full-width unsigned value here.
        // C99: implementation-defined §6.7.2.2p4, p. 105; PDF p. 117.
        let fixed_by_target = self.target_fixes_enum(tag);
        let wide_mode = self
            .enum_modes
            .get(&tag)
            .is_some_and(|&(bits, _)| bits == 128);
        if wide_mode && value.is_some_and(|v| v.to_i128().is_none()) {
            // GCC's unsigned 128-bit mode holds it; enumeration ranges here
            // are signed 128-bit, so the value is refused by name.
            self.error(
                SemanticErrorKind::EnumeratorBeyondInt128,
                item.source_vectors,
                Some(item.name.name),
                None,
            );
            self.types.tags[tag].tainted.set(true);
            value = None;
        } else if !fixed_by_target
            && !wide_mode
            && value.is_some_and(|v| {
                v.to_i128()
                    .is_none_or(|n| n < i128::from(i64::MIN) || n > i128::from(u64::MAX))
            })
        {
            self.error(
                SemanticErrorKind::EnumeratorRange,
                item.source_vectors,
                Some(item.name.name),
                None,
            );
            self.types.tags[tag].tainted.set(true);
            value = None;
        }
        if let Some(v) = value
            && !wide_mode
            && v.bits == 128
            && v.to_i128().is_some_and(|n| i32::try_from(n).is_err())
        {
            value = Some(
                v.cast(
                    64,
                    v.to_i128()
                        .is_some_and(|n| n < 0 || (v.signed && n <= i128::from(i64::MAX))),
                ),
            );
        }
        if value.is_none()
            && self.semantic_errors == errors_before
            && !invalid_implicit
            && !item
                .expression
                .is_some_and(|e| self.unanalyzed_constant(e.expression()))
        {
            // An implicit value past the previous one that no
            // 64-bit type holds has no integer type at all.
            self.error(
                if item.expression.is_none() {
                    SemanticErrorKind::EnumeratorRange
                } else {
                    SemanticErrorKind::InvalidConstant
                },
                item.source_vectors,
                Some(item.name.name),
                None,
            );
        }
        // C99 §6.7.2.2p2 requires int values; GCC and Clang accept
        // wider ones, which C23 adopts.
        let wide = value.is_some_and(|v| v.to_i128().is_none_or(|n| i32::try_from(n).is_err()));
        if wide && !self.tainted && !self.types.tags[tag].tainted.get() {
            self.report_extension(
                crate::configuration::Feature::WideEnumerators,
                "enumerator value outside the range of int",
                item.source_vectors,
            );
        }
        if let Some(v) = value
            && !self.types.tags[tag].tainted.get()
        {
            let (low, high) = self
                .enum_ranges
                .get(&tag)
                .copied()
                .unwrap_or((v.value, v.value));
            let (low, high) = (low.min(v.value), high.max(v.value));
            if low < 0 && high > i128::from(i64::MAX) && !fixed_by_target && !wide_mode {
                self.error(
                    SemanticErrorKind::EnumeratorRange,
                    item.name.source_vectors,
                    Some(item.name.name),
                    None,
                );
                self.types.tags[tag].tainted.set(true);
            } else {
                _ = self.enum_ranges.insert(tag, (low, high));
            }
        }
        if value.is_none() {
            self.types.tags[tag].tainted.set(true);
        }
        let opaque = self.types.tags[tag].tainted.get();
        let (ty, retained) = match value {
            | _ if opaque => (self.types.unknown(), None),
            | Some(v) if fixed_by_target =>
                (self.types.scalar(Scalar::Int), Some(v.cast(32, true))),
            | Some(v) if wide => {
                let ty = self.wide_enumerator_type(tag, item, v);
                let retained = match self.integer_type(ty) {
                    | Some((bits, signed)) if bits <= 128 => v.cast(bits, signed),
                    | _ => v,
                };
                (ty, Some(retained))
            },
            | _ => (
                self.types.scalar(Scalar::Int),
                value.map(|v| Integer::int(v.value)),
            ),
        };
        let next = if fixed_by_target { retained } else { value };
        (ty, retained, next)
    }

    /// The type of the enumerator `item`, of the value `value` that `int`
    /// does not hold, while its enumeration is open: its expression's
    /// integer type, a bit-precise one included, or for an implicit value
    /// the previous enumerator's type, else the next wider standard type of
    /// that signedness that holds it. Whatever the type, it holds the
    /// value, which is never truncated: values outside `long long` and
    /// `unsigned long long` are refused before this.
    /// C23 (N3220): §6.7.3.3 paragraph 12, pp. 110-111; PDF pp. 123-124.
    fn wide_enumerator_type(
        &mut self,
        tag: usize,
        item: Enumerator<'tu>,
        value: Integer,
    ) -> TypeId {
        let number = value.to_i128().unwrap_or(0);
        let holds_bits = |bits: u32, signed: bool| {
            let (minimum, maximum) = integer_range(bits.min(128), signed);
            (minimum..=maximum).contains(&number)
        };
        let holds = |types: &super::types::TypeInterner<'tu, 's>, scalar: Scalar| {
            types
                .target
                .integer(scalar)
                .is_some_and(|(bits, signed)| holds_bits(bits, signed))
        };
        let smallest = |types: &mut super::types::TypeInterner<'tu, 's>, signed: bool| {
            let candidates: &[Scalar] = if signed || number < 0 {
                &[Scalar::Long, Scalar::LongLong, Scalar::Int128]
            } else {
                &[
                    Scalar::UnsignedInt,
                    Scalar::UnsignedLong,
                    Scalar::UnsignedLongLong,
                    Scalar::UnsignedInt128,
                ]
            };
            let scalar = candidates
                .iter()
                .copied()
                .find(|&candidate| holds(types, candidate))
                .unwrap_or(Scalar::LongLong);
            types.scalar(scalar)
        };
        let written = match item.expression {
            | Some(expression) => Some(self.expression_info(expression.expression()).ty),
            | None => self
                .enum_members
                .get(&tag)
                .and_then(|members| members.last())
                .map(|member| member.ty),
        };
        let Some(written) = written.map(TypeId::unqualified) else {
            return smallest(&mut self.types, value.signed);
        };
        let (bits, signed) = match self.types.nodes[written.index] {
            | TypeKind::Scalar(scalar) if scalar.integer() && scalar != Scalar::Bool =>
                self.types.target.integer(scalar).unwrap_or((32, true)),
            | TypeKind::BitInt { width, signed } => (width, signed),
            | TypeKind::Tag(id)
                if self.types.tags[id].kind == TagKind::Enum
                    && self.types.hardbool(written).is_none() =>
                self.types
                    .target
                    .integer(self.types.tags[id].compatible.get())
                    .unwrap_or((32, true)),
            | _ => return smallest(&mut self.types, value.signed),
        };
        if holds_bits(bits, signed) {
            return written;
        }
        smallest(&mut self.types, signed)
    }

    /// The binding of the enumeration constant `item` declares again, in a
    /// C23 definition of `tag` again in its scope, when the first
    /// definition declared it with the same value; it is not redefined
    /// (§6.7.3.3p14). Under Clang's rules one with another value is also
    /// left to the definition's comparison, which Clang reports once; GCC
    /// also reports the enumerator, by its declaration.
    fn redeclared_enumerator(
        &mut self,
        tag: usize,
        item: Enumerator<'tu>,
        value: Option<Integer>,
    ) -> Option<usize> {
        let &(first, ..) = self.tag_redefinitions.get(&tag)?;
        let entry = self
            .lookup(super::scopes::Namespace::Ordinary, item.name.name)
            .filter(|entry| entry.scope == self.scope)?;
        let binding = self.bindings[entry.binding];
        if binding.kind != BindingKind::Enumerator
            || self.reachability.enumerator_tags.get(&entry.binding) != Some(&first)
        {
            return None;
        }
        let same = binding.value.map(enumerator_key) == value.map(enumerator_key);
        (same || self.context.configuration.compiler_identity().rules() == RuleSet::Clang)
            .then_some(entry.binding)
    }

    /// While the list of `tag`, a definition again, is open, the constant
    /// `binding` it declared again has `ty`, the type the list gives it, as
    /// in the first definition before that one ended (GCC 14); the first
    /// definition's type comes back when the list ends. Clang finds both
    /// declarations, so a reference to it there is ambiguous
    /// ([`Self::ambiguous_enumerator`]).
    /// C23 (N3220): §6.7.3.3 paragraphs 12 and 14, pp. 110-111; PDF pp.
    /// 123-124.
    fn hold_redeclared(&mut self, tag: usize, binding: usize, ty: TypeId) {
        let original = self.bindings[binding].ty;
        _ = self.redeclared_enumerators.insert(binding, (tag, original));
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang {
            self.bindings[binding].ty = ty;
        }
    }

    /// Under Clang's rules, reports a reference to the enumeration constant
    /// `binding` inside the list of a definition again that declares it
    /// again, which Clang finds ambiguous.
    pub(super) fn ambiguous_enumerator(&mut self, binding: usize, source: SourceVectors) {
        if self.redeclared_enumerators.contains_key(&binding)
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            self.error(
                SemanticErrorKind::AmbiguousEnumerator,
                source,
                Some(self.bindings[binding].name.name),
                None,
            );
        }
    }

    /// Whether the target fixes the enumeration `tag` at `int` (the MSVC
    /// targets), so its enumerators are `int` values: not when the
    /// definition's GNU `mode` gives it another width, as Clang lets it.
    fn target_fixes_enum(&self, tag: usize) -> bool {
        self.types.target.fixed_enum_type.is_some() && !self.enum_modes.contains_key(&tag)
    }

    /// The compatible integer type of an enumeration whose definition has a
    /// GNU `mode` of `bits` bits, over `packed`, `-fshort-enums` and a target
    /// whose enumerations are `int`: under GCC's rules unsigned unless a
    /// value is negative, under Clang's signed, as each compiler takes the
    /// signedness from the range or from `int`. A value the type does not
    /// hold is an error, GCC's "specified mode too small for enumerated
    /// values" (Clang's "enumerator value is not representable").
    /// C99: implementation-defined, §6.7.2.2 paragraph 4, p. 105; PDF p. 117.
    /// GNU extension: GCC manual, "Common Type Attributes", `mode`.
    fn mode_enum_type(
        &mut self,
        bits: u32,
        (low, high): (i128, i128),
        source: SourceVectors,
    ) -> Scalar {
        let signed =
            low < 0 || self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let scalar = match (bits, signed) {
            | (8, true) => Scalar::SignedChar,
            | (8, false) => Scalar::UnsignedChar,
            | (16, true) => Scalar::Short,
            | (16, false) => Scalar::UnsignedShort,
            | (32, true) => Scalar::Int,
            | (32, false) => Scalar::UnsignedInt,
            | (64, true) => self.types.target.intmax_t,
            | (64, false) => self.types.target.uintmax_t,
            | (_, true) => Scalar::Int128,
            | (_, false) => Scalar::UnsignedInt128,
        };
        let (minimum, maximum) = if bits >= 128 {
            if signed {
                (i128::MIN, i128::MAX)
            } else {
                (0, i128::MAX)
            }
        } else if signed {
            (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1)
        } else {
            (0, (1_i128 << bits) - 1)
        };
        if low < minimum || high > maximum {
            self.error(SemanticErrorKind::EnumModeTooSmall, source, None, None);
        }
        scalar
    }

    /// Ends the definition of `tag`: retains its members, gives one without
    /// a fixed underlying type its compatible integer type and, when a value
    /// is outside `int`, gives its enumerators its type; then compares a C23
    /// definition of the tag again in its scope with the first.
    /// C99: §6.7.2.2 paragraph 4, p. 105; PDF p. 117.
    /// C23 (N3220): §6.7.3.3 paragraph 15, p. 111; PDF p. 124; §6.7.3.4
    /// paragraph 1, p. 114; PDF p. 127.
    fn complete_enumeration(&mut self, id: usize) {
        _ = self.defining.remove(&id);
        let range = self.enum_ranges.remove(&id).unwrap_or((0, 0));
        let members = self.enum_members.remove(&id);
        let tag = self.types.tags[id];
        let mut retained = ArenaVec::new_in(self.types.tu);
        for member in members.iter().flatten() {
            if let Some(value) = member.value {
                retained.push((member.name, value));
            }
        }
        tag.enumerators.set(Some(retained.leak()));
        tag.complete.set(true);
        let fixed_by_target = self.target_fixes_enum(id);
        let mode = self.enum_modes.remove(&id);
        if !tag.tainted.get() && tag.underlying.get().is_none() {
            let compatible = match mode {
                | Some((bits, source)) => self.mode_enum_type(bits, range, source),
                | None => compatible_enum_type(range, &self.types.target, tag.packed.get()),
            };
            tag.compatible.set(compatible);
            tag.layout
                .set(self.types.target.scalar(compatible).map(|layout| Layout {
                    align: layout.align.max(u64::from(tag.alignment.get())),
                    ..layout
                }));
            let wide = range.0 < i128::from(i32::MIN) || range.1 > i128::from(i32::MAX);
            if wide && !fixed_by_target {
                self.give_enumerators_their_type(id, tag, members.as_deref().unwrap_or(&[]));
            }
        }
        let mut held = ArenaVec::new_in(self.scratch);
        for (&binding, &(tag, original)) in &self.redeclared_enumerators {
            if tag == id {
                held.push((binding, original));
            }
        }
        for &(binding, original) in &held {
            _ = self.redeclared_enumerators.remove(&binding);
            self.bindings[binding].ty = original;
        }
        if let Some((first, source, earlier)) = self.tag_redefinitions.remove(&id) {
            if self.types.same_definition(first, id) {
                // The specifier that defined it again names the first type,
                // so its declarators declare that type.
                let (again, first) = (
                    self.types.intern(TypeKind::Tag(id)),
                    self.types.intern(TypeKind::Tag(first)),
                );
                if let Some(value) = self
                    .values
                    .iter_mut()
                    .rev()
                    .find(|value| value.index == again.index)
                {
                    value.index = first.index;
                }
            } else {
                self.error(
                    SemanticErrorKind::TagRedefinition,
                    source,
                    tag.name,
                    Some(earlier),
                );
                tag.tainted.set(true);
            }
        }
    }

    /// Gives the enumerators `members` of the completed `tag`, whose values
    /// are not all `int`, the enumeration's type, and their values its
    /// compatible type.
    /// C23 (N3220): §6.7.3.3 paragraph 15, p. 111; PDF p. 124.
    fn give_enumerators_their_type(
        &mut self,
        id: usize,
        tag: &Tag<'tu>,
        members: &[OpenEnumerator],
    ) {
        let ty = self.types.intern(TypeKind::Tag(id));
        let integer = self.types.target.integer(tag.compatible.get());
        for member in members {
            if let Some(binding) = member.binding {
                self.bindings[binding].ty = ty;
                if let (Some(value), Some((bits, signed))) = (self.bindings[binding].value, integer)
                {
                    self.bindings[binding].value = Some(value.cast(bits, signed));
                }
            }
        }
    }
}

/// The least and greatest values of an integer type of `bits` bits, at
/// most 128, that `i128` holds (an unsigned 128-bit type's upper half is
/// not among them).
/// C99: §6.2.6.2 paragraphs 1-2, pp. 38-39; PDF pp. 50-51.
fn integer_range(bits: u32, signed: bool) -> (i128, i128) {
    match (bits, signed) {
        | (0, _) => (0, 0),
        | (128.., true) => (i128::MIN, i128::MAX),
        | (127.., false) => (0, i128::MAX),
        | (_, true) => (-(1_i128 << (bits - 1)), (1_i128 << (bits - 1)) - 1),
        | (_, false) => (0, (1_i128 << bits) - 1),
    }
}

/// Whether `value` is representable in an integer type of `bits` bits, at
/// most 128, and `signed`: GCC's rule; under Clang's (`clang`), a negative
/// value also fits an unsigned type when its significant bits do, as
/// Clang's `isRepresentableIntegerValue` takes it.
/// C23 (N3220): §6.7.3.3 paragraph 3, p. 109; PDF p. 122.
fn fits_underlying(value: Integer, bits: u32, signed: bool, clang: bool) -> bool {
    // A value of more than 128 bits that `i128` does not hold fits nothing.
    if value.wide.is_some() {
        return false;
    }
    let negative = value.value < 0 && (value.signed || value.bits > 128);
    if negative {
        (signed || clang) && (bits >= 128 || value.value >= -(1_i128 << (bits - 1)))
    } else {
        // `value` is the raw pattern of an unsigned value.
        let raw = value.value as u128;
        let maximum = match (signed, bits) {
            | (true, _) => (1_u128 << (bits - 1)) - 1,
            | (false, 128..) => u128::MAX,
            | (false, _) => (1_u128 << bits) - 1,
        };
        raw <= maximum
    }
}

/// The key two enumerators of compatible types compare their values by:
/// the value, or the raw pattern of an unsigned 128-bit one past `i128`.
fn enumerator_key(value: Integer) -> i128 {
    value.to_i128().unwrap_or(value.value)
}

/// An enumerator of an enumeration whose list is open, as declared.
#[derive(Debug, Clone, Copy)]
pub(super) struct OpenEnumerator {
    pub(super) name:    StringCacheId,
    pub(super) value:   Option<i128>,
    /// Its binding, unless it declared the first definition's again.
    pub(super) binding: Option<usize>,
    pub(super) ty:      TypeId,
}
