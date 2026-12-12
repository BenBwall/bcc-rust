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
        let ty = self.types.intern(TypeKind::Tag(tag));
        self.values.push(ty);
        if define {
            let attributes = self.layout_attribute_chain(s.attributes);
            // GCC ignores `packed` on an enumeration whose type is fixed.
            self.types.tags[tag]
                .packed
                .set(attributes.packed && !fixed && !previously_fixed);
            self.types.tags[tag].alignment.set(attributes.alignment);
            self.enum_storage_order(s.attributes);
        }
        self.inapplicable_transparent_union(TagKind::Enum, s.attributes);
        if define && let Some(list) = s.enumeration_list {
            _ = self.defining.insert(tag, ());
            self.work.push(Work::EnumMembers(tag, list, 0, None));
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
            // The next value of a fixed enumeration is checked against its
            // underlying type, so it is computed without wrapping.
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
        } else {
            self.integers.push(
                previous
                    .and_then(|value| Integer { bits: 64, ..value }.increment())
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

    /// The scalar of `tag`'s fixed underlying type, if it has a valid one.
    fn fixed_scalar(&self, tag: usize) -> Option<Scalar> {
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
                let retained = self.fixed_enumerator(tag, item, scalar, value);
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
        let (binding, ty) = if let Some(first) = self.redeclared_enumerator(tag, item, retained) {
            (None, first)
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
            (binding, ty)
        };
        let scratch = self.scratch;
        self.enum_members
            .entry(tag)
            .or_insert_with(|| ArenaVec::new_in(scratch))
            .push(OpenEnumerator {
                name: item.name.name,
                value: retained.and_then(Integer::to_i128),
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
        tag: usize,
        item: Enumerator<'tu>,
        scalar: Scalar,
        value: Option<Integer>,
    ) -> Option<Integer> {
        let (bits, signed) = self.types.target.integer(scalar)?;
        let value = value?;
        // Values are retained as `i128`: an unsigned 128-bit value past it
        // is refused as bcc's other enumerations refuse it.
        let Some(number) = value.to_i128() else {
            self.error(
                SemanticErrorKind::EnumeratorRange,
                item.source_vectors,
                Some(item.name.name),
                None,
            );
            self.types.tags[tag].tainted.set(true);
            return None;
        };
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let (minimum, maximum) = match scalar {
            | Scalar::Bool => (if clang { -1 } else { 0 }, 1),
            | _ if signed || !clang => integer_range(bits, signed),
            | _ => (integer_range(bits, true).0, integer_range(bits, false).1),
        };
        if !(minimum..=maximum).contains(&number) {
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
            Integer::boolean(number != 0)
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
        // 64 bits. Do not truncate a full-width unsigned value here.
        // C99: implementation-defined §6.7.2.2p4, p. 105; PDF p. 117.
        if self.types.target.fixed_enum_type.is_none()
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
            if low < 0 && high > i128::from(i64::MAX) && self.types.target.fixed_enum_type.is_none()
            {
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
            | Some(v) if self.types.target.fixed_enum_type.is_some() =>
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
        let next = if self.types.target.fixed_enum_type.is_some() {
            retained
        } else {
            value
        };
        (ty, retained, next)
    }

    /// The type of the enumerator `item`, of the value `value` that `int`
    /// does not hold, while its enumeration is open: its expression's
    /// integer type, or for an implicit value the previous enumerator's
    /// type, else the next wider standard type of that signedness that
    /// holds it.
    /// C23 (N3220): §6.7.3.3 paragraph 12, pp. 110-111; PDF pp. 123-124.
    fn wide_enumerator_type(
        &mut self,
        tag: usize,
        item: Enumerator<'tu>,
        value: Integer,
    ) -> TypeId {
        let number = value.to_i128().unwrap_or(0);
        let holds = |types: &super::types::TypeInterner<'tu, 's>, scalar: Scalar| {
            types.target.integer(scalar).is_some_and(|(bits, signed)| {
                let (minimum, maximum) = integer_range(bits, signed);
                (minimum..=maximum).contains(&number)
            })
        };
        let written = match item.expression {
            | Some(expression) => Some(self.expression_info(expression.expression()).ty),
            | None => self
                .enum_members
                .get(&tag)
                .and_then(|members| members.last())
                .map(|member| member.ty),
        };
        let fallback = self.types.scalar(match (value.bits, value.signed) {
            | (64, true) => self.types.target.intmax_t,
            | (64, false) => self.types.target.uintmax_t,
            | _ => Scalar::UnsignedInt,
        });
        let Some(written) = written.map(TypeId::unqualified) else {
            return fallback;
        };
        let scalar = match self.types.nodes[written.index] {
            | TypeKind::Scalar(scalar) if scalar.integer() && scalar != Scalar::Bool => scalar,
            | TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Enum =>
                self.types.tags[id].compatible.get(),
            | _ => return fallback,
        };
        if holds(&self.types, scalar) {
            return written;
        }
        let signed = self
            .types
            .target
            .integer(scalar)
            .is_some_and(|(_, signed)| signed);
        let wider: &[Scalar] = if signed {
            &[Scalar::Long, Scalar::LongLong]
        } else {
            &[Scalar::UnsignedLong, Scalar::UnsignedLongLong]
        };
        wider
            .iter()
            .copied()
            .find(|&candidate| holds(&self.types, candidate))
            .map_or(fallback, |candidate| self.types.scalar(candidate))
    }

    /// The type of the enumeration constant `item` declares again, in a C23
    /// definition of `tag` again in its scope, when the first definition
    /// declared it with the same value; it keeps its type and is not
    /// redefined (§6.7.3.3p12 and p14). Under Clang's rules one with another
    /// value is also left to the definition's comparison, which Clang
    /// reports once; GCC also reports the enumerator, by its declaration.
    fn redeclared_enumerator(
        &mut self,
        tag: usize,
        item: Enumerator<'tu>,
        value: Option<Integer>,
    ) -> Option<TypeId> {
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
        let same = binding.value.and_then(Integer::to_i128) == value.and_then(Integer::to_i128);
        (same || self.context.configuration.compiler_identity().rules() == RuleSet::Clang)
            .then_some(binding.ty)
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
        if !tag.tainted.get() && tag.underlying.get().is_none() {
            let compatible = compatible_enum_type(range, &self.types.target, tag.packed.get());
            tag.compatible.set(compatible);
            tag.layout
                .set(self.types.target.scalar(compatible).map(|layout| Layout {
                    align: layout.align.max(u64::from(tag.alignment.get())),
                    ..layout
                }));
            let wide = range.0 < i128::from(i32::MIN) || range.1 > i128::from(i32::MAX);
            if wide && self.types.target.fixed_enum_type.is_none() {
                self.give_enumerators_their_type(id, tag, members.as_deref().unwrap_or(&[]));
            }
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

/// An enumerator of an enumeration whose list is open, as declared.
#[derive(Debug, Clone, Copy)]
pub(super) struct OpenEnumerator {
    pub(super) name:    StringCacheId,
    pub(super) value:   Option<i128>,
    /// Its binding, unless it declared the first definition's again.
    pub(super) binding: Option<usize>,
    pub(super) ty:      TypeId,
}
