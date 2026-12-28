//! Phase-7 semantic types, interning, compatibility and object layout.
//! C99: §6.2.5, pp. 33-37; PDF pp. 45-49; §6.2.7, pp. 40-41;
//! PDF pp. 52-53; §6.7.2-§6.7.6, pp. 99-124; PDF pp. 111-136.
//! Expression constraints and initializer completion use this canonical graph.

use std::cell::Cell;

use rustc_hash::FxBuildHasher;

pub(crate) use crate::target::{
    Layout,
    Scalar,
    TargetLayout,
};
use crate::{
    decimal_float::DecimalFormat,
    translation_phases::parsing::declaration_syntax::TypeQualifiers,
    util::{
        arena_list::ArenaList,
        bump::{
            ArenaMap,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

impl<'tu, 's> TypeInterner<'tu, 's> {
    pub(crate) fn intern(&mut self, kind: TypeKind<'tu>) -> TypeId {
        if let Some(&ty) = self.keys.get(&kind) {
            return ty;
        }
        let ty = TypeId {
            index:      self.nodes.len(),
            qualifiers: TypeQualifiers::empty(),
            alignment:  0,
        };
        let variably_modified = match kind {
            | TypeKind::Array(_, ArrayBound::Variable(_) | ArrayBound::Star) => true,
            // C11 §6.7.6p3: derived types retain variably modified state.
            | TypeKind::Array(next, _) | TypeKind::Pointer(next) | TypeKind::Atomic(next) =>
                self.variably_modified[next.index],
            | TypeKind::Function { result, .. } => self.variably_modified[result.index],
            | _ => false,
        };
        // Whether a function stands at the end of the type's pointers and
        // arrays, decided once from the immediate child, as the calling
        // conventions ask it of every declarator.
        let reaches_function = match kind {
            | TypeKind::Function { .. } => true,
            | TypeKind::Array(next, _) | TypeKind::Pointer(next) =>
                self.reaches_function[next.index],
            | _ => false,
        };
        // C99 §6.2.5p20,22: inherit the immutable tail from the immediate
        // element, so shared array derivations are never rescanned.
        #[cfg(test)]
        self.classification_step();
        let tail = if let TypeKind::Array(element, bound) = kind {
            let element_tail = self.array_tails[element.index];
            ArrayTail {
                incomplete: element_tail.incomplete || bound == ArrayBound::Incomplete,
                alignment: if element.alignment == 0 {
                    element_tail.alignment
                } else {
                    element.alignment
                },
                ..element_tail
            }
        } else {
            ArrayTail {
                index:      ty.index,
                incomplete: false,
                alignment:  0,
            }
        };
        self.array_tails.push(tail);
        self.variably_modified.push(variably_modified);
        self.reaches_function.push(reaches_function);
        self.nodes.push(kind);
        _ = self.keys.insert(kind, ty);
        ty
    }

    /// Retains a distinct bound identity for each evaluated array derivation.
    /// C99: §6.7.5.2p5, p. 117; PDF p. 129.
    pub(crate) fn variable_bound(
        &mut self,
        expression: &'tu crate::translation_phases::parsing::syntax::Expression<'tu>,
    ) -> ArrayBound {
        let index = self.runtime_bounds.len();
        self.runtime_bounds.push(expression);
        ArrayBound::Variable(index)
    }

    /// Compatibility and composite construction use an explicit postorder
    /// stack. C99: §6.2.7p1-4, p. 40; PDF p. 52; §6.7.5.1p2, p.
    /// 115; PDF p. 127; §6.7.5.2p6, p. 117; PDF p. 129; §6.7.5.3p15, pp.
    /// 119-120; PDF pp. 131-132.
    pub(crate) fn composite(&mut self, left: TypeId, right: TypeId) -> Option<TypeId> {
        self.composite_with_alignment(left, right, false)
    }

    /// Whether the definition `redefinition`, written in the scope of the
    /// tag `previous`, declares the same type: their members correspond with
    /// the same, not merely compatible, types. It then names `previous`.
    /// C23 (N3220): §6.7.3.4 paragraph 1, p. 114; PDF p. 127.
    pub(crate) fn same_definition(&mut self, previous: usize, redefinition: usize) -> bool {
        let same = self
            .corresponding_tags(previous, redefinition, Correspondence::Same)
            .is_some();
        if same {
            _ = self.tag_aliases.insert(redefinition, previous);
        }
        same
    }

    /// The tag `tag` names: the first definition of a C23 redefinition.
    fn canonical_tag(&self, tag: usize) -> usize {
        self.tag_aliases.get(&tag).copied().unwrap_or(tag)
    }

    /// Whether the distinct structures or unions `x` and `y` correspond:
    /// both complete and declared with the same tag, with a one-to-one
    /// correspondence of members of compatible types (`Same`: the same
    /// types), the same names, bit-field widths and placed alignments, in
    /// the same order, a flexible array member matched only
    /// by one. The untagged types of corresponding anonymous members are
    /// compared the same way. `Some(true)` when the composite is `y`, whose
    /// member types are each the composite of the pair (`char (*)[n]` beside
    /// `char (*)[]`), else `Some(false)` for `x`; bcc builds no new record
    /// for a composite whose members come from both, and takes `x`, whose
    /// layout is the same.
    /// C23 (N3220): §6.2.7 paragraphs 1 and 3, pp. 43-44; PDF pp. 56-57.
    fn corresponding_tags(
        &mut self,
        left_tag: usize,
        right_tag: usize,
        mode: Correspondence,
    ) -> Option<bool> {
        // One top-level comparison remembers each pair it decided, so a
        // pair reached by many paths is compared once. A result decided
        // while an enclosing pair was assumed to correspond holds for the
        // rest of this comparison: had that pair failed, so would the
        // top-level one, whose memo is then dropped with it.
        let top = self.tag_pairs.is_empty();
        if top {
            self.tag_results.clear();
        } else if let Some(&result) = self.tag_results.get(&(left_tag, right_tag, mode)) {
            return result;
        }
        let result = self.compare_tags(left_tag, right_tag, mode);
        if !top {
            _ = self.tag_results.insert((left_tag, right_tag, mode), result);
        }
        result
    }

    /// [`Self::corresponding_tags`] without the memo.
    fn compare_tags(
        &mut self,
        left_tag: usize,
        right_tag: usize,
        mode: Correspondence,
    ) -> Option<bool> {
        let (a, b) = (self.tags[left_tag], self.tags[right_tag]);
        if a.kind == TagKind::Enum && b.kind == TagKind::Enum {
            return self.corresponding_enumerations(a, b, mode);
        }
        if a.kind != b.kind
            || a.kind == TagKind::Enum
            || b.kind == TagKind::Enum
            // Two untagged types are distinct, except as types within two
            // corresponding records, which Clang compares member by member.
            || (mode == Correspondence::Compatible
                && a.name.is_none()
                && (self.gcc_tag_rules || self.tag_pairs.is_empty()))
            || a.name != b.name
            || !a.complete.get()
            || !b.complete.get()
            || a.tainted.get()
            || b.tainted.get()
            || !Self::same_representation(a, b)
        {
            return None;
        }
        if self
            .tag_pairs
            .iter()
            .any(|&pair| pair == (left_tag, right_tag) || pair == (right_tag, left_tag))
        {
            return Some(false);
        }
        let (left, right) = (a.members.get(), b.members.get());
        if left.len() != right.len() {
            return None;
        }
        self.tag_pairs.push((left_tag, right_tag));
        let constant = a.layout.get().is_some() && b.layout.get().is_some();
        let mut first = true;
        let mut second = true;
        let mut corresponds = true;
        for (m, n) in left.iter().zip(right) {
            corresponds = !m.invalid
                && !n.invalid
                && m.name.map(|name| name.name) == n.name.map(|name| name.name)
                && m.width == n.width
                && m.anonymous == n.anonymous
                // GCC compares the alignment each member was placed at, not
                // the requests that gave it, so a redundant `packed` or
                // `aligned` changes nothing.
                && m.placed_alignment == n.placed_alignment
                // A record with a member of variable size (GNU) places its
                // members from run-time bases, so it has no offsets to
                // compare: every input its placement reads must match.
                && (if constant {
                    m.offset == n.offset && m.bit_offset == n.bit_offset
                } else {
                    Self::placement_inputs(a, m) == Self::placement_inputs(b, n)
                })
                && !self.flexible_against_fixed(m.ty, n.ty)
                && match (self.nodes[m.ty.index], self.nodes[n.ty.index]) {
                    // C23 §6.2.7p1 compares an anonymous member's untagged
                    // type member by member; Clang also compares a named
                    // member's, where GCC takes two untagged types as
                    // distinct.
                    | (TypeKind::Tag(inner_left), TypeKind::Tag(inner_right))
                        if m.anonymous
                            || (!self.gcc_tag_rules && self.tags[inner_left].name.is_none()) =>
                        m.ty.qualifiers == n.ty.qualifiers
                            && (self.canonical_tag(inner_left) == self.canonical_tag(inner_right)
                                || self
                                    .corresponding_tags(
                                        inner_left,
                                        inner_right,
                                        if mode == Correspondence::Same {
                                            Correspondence::Same
                                        } else {
                                            Correspondence::Untagged
                                        },
                                    )
                                    .is_some()),
                    | _ if mode == Correspondence::Same => self.same_type(m.ty, n.ty),
                    | _ => match self.composite(m.ty, n.ty) {
                        | Some(composite) => {
                            first &= composite == m.ty;
                            second &= composite == n.ty;
                            true
                        },
                        | None => false,
                    },
                };
            if !corresponds {
                break;
            }
        }
        _ = self.tag_pairs.pop();
        corresponds.then_some(second && !first)
    }

    /// Whether the distinct enumerations `a` and `b` correspond: both
    /// declared with the same tag, with the same compatible integer type,
    /// both with compatible fixed underlying types (`Same`: the same) or
    /// both without, and the same members with the same values, in any
    /// order. An enumeration with a fixed underlying type that is declared
    /// but not defined (`enum E : int;`) has no members to compare: two such
    /// correspond, as GCC 14 and Clang 23 take them; one beside a defined
    /// one corresponds under Clang's rules and not under GCC's. GCC 14 also
    /// takes an enumeration without a fixed underlying type for compatible
    /// with a fixed one of its compatible type, against §6.2.7p1.
    /// `Some(false)`: the composite is `a`.
    /// C23 (N3220): §6.2.7 paragraph 1, pp. 43-44; PDF pp. 56-57; §6.7.3.4
    /// paragraph 1, p. 114; PDF p. 127.
    fn corresponding_enumerations(
        &mut self,
        a: &Tag<'tu>,
        b: &Tag<'tu>,
        mode: Correspondence,
    ) -> Option<bool> {
        if a.name.is_none()
            || a.name != b.name
            || a.tainted.get()
            || b.tainted.get()
            || a.compatible.get() != b.compatible.get()
        {
            return None;
        }
        let both_fixed = a.underlying.get().is_some() && b.underlying.get().is_some();
        let members = match (a.enumerators.get(), b.enumerators.get()) {
            | (Some(left), Some(right)) =>
                left.len() == right.len() && left.iter().all(|member| right.contains(member)),
            | (None, None) => both_fixed,
            | _ => both_fixed && !self.gcc_tag_rules,
        };
        if !members {
            return None;
        }
        match (a.underlying.get(), b.underlying.get()) {
            | (None, None) => Some(false),
            | (Some(p), Some(q)) if mode == Correspondence::Same =>
                self.same_type(p, q).then_some(false),
            | (Some(p), Some(q)) => self.composite(p, q).map(|_| false),
            | _ => None,
        }
    }

    /// What places `member` of the record `tag` besides its type, width and
    /// placed alignment when the record has no constant layout (GNU). An
    /// ordinary member is placed at its placed alignment, which its type's
    /// and its own alignment, packing and `#pragma pack` decide. A
    /// bit-field also reads its packing, which lets it straddle a unit, its
    /// own alignment request as `#pragma pack` caps it, which rounds its
    /// start up beyond its placed alignment, and its type's alignment from
    /// a typedef (`place_variable_member` in `declarations.rs`).
    /// GNU extension: GCC manual, "Variable Length"; GCC's `stor-layout.cc`.
    fn placement_inputs(tag: &Tag<'_>, member: &Member) -> Option<(bool, u32, u32)> {
        _ = member.width?;
        let pack = tag.max_member_alignment.get();
        let requested = if pack == 0 {
            member.explicit_alignment
        } else {
            member.explicit_alignment.min(pack)
        };
        Some((
            member.packed || tag.packed.get(),
            requested,
            member.ty.alignment,
        ))
    }

    /// Whether the records `a` and `b` are represented alike: the same size
    /// and alignment, from whatever `#pragma pack` or attribute gave them,
    /// the same byte order (`scalar_storage_order`), bit-field layout
    /// (`ms_struct`, `gcc_struct`) and `transparent_union`. Members are
    /// compared offset by offset beside this. GCC 14 compares only the
    /// members, so it also takes a twin of another record alignment, or one
    /// whose packed bit-fields give it another size, for compatible; bcc
    /// refuses those rather than read one through the other's layout.
    fn same_representation(a: &Tag<'_>, b: &Tag<'_>) -> bool {
        // A record with a member of variable size (GNU) has no constant
        // layout to compare; its alignment must match, and its members'
        // placed alignments are compared beside this, whatever packing
        // gave them.
        let alignment = |tag: &Tag<'_>| {
            tag.layout
                .get()
                .map(|layout| layout.align)
                .or_else(|| tag.variable.get().map(|variable| variable.align))
        };
        (match (a.layout.get(), b.layout.get()) {
            | (Some(left), Some(right)) => left == right,
            | _ => alignment(a) == alignment(b),
        }) && a.reverse_storage.get() == b.reverse_storage.get()
            && a.microsoft_layout.get() == b.microsoft_layout.get()
            && a.transparent.get() == b.transparent.get()
    }

    /// Whether one of `left` and `right` is an array of unknown size, as a
    /// flexible array member is, or GNU's array of length zero, and the
    /// other an array of a nonzero constant size, which GCC does not match
    /// with it; an array of variable length matches either.
    fn flexible_against_fixed(&self, left: TypeId, right: TypeId) -> bool {
        let bound = |ty: TypeId| match self.nodes[ty.index] {
            | TypeKind::Array(_, ArrayBound::Incomplete | ArrayBound::Constant(0)) => Some(true),
            | TypeKind::Array(_, ArrayBound::Constant(_)) => Some(false),
            | _ => None,
        };
        matches!(
            (bound(left), bound(right)),
            (Some(true), Some(false)) | (Some(false), Some(true))
        )
    }

    /// Whether `left` and `right` are the same type, a C23 redefinition of
    /// a tag naming its first definition and two untagged records with the
    /// same members being the same, as C23 requires of a redefinition's
    /// members. Variable lengths are never the same.
    /// C23 (N3220): §6.7.3.4 paragraph 1, p. 114; PDF p. 127.
    fn same_type(&mut self, left: TypeId, right: TypeId) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push((left, right));
        while let Some((a, b)) = work.pop() {
            if a == b {
                continue;
            }
            if a.qualifiers != b.qualifiers || a.alignment != b.alignment {
                return false;
            }
            match (self.nodes[a.index], self.nodes[b.index]) {
                | (TypeKind::Tag(x), TypeKind::Tag(y)) =>
                    if self.canonical_tag(x) != self.canonical_tag(y)
                        && !(!self.gcc_tag_rules
                            && self.tags[x].name.is_none()
                            && self
                                .corresponding_tags(x, y, Correspondence::Same)
                                .is_some())
                    {
                        return false;
                    },
                | (TypeKind::Pointer(x), TypeKind::Pointer(y))
                | (TypeKind::Atomic(x), TypeKind::Atomic(y)) => work.push((x, y)),
                // GNU: an array of length zero is the same as one of unknown
                // size, as GCC lets a redefinition write either.
                | (TypeKind::Array(x, n), TypeKind::Array(y, m))
                    if (n == m && !matches!(n, ArrayBound::Variable(_) | ArrayBound::Star))
                        || matches!(
                            (n, m),
                            (ArrayBound::Incomplete, ArrayBound::Constant(0))
                                | (ArrayBound::Constant(0), ArrayBound::Incomplete)
                        ) =>
                    work.push((x, y)),
                | (
                    TypeKind::Function {
                        result: x,
                        parameters: p,
                        prototype: pp,
                        variadic: pv,
                        abi: pa,
                    },
                    TypeKind::Function {
                        result: y,
                        parameters: q,
                        prototype: qp,
                        variadic: qv,
                        abi: qa,
                    },
                ) if pp == qp
                    && pv == qv
                    && p.len() == q.len()
                    && pa.identity() == qa.identity() =>
                {
                    work.push((x, y));
                    work.extend(p.iter().copied().zip(q.iter().copied()));
                },
                | _ => return false,
            }
        }
        true
    }

    /// Whether `union` is a `transparent_union` with a member of a type
    /// compatible with `ty`. As a function's parameter it then matches `ty`,
    /// and the composite keeps the union: glibc declares `getsockname` this
    /// way, and programs convert it to a pointer taking `struct sockaddr *`.
    /// GNU extension: GCC manual, "Common Type Attributes"; GCC c-typeck.cc,
    /// `type_lists_compatible_p`; Clang `mergeTransparentUnionType`.
    fn transparent_union_holds(&mut self, union: TypeId, ty: TypeId) -> bool {
        let TypeKind::Tag(id) = self.nodes[union.index] else {
            return false;
        };
        if !self.tags[id].transparent.get() {
            return false;
        }
        self.tags[id].members.get().iter().any(|member| {
            !member.invalid
                && member.width.is_none()
                && self.composite(member.ty.unqualified(), ty).is_some()
        })
    }

    /// A later object declaration supplies its typedef-derived alignment;
    /// explicit object alignment is inherited separately by declaration typing.
    /// C99: §6.2.7p4, p. 40; PDF p. 52 (visible composite declarations).
    pub(crate) fn object_composite(&mut self, left: TypeId, right: TypeId) -> Option<TypeId> {
        self.composite_with_alignment(left, right, true)
    }

    #[expect(
        clippy::many_single_char_names,
        reason = "Paired type derivations use conventional left/right algebra names."
    )]
    fn composite_with_alignment(
        &mut self,
        left: TypeId,
        right: TypeId,
        latest: bool,
    ) -> Option<TypeId> {
        enum Work<'a> {
            Pair(TypeId, TypeId),
            Alignment(u32),
            Pointer(TypeQualifiers),
            Array(ArrayBound, TypeQualifiers),
            Function(&'a [TypeId], bool, bool, FunctionAbi, TypeQualifiers),
            Atomic(TypeQualifiers),
        }
        let mut work = ArenaVec::new_in(self.scratch);
        let mut values = ArenaVec::new_in(self.scratch);
        work.push(Work::Pair(left, right));
        while let Some(item) = work.pop() {
            match item {
                | Work::Pair(a, b) => {
                    // GCC aligned changes layout, not C type compatibility.
                    work.push(Work::Alignment(if latest {
                        b.alignment
                    } else {
                        a.alignment.max(b.alignment)
                    }));
                    let (a, b) = (a.with_alignment(0), b.with_alignment(0));
                    if a == b {
                        values.push(a);
                        continue;
                    }
                    let (ak, bk) = (self.nodes[a.index], self.nodes[b.index]);
                    if matches!(ak, TypeKind::Unknown | TypeKind::Unmodeled(_))
                        || matches!(ak, TypeKind::Tag(id) if self.tags[id].tainted.get())
                    {
                        values.push(b);
                        continue;
                    }
                    if matches!(bk, TypeKind::Unknown | TypeKind::Unmodeled(_))
                        || matches!(bk, TypeKind::Tag(id) if self.tags[id].tainted.get())
                    {
                        values.push(a);
                        continue;
                    }
                    if a.qualifiers != b.qualifiers {
                        return None;
                    }
                    match (ak, bk) {
                        | (
                            TypeKind::Vector {
                                element: x,
                                count: n,
                                ..
                            },
                            TypeKind::Vector {
                                element: y,
                                count: m,
                                ..
                            },
                        ) if x == y && n == m => {
                            values.push(a);
                        },
                        | (TypeKind::Tag(id), TypeKind::Scalar(scalar))
                        | (TypeKind::Scalar(scalar), TypeKind::Tag(id))
                            if self.tags[id].kind == TagKind::Enum
                                && self.tags[id].compatible.get() == scalar =>
                        {
                            values.push(if matches!(ak, TypeKind::Tag(_)) { a } else { b });
                        },
                        | (TypeKind::Tag(x), TypeKind::Tag(y))
                            if self.canonical_tag(x) == self.canonical_tag(y) =>
                        {
                            values.push(a);
                        },
                        | (TypeKind::Tag(x), TypeKind::Tag(y))
                            if self.tag_compatibility
                                && let Some(second) =
                                    self.corresponding_tags(x, y, Correspondence::Compatible) =>
                        {
                            values.push(if second { b } else { a });
                        },
                        | (TypeKind::Pointer(x), TypeKind::Pointer(y)) => {
                            work.push(Work::Pointer(a.qualifiers));
                            work.push(Work::Pair(x, y));
                        },
                        | (TypeKind::Atomic(x), TypeKind::Atomic(y)) => {
                            work.push(Work::Atomic(a.qualifiers));
                            work.push(Work::Pair(x, y));
                        },
                        | (TypeKind::Array(x, ab), TypeKind::Array(y, bb)) => {
                            if matches!((ab,bb), (ArrayBound::Constant(n),ArrayBound::Constant(m)) if n != m)
                            {
                                return None;
                            }
                            // C99 §6.2.7p3: a known constant size, else a
                            // variable length.
                            let bound = match (ab, bb) {
                                | (ArrayBound::Constant(_), _) => ab,
                                | (_, ArrayBound::Constant(_)) => bb,
                                | (ArrayBound::Variable(_), _) => ab,
                                | _ => bb,
                            };
                            work.push(Work::Array(bound, a.qualifiers));
                            work.push(Work::Pair(x, y));
                        },
                        | (
                            TypeKind::Function {
                                result: x,
                                parameters: ap,
                                prototype: aproto,
                                variadic: av,
                                abi: aabi,
                            },
                            TypeKind::Function {
                                result: y,
                                parameters: bp,
                                prototype: bproto,
                                variadic: bv,
                                abi: babi,
                            },
                        ) => {
                            // Two conventions, or two `regparm` counts,
                            // make incompatible function types, as in Clang
                            // and GCC (`FunctionAbi`).
                            if aabi.identity() != babi.identity() {
                                return None;
                            }
                            if aproto && bproto && (ap.len() != bp.len() || av != bv) {
                                return None;
                            }
                            let params = if aproto || (!bproto && !ap.is_empty()) {
                                ap
                            } else {
                                bp
                            };
                            let old_params = if aproto { bp } else { ap };
                            if aproto != bproto
                                && !old_params.is_empty()
                                && params.len() != old_params.len()
                            {
                                return None;
                            }
                            if aproto != bproto
                                && (av || bv || params.iter().any(|p| !self.promotion_stable(*p)))
                            {
                                return None;
                            }
                            work.push(Work::Function(
                                params,
                                aproto || bproto,
                                av || bv,
                                aabi,
                                a.qualifiers,
                            ));
                            if (aproto && bproto) || (aproto != bproto && !old_params.is_empty()) {
                                for (&a, &b) in ap.iter().zip(bp).rev() {
                                    let (a, b) = (a.unqualified(), b.unqualified());
                                    if self.transparent_union_holds(a, b) {
                                        work.push(Work::Pair(a, a));
                                    } else if self.transparent_union_holds(b, a) {
                                        work.push(Work::Pair(b, b));
                                    } else {
                                        work.push(Work::Pair(a, b));
                                    }
                                }
                            } else {
                                for &p in params.iter().rev() {
                                    work.push(Work::Pair(p, p));
                                }
                            }
                            work.push(Work::Pair(x, y));
                        },
                        | _ => return None,
                    }
                },
                | Work::Alignment(alignment) => {
                    let ty = values.pop()?;
                    values.push(ty.with_alignment(alignment));
                },
                | Work::Pointer(q) => {
                    let x = values.pop()?;
                    values.push(self.intern(TypeKind::Pointer(x)).qualified(q));
                },
                | Work::Atomic(q) => {
                    let x = values.pop()?;
                    values.push(self.intern(TypeKind::Atomic(x)).qualified(q));
                },
                | Work::Array(b, q) => {
                    let x = values.pop()?;
                    values.push(self.intern(TypeKind::Array(x, b)).qualified(q));
                },
                | Work::Function(p, prototype, variadic, abi, q) => {
                    let start = values.len().checked_sub(p.len() + 1)?;
                    let result = values[start];
                    let parameters = self.tu.alloc_slice_copy(&values[start + 1..]);
                    values.truncate(start);
                    values.push(
                        self.intern(TypeKind::Function {
                            result,
                            parameters,
                            prototype,
                            variadic,
                            abi,
                        })
                        .qualified(q),
                    );
                },
            }
        }
        values.pop()
    }

    /// C99: §6.5.3.4p2-4, p. 80; PDF p. 92.
    pub(crate) fn layout(&self, ty: TypeId) -> Option<Layout> {
        layout(&self.nodes, &self.tags, &self.target, ty, false)
    }

    /// Canonical alignment for Microsoft record placement before storage
    /// overrides. C99: §6.7.2.1p12, p. 103; PDF p. 115.
    pub(crate) fn natural_alignment(&self, ty: TypeId) -> Option<u64> {
        layout(&self.nodes, &self.tags, &self.target, ty, true).map(|layout| layout.align)
    }

    /// Array alignment depends on the element, regardless of its extent.
    /// C11: §6.5.3.4p3, p. 90; PDF p. 108 (an extension in C99).
    pub(crate) fn alignment(&self, ty: TypeId) -> Option<u64> {
        let tail = self.array_tails[ty.index];
        let ty = TypeId {
            index: tail.index,
            alignment: if ty.alignment == 0 {
                tail.alignment
            } else {
                ty.alignment
            },
            ..ty
        };
        self.layout(ty)
            .map(|layout| layout.align)
            .or_else(|| variable_alignment(&self.nodes, &self.tags, ty))
    }

    /// The greatest power of two the size of `ty`, of variable size, is
    /// known to be a multiple of: an array's is its constant element size's,
    /// and a record's its own alignment, to which GCC rounds its size. The
    /// alignment `aligned` or `_Alignas` gives a member or typedef does not
    /// round the size (GCC's `stor-layout.cc`), so the end of such a member
    /// is aligned only so far.
    /// GNU extension: GCC manual, "Variable Length".
    /// C99: §6.5.3.4p2-3, p. 80; PDF p. 92 (an array's size).
    pub(crate) fn size_multiple(&self, ty: TypeId) -> u64 {
        let constant = |size: u64| 1_u64.checked_shl(size.trailing_zeros()).unwrap_or(u64::MAX);
        match self.nodes[ty.index] {
            | TypeKind::Array(element, _) => self.layout(element).map_or_else(
                || self.size_multiple(element),
                |layout| constant(layout.size),
            ),
            | TypeKind::Tag(id) => self.tags[id]
                .variable
                .get()
                .map_or(1, |record| record.align),
            | _ => self.layout(ty).map_or(1, |layout| constant(layout.size)),
        }
    }

    /// Remove top-level qualification, including qualification carried by
    /// array elements, without changing pointed-to types or atomic identity.
    /// C99: §6.7.3p8, p. 109; PDF p. 121.
    /// C23: §6.7.3.6p5, p. 118; PDF p. 131 (`typeof_unqual` caller).
    pub(crate) fn unqualified_array(&mut self, mut ty: TypeId) -> TypeId {
        let mut bounds = ArenaVec::new_in(self.scratch);
        while let TypeKind::Array(element, bound) = self.nodes[ty.index] {
            bounds.push((bound, ty.alignment));
            ty = element;
        }
        ty = ty.unqualified();
        while let Some((bound, alignment)) = bounds.pop() {
            ty = self
                .intern(TypeKind::Array(ty, bound))
                .with_alignment(alignment);
        }
        ty
    }

    /// Adds `const` to an object type, to an array's elements for an array,
    /// as a `constexpr` object's type receives it.
    /// C23 (N3220): §6.7.2 paragraph 16, p. 100; PDF p. 113; §6.7.4.1
    /// paragraph 10, p. 121; PDF p. 134.
    pub(crate) fn const_object(&mut self, ty: TypeId) -> TypeId {
        self.qualified_object(ty, TypeQualifiers::CONST)
    }

    /// Adds `qualifiers` to an object type, to an array's elements for an
    /// array.
    /// C99: §6.7.3 paragraph 8, p. 109; PDF p. 121.
    pub(crate) fn qualified_object(&mut self, mut ty: TypeId, added: TypeQualifiers) -> TypeId {
        let mut bounds = ArenaVec::new_in(self.scratch);
        while let TypeKind::Array(element, bound) = self.nodes[ty.index] {
            bounds.push((bound, ty.alignment, ty.qualifiers));
            ty = element;
        }
        ty = ty.qualified(added);
        while let Some((bound, alignment, qualifiers)) = bounds.pop() {
            ty = self
                .intern(TypeKind::Array(ty, bound))
                .with_alignment(alignment)
                .qualified(qualifiers);
        }
        ty
    }

    /// The qualifiers of an object type, counting those of an array's
    /// elements as the array's own. C99 qualifies only the elements; C23
    /// qualifies both, and Clang applies that in every mode to pointer
    /// assignment.
    /// C99: §6.7.3 paragraph 8, p. 109; PDF p. 121.
    /// C23: §6.7.4.1 paragraph 10, p. 121; PDF p. 134.
    pub(crate) fn object_qualifiers(&self, mut ty: TypeId) -> TypeQualifiers {
        let mut qualifiers = ty.qualifiers;
        while let TypeKind::Array(element, _) = self.nodes[ty.index] {
            ty = element;
            qualifiers |= ty.qualifiers;
        }
        qualifiers
    }

    /// The representations of `ty` if it is a GCC `hardbool` type, atomic
    /// or not.
    /// GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
    pub(crate) fn hardbool(&self, ty: TypeId) -> Option<Hardbool> {
        if !self.any_hardbool {
            return None;
        }
        hardbool_of(&self.nodes, &self.tags, ty)
    }

    /// Removes atomicity as required by lvalue value conversion.
    /// C11: §6.3.2.1 paragraph 2, p. 54; PDF p. 72.
    pub(crate) fn non_atomic(&self, ty: TypeId) -> TypeId {
        match self.nodes[ty.index] {
            | TypeKind::Atomic(value) => value.qualified(ty.qualifiers),
            | _ => ty,
        }
    }

    pub(crate) fn new(tu: &'tu Bump, scratch: &'s Bump, target: &TargetLayout) -> Self {
        let mut result = Self {
            #[cfg(test)]
            steps: Cell::new(0),
            nodes: ArenaVec::new_in(tu),
            runtime_bounds: ArenaVec::new_in(tu),
            tags: ArenaVec::new_in(tu),
            keys: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            variably_modified: ArenaVec::new_in(scratch),
            reaches_function: ArenaVec::new_in(scratch),
            array_tails: ArenaVec::new_in(scratch),
            target: *target,
            tu,
            scratch,
            tag_compatibility: false,
            tag_pairs: ArenaVec::new_in(scratch),
            tag_aliases: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            tag_results: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            gcc_tag_rules: false,
            any_hardbool: false,
        };
        _ = result.intern(TypeKind::Unknown);
        result
    }

    pub(crate) fn finish(self) -> Types<'tu> {
        Types {
            variably_modified: self.tu.alloc_slice_copy(&self.variably_modified),
            nodes:             self.nodes.leak(),
            tags:              self.tags.leak(),
            target:            self.target,
            any_hardbool:      self.any_hardbool,
        }
    }

    pub(crate) fn scalar(&mut self, scalar: Scalar) -> TypeId {
        self.intern(TypeKind::Scalar(scalar))
    }

    pub(crate) fn unmodeled_type(&self, ty: TypeId) -> Option<UnmodeledType> {
        unmodeled_type(&self.nodes, &self.tags, ty)
    }

    /// GNU extension: a record with a variably modified member is itself
    /// variably modified (GCC's `C_TYPE_VARIABLE_SIZE`), so the declarations,
    /// jumps and initializers that may not involve a VLA cannot involve it.
    /// Types derived from it afterwards inherit the state.
    pub(crate) fn mark_variably_modified(&mut self, ty: TypeId) {
        self.variably_modified[ty.index] = true;
    }

    pub(crate) fn unmodeled(&mut self, reason: UnmodeledType) -> TypeId {
        self.intern(TypeKind::Unmodeled(reason))
    }

    /// Carry the concrete unsupported construct through dependent expressions.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23 (diagnostic identification).
    pub(crate) fn recovery_type(&mut self, operands: &[TypeId]) -> TypeId {
        match operands.iter().find_map(|&ty| self.unmodeled_type(ty)) {
            | Some(reason) => self.unmodeled(reason),
            | None => self.unknown(),
        }
    }

    pub(crate) fn unknown(&self) -> TypeId {
        self.keys[&TypeKind::Unknown]
    }

    /// A variable or `[*]` array derivation reached through arrays, pointers
    /// atomic wrappers or function results; constant time for shared typedef
    /// graphs. C99: §6.7.5p3, pp. 114-115; PDF pp. 126-127; §6.7.5.2p2, p. 116;
    /// PDF
    /// p. 128. C11: §6.7.6p3, p. 129; PDF p. 147.
    pub(crate) fn variably_modified(&self, ty: TypeId) -> bool {
        self.variably_modified[ty.index]
    }

    /// Whether `ty` is a function type, or pointers and arrays lead to one.
    pub(crate) fn reaches_function(&self, ty: TypeId) -> bool {
        self.reaches_function[ty.index]
    }

    /// Unmodeled extension layout suppresses dependent constraints.
    /// C99: array derivations §6.2.5p20, pp. 35-36; PDF pp. 47-48.
    pub(crate) fn unanalyzed(&self, ty: TypeId) -> bool {
        #[cfg(test)]
        self.classification_step();
        match self.nodes[self.array_tails[ty.index].index] {
            | TypeKind::Unknown | TypeKind::Unmodeled(_) => true,
            | TypeKind::Tag(id) => self.tags[id].tainted.get(),
            | _ => false,
        }
    }

    /// Array bounds are immutable, but a terminal tag can complete later.
    /// C99: §6.2.5p22, p. 36; PDF p. 48; §6.7.5.2p1, p. 116; PDF p. 128.
    pub(crate) fn complete_object(&self, ty: TypeId) -> bool {
        #[cfg(test)]
        self.classification_step();
        let tail = self.array_tails[ty.index];
        !tail.incomplete
            && match self.nodes[tail.index] {
                | TypeKind::Tag(id) => self.tags[id].complete.get(),
                | TypeKind::Scalar(Scalar::Void)
                | TypeKind::Function { .. }
                | TypeKind::Unknown
                | TypeKind::Unmodeled(_) => false,
                | _ => true,
            }
    }

    #[cfg(test)]
    pub(super) fn classification_step(&self) {
        self.steps.set(self.steps.get() + 1);
    }

    /// C99: §6.7.5.3p15, pp. 119-120; PDF pp. 131-132.
    fn promotion_stable(&self, ty: TypeId) -> bool {
        !matches!(
            self.nodes[ty.index],
            TypeKind::Scalar(
                Scalar::Bool
                    | Scalar::Char
                    | Scalar::SignedChar
                    | Scalar::UnsignedChar
                    | Scalar::Short
                    | Scalar::UnsignedShort
                    | Scalar::Float
            )
        )
    }
}

/// Working hash-cons table; only its immutable graph escapes into `'tu`.
pub(crate) struct TypeInterner<'tu, 's> {
    /// Type nodes examined by completeness and recovery queries in tests.
    #[cfg(test)]
    pub(super) steps: Cell<usize>,
    pub(super) runtime_bounds:
        ArenaVec<'tu, &'tu crate::translation_phases::parsing::syntax::Expression<'tu>>,
    pub(crate) nodes: ArenaVec<'tu, TypeKind<'tu>>,
    pub(crate) tags: ArenaVec<'tu, &'tu Tag<'tu>>,
    keys: ArenaMap<'s, TypeKind<'tu>, TypeId>,
    /// Variably modified nodes, decided once from immediate children.
    variably_modified: ArenaVec<'s, bool>,
    /// Nodes a function ends through pointers and arrays, decided once from
    /// immediate children ([`Self::reaches_function`]).
    reaches_function: ArenaVec<'s, bool>,
    array_tails: ArenaVec<'s, ArrayTail>,
    pub(crate) target: TargetLayout,
    pub(crate) tu: &'tu Bump,
    scratch: &'s Bump,
    /// C23's rule that two complete structures or unions declared with the
    /// same tag are compatible when their members correspond.
    pub(crate) tag_compatibility: bool,
    /// The pairs of tags whose compatibility is being decided, assumed
    /// compatible while their members are compared, so a member pointing
    /// back at its own record ends the comparison.
    tag_pairs: ArenaVec<'s, (usize, usize)>,
    /// C23: a structure or union defined again in its scope with the same
    /// content, mapped to the first definition, whose type it is.
    tag_aliases: ArenaMap<'s, usize, usize>,
    /// The pairs one top-level tag comparison decided.
    tag_results: ArenaMap<'s, (usize, usize, Correspondence), Option<bool>>,
    /// GCC's rules: the untagged record type of a named member is
    /// compatible only with itself; Clang compares it member by member.
    pub(crate) gcc_tag_rules: bool,
    /// Whether the unit made a `hardbool` type, without which no type is
    /// one and [`Self::hardbool`] answers at once.
    pub(crate) any_hardbool: bool,
}

/// The particular type-forming construct semantic analysis cannot model.
/// C99: §4p6, p. 7; PDF p. 19 (extensions must be identified accurately).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum UnmodeledType {
    /// A `_BitInt(N)` whose width could not be checked, because it reads
    /// an unanalyzed construct; a checked width gives [`TypeKind::BitInt`].
    BitInt,
    Inferred,
    /// GNU: a structure or union with a variably modified member, whose
    /// layout is computed at run time.
    VariableMembers,
    /// GCC types an object inferred from a bit-field with the bit-field's
    /// own type, which no declaration can name.
    InferredBitField,
    PointerModifier,
    ExtendedVector,
}

impl UnmodeledType {
    pub(crate) const fn description(self) -> &'static str {
        match self {
            | Self::BitInt => "_BitInt types of an unanalyzed width",
            | Self::Inferred => "inferred declaration types",
            | Self::VariableMembers =>
                "structures with variably modified members in Microsoft record layout",
            | Self::InferredBitField => "types inferred from bit-fields",
            | Self::PointerModifier => "MSVC pointer modifiers",
            | Self::ExtendedVector => "ext_vector_type types",
        }
    }
}

/// Canonical unqualified type identity plus its compact qualifier set.
/// C99: §6.2.5p26, p. 36; PDF p. 48; §6.7.3, pp. 108-109; PDF pp. 120-121.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TypeId {
    pub(crate) index:      usize,
    pub(crate) qualifiers: TypeQualifiers,
    /// A GNU aligned typedef or a declaration's storage alignment, in the
    /// existing padding of this handle. Zero uses the natural type alignment.
    /// GNU extension: GCC Common Attributes, aligned.
    pub(crate) alignment:  u32,
}

/// Hash-consing key. Child identities keep hashing bounded by immediate arity.
/// C99: derived types §6.2.5p20, pp. 35-36; PDF pp. 47-48.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TypeKind<'tu> {
    Unknown,
    /// Parsed extension with a retained, specific missing semantic capability.
    Unmodeled(UnmodeledType),
    /// C23: §7.21.2p2, p. 316; PDF p. 329: the distinct null pointer type.
    Nullptr,
    Scalar(Scalar),
    Pointer(TypeId),
    Array(TypeId, ArrayBound),
    Function {
        result:     TypeId,
        parameters: &'tu [TypeId],
        prototype:  bool,
        variadic:   bool,
        /// The calling convention and `regparm` where the identity's
        /// compiler makes them part of the type on the target; the default
        /// otherwise. One byte in the padding beside the two flags, so
        /// `TypeKind` keeps its size.
        abi:        FunctionAbi,
    },
    Tag(usize),
    /// An atomic type is distinct from its corresponding non-atomic type.
    /// C11: §6.2.5 paragraph 27, p. 43; PDF p. 61.
    Atomic(TypeId),
    /// A bit-precise integer type `_BitInt(N)` or `unsigned _BitInt(N)`,
    /// with its checked width N.
    /// C23: §6.2.5 paragraphs 5-8, p. 39; PDF p. 52; §6.7.3.1 paragraph 4,
    /// p. 104; PDF p. 117. An extension to C99 §6.2.5, pp. 33-37; PDF
    /// pp. 45-49.
    BitInt {
        width:  u32,
        signed: bool,
    },
    /// A decimal floating type: `_Decimal32`, `_Decimal64` or
    /// `_Decimal128`, in GCC's binary integer decimal encoding. It is a
    /// real floating type with its own conversions and operations
    /// (`semantic_analysis/decimal.rs`), so it is not a [`Scalar`], whose
    /// floating types are binary.
    /// C23: §6.2.5 paragraphs 13-14, pp. 39-40; PDF pp. 52-53. An extension to
    /// C99 §6.2.5 paragraph 10, p. 34; PDF p. 46.
    Decimal(DecimalFormat),
    /// GCC Vector Extensions: arithmetic element, lane count and ABI alignment.
    /// GNU extension: GCC manual, "Vector Extensions".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Vector-Extensions.html>
    Vector {
        element: TypeId,
        count:   u64,
        align:   u64,
    },
}

/// A function type's calling convention and GNU `regparm`, as far as the
/// identity's compiler makes them part of the type on the target (Clang's
/// `FunctionType::ExtInfo`; GCC's type attributes `ms_abi`,
/// `no_callee_saved_registers`), packed in two bytes: the convention in the
/// low four bits, `regparm` in the next three (zero for none, else the count
/// plus one: Clang takes 0 to 6), whether GCC's `[[gnu::]]` spelling wrote
/// it, which GCC prints differently and compatibility ignores
/// ([`Self::identity`]), and Clang's `no_caller_saved_registers`, which its
/// function types keep beside the convention. The two bytes fit the padding
/// of the function type node, which stays 40 bytes. Two function types with
/// different conventions or `regparm` are not compatible, as in both
/// compilers: C99 §6.2.7 paragraph 1, p. 46; PDF p. 58, extended by the
/// calling conventions of Clang's Attributes Reference and GCC's "x86
/// Function Attributes".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct FunctionAbi(u16);

impl FunctionAbi {
    const CONVENTION: u16 = 0x0F;
    pub(crate) const DEFAULT: Self = Self(0);
    /// The largest `regparm` count Clang takes on x86-64.
    pub(crate) const MAX_REGPARM: u8 = 6;
    const NO_CALLER_SAVED: u16 = 0x100;
    const REGPARM: u16 = 0x70;
    const REGPARM_SHIFT: u16 = 4;
    const STANDARD_SPELLING: u16 = 0x80;

    pub(crate) const fn convention(self) -> Convention {
        Convention::ALL[(self.0 & Self::CONVENTION) as usize]
    }

    /// The `regparm` count, if the type has one.
    pub(crate) const fn regparm(self) -> Option<u8> {
        match (self.0 & Self::REGPARM) >> Self::REGPARM_SHIFT {
            | 0 => None,
            #[expect(clippy::cast_possible_truncation, reason = "Three bits.")]
            | stored => Some(stored as u8 - 1),
        }
    }

    /// This with `convention`, written in GCC's `[[gnu::]]` spelling if
    /// `standard`.
    pub(crate) const fn with_convention(self, convention: Convention, standard: bool) -> Self {
        let kept = self.0 & !(Self::CONVENTION | Self::STANDARD_SPELLING);
        Self(kept | convention as u16 | if standard { Self::STANDARD_SPELLING } else { 0 })
    }

    /// This with `regparm(count)`, `count` at most [`Self::MAX_REGPARM`].
    pub(crate) const fn with_regparm(self, count: u8) -> Self {
        let count = if count > Self::MAX_REGPARM {
            Self::MAX_REGPARM
        } else {
            count
        };
        Self(self.0 & !Self::REGPARM | (count as u16 + 1) << Self::REGPARM_SHIFT)
    }

    /// Whether the type is Clang's `no_caller_saved_registers`.
    pub(crate) const fn no_caller_saved(self) -> bool {
        self.0 & Self::NO_CALLER_SAVED != 0
    }

    /// This with Clang's `no_caller_saved_registers`.
    pub(crate) const fn with_no_caller_saved(self) -> Self {
        Self(self.0 | Self::NO_CALLER_SAVED)
    }

    /// What compatibility compares: the convention and `regparm`, not how
    /// they were spelled.
    pub(crate) const fn identity(self) -> u16 {
        self.0 & !Self::STANDARD_SPELLING
    }

    /// Whether GCC's `[[gnu::]]` spelling wrote the convention.
    pub(crate) const fn standard_spelling(self) -> bool {
        self.0 & Self::STANDARD_SPELLING != 0
    }

    pub(crate) const fn is_default(self) -> bool {
        self.identity() == 0
    }
}

/// A calling convention that can make a function type distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub(crate) enum Convention {
    /// The target's own: what a function without a convention has.
    Default,
    Vectorcall,
    Regcall,
    MsAbi,
    SysvAbi,
    IntelOclBicc,
    Swiftcall,
    Swiftasynccall,
    PreserveMost,
    PreserveAll,
    PreserveNone,
    DeviceKernel,
    NoCalleeSavedRegisters,
}

impl Convention {
    const ALL: [Self; 16] = [
        Self::Default,
        Self::Vectorcall,
        Self::Regcall,
        Self::MsAbi,
        Self::SysvAbi,
        Self::IntelOclBicc,
        Self::Swiftcall,
        Self::Swiftasynccall,
        Self::PreserveMost,
        Self::PreserveAll,
        Self::PreserveNone,
        Self::DeviceKernel,
        Self::NoCalleeSavedRegisters,
        Self::Default,
        Self::Default,
        Self::Default,
    ];

    /// The convention an attribute named `name` writes, if it is one that
    /// can make a type distinct.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            | "vectorcall" => Self::Vectorcall,
            | "regcall" => Self::Regcall,
            | "ms_abi" => Self::MsAbi,
            | "sysv_abi" => Self::SysvAbi,
            | "intel_ocl_bicc" => Self::IntelOclBicc,
            | "swiftcall" => Self::Swiftcall,
            | "swiftasynccall" => Self::Swiftasynccall,
            | "preserve_most" => Self::PreserveMost,
            | "preserve_all" => Self::PreserveAll,
            | "preserve_none" => Self::PreserveNone,
            | "device_kernel" => Self::DeviceKernel,
            | "no_callee_saved_registers" => Self::NoCalleeSavedRegisters,
            | _ => return None,
        })
    }

    /// The name Clang's diagnostics give the convention
    /// (`FunctionType::getNameForCallConv`): `cdecl` for the default.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            | Self::Default => "cdecl",
            | Self::Vectorcall => "vectorcall",
            | Self::Regcall => "regcall",
            | Self::MsAbi => "ms_abi",
            | Self::SysvAbi => "sysv_abi",
            | Self::IntelOclBicc => "intel_ocl_bicc",
            | Self::Swiftcall => "swiftcall",
            | Self::Swiftasynccall => "swiftasynccall",
            | Self::PreserveMost => "preserve_most",
            | Self::PreserveAll => "preserve_all",
            | Self::PreserveNone => "preserve_none",
            | Self::DeviceKernel => "device_kernel",
            | Self::NoCalleeSavedRegisters => "no_callee_saved_registers",
        }
    }
}

/// Durable type graph, retained after semantic working storage is released.
#[derive(Debug)]
pub(crate) struct Types<'tu> {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Lowering reads variably modified types through their size formulas; tests \
                      pin the classification."
        )
    )]
    variably_modified: &'tu [bool],
    pub(crate) nodes:  &'tu [TypeKind<'tu>],
    pub(crate) tags:   &'tu [&'tu Tag<'tu>],
    pub(crate) target: TargetLayout,
    /// Whether any type is a `hardbool` one ([`TypeInterner::any_hardbool`]).
    any_hardbool:      bool,
}

/// Retained nominal type; completion mutates only its member/layout cells.
/// C99: §6.7.2.3p4-8, pp. 106-107; PDF pp. 118-119.
#[derive(Debug)]
pub(crate) struct Tag<'tu> {
    pub(crate) name:                 Option<StringCacheId>,
    pub(crate) kind:                 TagKind,
    pub(crate) members:              Cell<&'tu [Member]>,
    /// The member namespace in declaration order, set at completion.
    pub(crate) fields:               Cell<&'tu [Field<'tu>]>,
    pub(crate) layout:               Cell<Option<Layout>>,
    /// GNU: the run-time layout of a record with a member of variable size,
    /// which has no constant [`Layout`].
    pub(crate) variable:             Cell<Option<&'tu VariableRecord<'tu>>>,
    /// GNU: the record has a variably modified member, which GCC accepts in
    /// block and prototype scope; set as the member is declared.
    pub(crate) variable_members:     Cell<bool>,
    pub(crate) complete:             Cell<bool>,
    pub(crate) tainted:              Cell<bool>,
    /// Specific unsupported type responsible for taint, when known.
    pub(crate) unmodeled:            Cell<Option<UnmodeledType>>,
    pub(crate) contains_flexible:    Cell<bool>,
    /// Whether a member, at any depth through nested records, unions and
    /// arrays, has an atomic type; set when the record is completed.
    /// Calling conventions read it (Clang's System V classification puts
    /// such a record in memory).
    pub(crate) contains_atomic:      Cell<bool>,
    /// The implementation-defined compatible integer type fixed at enum
    /// completion.
    /// C99: §6.7.2.2 paragraph 4, p. 105; PDF p. 117.
    pub(crate) compatible:           Cell<Scalar>,
    /// GNU packed and aligned on the record definition.
    pub(crate) packed:               Cell<bool>,
    /// GNU `ms_struct` (true) or `gcc_struct` (false) on the record
    /// definition, or else `-m[no-]ms-bitfields` or TCC's option pragma:
    /// Microsoft's or System V's bit-field layout, whatever the target's.
    /// GNU extension: GCC manual, "x86 Type Attributes".
    pub(crate) microsoft_layout:     Cell<Option<bool>>,
    /// GNU `transparent_union` on a union that qualifies for it: a
    /// prototyped call converts an argument of a member's type to the union.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    pub(crate) transparent:          Cell<bool>,
    /// GCC's `scalar_storage_order`: the record's scalar members, and the
    /// scalar elements of its array members, are stored in the byte order
    /// opposite to the target's, set where the definition begins
    /// (`attributes/storage_order.rs`).
    /// GNU extension: GCC manual, "Common Type Attributes".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    pub(crate) reverse_storage:      Cell<bool>,
    /// GCC's `hardbool`: this enumeration is a boolean type whose `false`
    /// and `true` are stored as these patterns of its compatible integer
    /// type (`attributes/hardbool.rs`). Set when the type is made.
    /// GNU extension: GCC manual, "Common Type Attributes".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    pub(crate) hardbool:             Cell<Option<&'tu Hardbool>>,
    /// Pragma maximum member alignment retained by sema; 0 selects default.
    /// C99: §6.10.6p1, p. 159; PDF p. 171; GCC/MSVC extension.
    pub(crate) max_member_alignment: Cell<u32>,
    pub(crate) alignment:            Cell<u32>,
    /// Microsoft layout: the alignment `_Alignas`, `aligned` or a nested
    /// record requires of this record, which `#pragma pack` cannot lower in
    /// a containing record. Set at completion; 0 elsewhere.
    /// C11: §6.7.5 paragraph 6, p. 127; PDF p. 145; MSVC extension.
    pub(crate) required_alignment:   Cell<u32>,
    /// C23: the fixed underlying type an enumeration specifier names; the
    /// enumeration is complete from it on, and [`Self::compatible`] is its
    /// scalar.
    /// C23 (N3220): §6.7.3.3 paragraphs 2 and 5, p. 109; PDF p. 122.
    pub(crate) underlying:           Cell<Option<TypeId>>,
    /// An enumeration's members and their values in declaration order, set
    /// when its definition ends; `None` until it is defined. Two
    /// enumerations of one tag are compatible when their members
    /// correspond.
    /// C23 (N3220): §6.2.7 paragraph 1, pp. 43-44; PDF pp. 56-57.
    pub(crate) enumerators:          Cell<Option<&'tu [(StringCacheId, i128)]>>,
}

/// The representations of GCC's `hardbool` type: the two patterns of the
/// type's compatible integer type that stand for `false` and `true`, each
/// extended from that type's width by its signedness. Any other pattern is
/// no value of the type: reading it traps, as GCC's `__builtin_trap` does.
/// A bit-field holds the patterns cut to its width ([`Self::in_width`]).
/// GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
/// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hardbool {
    pub(crate) false_value: i128,
    pub(crate) true_value:  i128,
}

impl Hardbool {
    /// The patterns a bit-field of `width` bits holds, each extended from
    /// that width by `signed`, as reading the bit-field extends it; GCC
    /// gives the bit-field a hardbool type of its own of that precision.
    pub(crate) const fn in_width(self, width: u32, signed: bool) -> Self {
        Self {
            false_value: extend(self.false_value, width, signed),
            true_value:  extend(self.true_value, width, signed),
        }
    }

    /// The pattern standing for `truth`.
    pub(crate) const fn pattern(self, truth: bool) -> i128 {
        if truth {
            self.true_value
        } else {
            self.false_value
        }
    }
}

/// `value` cut to its low `width` bits and extended again by `signed`.
pub(crate) const fn extend(value: i128, width: u32, signed: bool) -> i128 {
    if width >= 128 {
        return value;
    }
    let shift = 128 - width;
    if signed {
        (value << shift) >> shift
    } else {
        ((value.cast_unsigned() << shift) >> shift).cast_signed()
    }
}

/// The hardbool representation of `ty`, through atomicity.
fn hardbool_of(nodes: &[TypeKind<'_>], tags: &[&Tag<'_>], ty: TypeId) -> Option<Hardbool> {
    let ty = match nodes[ty.index] {
        | TypeKind::Atomic(value) => value,
        | _ => ty,
    };
    match nodes[ty.index] {
        | TypeKind::Tag(id) => tags[id].hardbool.get().copied(),
        | _ => None,
    }
}

/// GNU extension: the layout of a structure or union with a member of
/// variable size, which GCC computes when the definition is reached
/// (`variable_size` in GCC's `stor-layout.cc`). A structure is a run of
/// segments: the first starts at offset 0, and each later one at a base
/// computed at run time from an earlier one ([`Segment`]). A member's
/// offset is its segment's base plus its constant [`Member::offset`], and
/// the record's size is the last segment's base plus [`Self::end`], rounded
/// up to [`Self::align`]. A union's members all start at 0, and its size is
/// the greatest of `end` and the sizes of its members of variable size,
/// rounded up. The size formulas of both are built in `facts/sizes.rs`.
/// <https://gcc.gnu.org/onlinedocs/gcc/Variable-Length.html>
/// C99: §6.7.2.1 paragraphs 12-15, p. 103; PDF p. 115 (member placement,
/// implementation-defined padding).
#[derive(Debug, Clone, Copy)]
pub(crate) struct VariableRecord<'tu> {
    pub(crate) align:           u64,
    /// The segments after the first, by index minus one.
    pub(crate) segments:        &'tu [Segment],
    /// The segment of each member, by member index.
    pub(crate) member_segments: &'tu [u32],
    /// The constant bytes of the last segment (of a structure), or of the
    /// members of constant size (of a union).
    pub(crate) end:             u64,
}

impl VariableRecord<'_> {
    /// The alignment the base of segment `segment` is known to have.
    pub(crate) fn known_alignment(&self, segment: u32) -> u64 {
        match segment.checked_sub(1) {
            | None => self.align,
            | Some(index) => self.segments[index as usize].known,
        }
    }
}

/// A segment after the first of a [`VariableRecord`] structure, or one
/// member of variable size of a union.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Segment {
    pub(crate) base:  SegmentBase,
    /// The alignment the base is known to have.
    pub(crate) known: u64,
}

/// How a segment's base follows from an earlier one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SegmentBase {
    /// `previous`'s base plus `before` bytes, rounded up to `align` at run
    /// time; `align` is 1 when the sum is known to be aligned.
    Aligned {
        previous: u32,
        before:   u64,
        align:    u64,
    },
    /// The end of the member of variable size `ty` that segment `previous`
    /// starts with: its base plus the member's size. In a union, a member of
    /// variable size, which starts at 0.
    After { previous: u32, ty: TypeId },
}

/// A record member including ABI byte/bit offset and source bit-field width.
/// An anonymous member is an unnamed structure or union member whose own
/// members belong to the containing record (C11 §6.7.2.1p13, p. 115; PDF
/// p. 133; a GNU and MSVC extension before C11).
/// C99: §6.7.2.1, pp. 101-104; PDF pp. 113-116.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Member {
    pub(crate) name:               Option<super::Identifier>,
    /// Declarator provenance, including unnamed bit-fields.
    pub(crate) source_vectors:     super::SourceVectors,
    /// A rejected declarator must not produce dependent completion errors.
    pub(crate) invalid:            bool,
    pub(crate) ty:                 TypeId,
    pub(crate) offset:             u64,
    pub(crate) bit_offset:         u32,
    pub(crate) width:              Option<u32>,
    pub(crate) anonymous:          bool,
    /// GNU packed applies to this member without changing its C type.
    pub(crate) packed:             bool,
    /// Alignment requested by this member's own attributes or _Alignas.
    /// Typedef alignment remains on `ty`; GCC packing only honors this fact.
    pub(crate) explicit_alignment: u32,
    /// The alignment the record's layout placed this member at, after
    /// packing, `#pragma pack` and alignment requests (GCC's `DECL_ALIGN`);
    /// 0 until the record is laid out, or when it has no layout.
    pub(crate) placed_alignment:   u32,
}

/// One name in a record's member namespace, including the names an anonymous
/// member contributes, resolved to the member that declares it. A backend
/// can lower member access from the byte offset without walking `path`.
/// C11: §6.7.2.1p13, p. 115; PDF p. 133. C99: §6.5.2.3p3, p. 73; PDF p. 85.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Field<'tu> {
    pub(crate) name:       super::Identifier,
    /// Member indices from this record through each anonymous member.
    pub(crate) path:       &'tu FieldPath<'tu>,
    /// The declaring member's type.
    pub(crate) ty:         TypeId,
    /// Qualifiers of the anonymous members on the path.
    pub(crate) qualifiers: TypeQualifiers,
    /// Byte offset from the start of this record.
    pub(crate) offset:     u64,
    pub(crate) bit_offset: u32,
    pub(crate) width:      Option<u32>,
}

/// A shared path from a containing record to a declaring member. Prepending
/// an anonymous member retains its child's tail without copying the indices.
/// C11: §6.7.2.1p13, p. 115; PDF p. 133.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FieldPath<'tu> {
    pub(crate) index: usize,
    pub(crate) next:  Option<&'tu Self>,
    length:           usize,
}

/// Function parameter name and declared (adjusted) type.
/// C99: §6.7.5.3p7-8, p. 119; PDF p. 131.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Parameter<'tu> {
    pub(crate) written_functions: ArenaList<'tu, super::WrittenFunction<'tu>>,
    pub(crate) site:              Option<super::BoundSiteFacts<'tu>>,
    pub(crate) binding:           Option<usize>,
    pub(crate) name:              Option<super::Identifier>,
    pub(crate) ty:                TypeId,
    pub(crate) array_minimum:     Option<ArrayBound>,
    pub(crate) original:          TypeId,
    /// Where Clang's `nonnull` was first written on the parameter itself,
    /// which makes it nonnull whatever the function's attributes say
    /// (`handleNonNullAttrParameter` in `SemaDeclAttr.cpp`).
    /// GNU extension: GCC manual, "Common Function Attributes", nonnull.
    pub(crate) nonnull:           Option<crate::translation_phases::SourceVectors>,
}

/// Array completeness and run-time extent; `Star` is prototype-scope `[*]`.
/// C99: §6.7.5.2, pp. 116-118; PDF pp. 128-130.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ArrayBound {
    Incomplete,
    Constant(u64),
    Variable(usize),
    Star,
}

/// How [`TypeInterner::corresponding_tags`] compares two records' members.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Correspondence {
    /// Compatible types, for compatibility and composites.
    Compatible,
    /// Compatible types of corresponding anonymous members, whose records
    /// have no tag.
    Untagged,
    /// The same types, for a C23 redefinition and its anonymous members.
    Same,
}

/// Nominal tag kind. Members and labels never share the ordinary namespace.
/// C99: §6.2.3, p. 31; PDF p. 43; §6.7.2.3, pp. 106-107; PDF pp. 118-119.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TagKind {
    Struct,
    Union,
    Enum,
}

/// Immutable array derivations stop at a scalar, pointer, function or tag.
/// Tag completion and recovery taint are queried live at that terminal node.
/// C99: §6.2.5p20, pp. 35-36; PDF pp. 47-48; §6.2.5p22, p. 36; PDF p. 48.
#[derive(Clone, Copy)]
struct ArrayTail {
    index:      usize,
    incomplete: bool,
    alignment:  u32,
}

/// A decimal floating type's size and alignment, both its encoding's
/// width, as GCC lays the types out on x86-64 (4, 8 and 16 bytes).
/// C23: §6.2.5 paragraph 13, p. 39; PDF p. 52.
pub(crate) const fn decimal_layout(format: DecimalFormat) -> Layout {
    let bytes = (format.bits() / 8) as u64;
    Layout {
        size:  bytes,
        align: bytes,
    }
}

/// Iteratively strips array derivations and multiplies their extents; the
/// retained graph and the working interner share this one definition.
/// C99: §6.5.3.4p2-4, p. 80; PDF p. 92.
fn layout(
    nodes: &[TypeKind<'_>],
    tags: &[&Tag<'_>],
    target: &TargetLayout,
    mut ty: TypeId,
    natural: bool,
) -> Option<Layout> {
    let mut count = 1_u64;
    let mut atomic = false;
    let mut alignment = ty.alignment;
    let layout = loop {
        match nodes[ty.index] {
            | TypeKind::Scalar(scalar) => break target.scalar(scalar)?,
            | TypeKind::Vector {
                element,
                count,
                align,
            } => {
                // A lane is an arithmetic scalar, a bit-precise integer
                // (Clang) or an enumeration (GCC).
                let lane = match nodes[element.index] {
                    | TypeKind::Scalar(scalar) => target.scalar(scalar)?,
                    | TypeKind::BitInt { width, .. } => bit_int_layout(width),
                    | TypeKind::Tag(id) => target.scalar(tags[id].compatible.get())?,
                    | _ => return None,
                };
                break Layout {
                    size: lane.size.checked_mul(count)?.checked_next_power_of_two()?,
                    align,
                };
            },
            | TypeKind::Pointer(_) | TypeKind::Nullptr => break target.pointer,
            | TypeKind::BitInt { width, .. } => break bit_int_layout(width),
            | TypeKind::Decimal(format) => break decimal_layout(format),
            | TypeKind::Tag(id) => break tags[id].layout.get()?,
            | TypeKind::Array(element, ArrayBound::Constant(n)) => {
                count = count.checked_mul(n)?;
                ty = element;
                if alignment == 0 {
                    alignment = ty.alignment;
                }
            },
            | TypeKind::Atomic(value) => {
                atomic = true;
                ty = value;
            },
            | _ => return None,
        }
    };
    let layout = if atomic && layout.size <= 16 {
        let size = layout.size.next_power_of_two();
        Layout {
            size,
            align: layout.align.max(size),
        }
    } else {
        layout
    };
    Some(Layout {
        size:  layout.size.checked_mul(count)?,
        align: if natural || alignment == 0 {
            layout.align
        } else {
            u64::from(alignment)
        },
    })
}

/// The size and alignment of `_BitInt(width)`, the same on every target
/// bcc supports: up to 64 bits, those of the smallest of `char`, `short`,
/// `int` and `long long` that holds it; beyond, an array of 64-bit limbs,
/// 8-byte aligned. The x86-64 psABI (§3.1.2, "_BitInt(N)") fixes this for
/// System V; Clang lays it out the same way for the Microsoft x64 and
/// WebAssembly targets.
/// C23: §6.2.6.2 paragraphs 1-2, pp. 42-43; PDF pp. 55-56 (the padding
/// bits are implementation-defined).
pub(crate) const fn bit_int_layout(width: u32) -> Layout {
    let size = match width {
        | 0..=8 => 1,
        | 9..=16 => 2,
        | 17..=32 => 4,
        | _ => (width as u64).div_ceil(64) * 8,
    };
    Layout {
        size,
        align: if size < 8 { size } else { 8 },
    }
}

pub(crate) fn align_up(value: u64, align: u64) -> Option<u64> {
    value.checked_add(align - 1).map(|n| n & !(align - 1))
}

impl TypeId {
    /// Whether reading or writing this qualified type is a volatile access.
    /// C99: §6.7.3p6, p. 109; PDF p. 121.
    pub(crate) fn is_volatile(self) -> bool {
        self.qualifiers.contains(TypeQualifiers::VOLATILE)
    }

    /// GCC Common Attributes: alignment does not alter the underlying C type.
    pub(crate) const fn with_alignment(self, alignment: u32) -> Self {
        Self { alignment, ..self }
    }

    /// C99: §6.7.3p9, p. 109; PDF p. 121.
    pub(crate) fn unqualified(self) -> Self {
        Self {
            qualifiers: TypeQualifiers::empty(),
            ..self
        }
    }

    /// C99: §6.7.3p9, p. 109; PDF p. 121.
    pub(crate) fn qualified(self, qualifiers: TypeQualifiers) -> Self {
        Self {
            qualifiers: self.qualifiers | qualifiers,
            ..self
        }
    }
}

impl Member {
    /// Unnamed bit-fields do not participate in initialization; anonymous
    /// structure/union members contribute their members to the containing
    /// record.
    /// C99: §6.7.8 paragraph 9, p. 126; PDF p. 138.
    /// C11: §6.7.2.1 paragraph 13, p. 115; PDF p. 133.
    pub(crate) const fn initializable(&self) -> bool {
        self.name.is_some() || self.anonymous
    }
}

impl<'tu> FieldPath<'tu> {
    /// C11: §6.7.2.1p13, p. 115; PDF p. 133.
    pub(crate) fn new(index: usize, next: Option<&'tu Self>) -> Self {
        Self {
            index,
            next,
            length: next.map_or(1, |path| path.length + 1),
        }
    }

    /// C11: §6.7.2.1p13, p. 115; PDF p. 133.
    pub(crate) const fn len(&self) -> usize {
        self.length
    }

    /// Walks the member indices in current-object order without recursion.
    /// C99: §6.7.8p18, p. 127; PDF p. 139; C11: §6.7.2.1p13,
    /// p. 115; PDF p. 133.
    pub(crate) fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(self), |path| path.next).map(|path| path.index)
    }
}

/// The alignment of a record of variable size, GNU's, which has no
/// [`Layout`]: its own, or the typedef's or declaration's override.
fn variable_alignment(nodes: &[TypeKind<'_>], tags: &[&Tag<'_>], ty: TypeId) -> Option<u64> {
    let TypeKind::Tag(id) = nodes[ty.index] else {
        return None;
    };
    let record = tags[id].variable.get()?;
    Some(if ty.alignment == 0 {
        record.align
    } else {
        u64::from(ty.alignment)
    })
}

/// Follow type derivations to the specific missing semantic capability.
/// C99: §6.2.5p20, pp. 35-36; PDF pp. 47-48 (derived types).
fn unmodeled_type(
    nodes: &[TypeKind<'_>],
    tags: &[&Tag<'_>],
    mut ty: TypeId,
) -> Option<UnmodeledType> {
    loop {
        match nodes[ty.index] {
            | TypeKind::Unmodeled(reason) => return Some(reason),
            | TypeKind::Tag(id) => return tags[id].unmodeled.get(),
            | TypeKind::Array(inner, _)
            | TypeKind::Pointer(inner)
            | TypeKind::Atomic(inner)
            | TypeKind::Function { result: inner, .. } => ty = inner,
            | _ => return None,
        }
    }
}

impl<'tu> Types<'tu> {
    /// Retained classification from type interning, including pointers to VLAs.
    /// C99: §6.7.5p3, pp. 114-115; PDF pp. 126-127.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Lowering reads variably modified types through their size formulas; tests \
                      pin the classification."
        )
    )]
    pub(crate) fn variably_modified(&self, ty: TypeId) -> bool {
        self.variably_modified[ty.index]
    }

    /// Whole-object readonly storage, distinct from a record containing a
    /// const member (the modifiable-lvalue constraint). Preserve the first
    /// const-qualified array derivation's volatile exclusion.
    /// C99: §6.7.3p5, p. 109; PDF p. 121.
    pub(crate) fn readonly_object(&self, mut ty: TypeId) -> bool {
        loop {
            if ty.qualifiers.contains(TypeQualifiers::CONST) {
                return !ty.is_volatile();
            }
            match self.kind(ty) {
                | TypeKind::Array(element, _) => ty = element,
                | _ => return false,
            }
        }
    }

    pub(crate) fn unmodeled_type(&self, ty: TypeId) -> Option<UnmodeledType> {
        unmodeled_type(self.nodes, self.tags, ty)
    }

    /// C99: §6.5.3.4p2-4, p. 80; PDF p. 92.
    pub(crate) fn layout(&self, ty: TypeId) -> Option<Layout> {
        layout(self.nodes, self.tags, &self.target, ty, false)
    }

    /// Required object storage alignment, including declaration overrides on
    /// variable array derivations whose size has no constant layout.
    /// C11: §6.7.5p6, p. 127; PDF p. 145.
    /// GNU typedef alignment can weaken the natural boundary and retains the
    /// same outermost override precedence as fixed array layout.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    pub(crate) fn storage_alignment(&self, mut ty: TypeId) -> Option<u64> {
        if let Some(layout) = self.layout(ty) {
            return Some(layout.align);
        }
        let mut alignment = ty.alignment;
        while let TypeKind::Array(element, _) = self.kind(ty) {
            ty = element;
            if alignment == 0 {
                alignment = ty.alignment;
            }
        }
        self.layout(ty)
            .map(|layout| layout.align)
            .or_else(|| variable_alignment(self.nodes, self.tags, ty))
            .map(|natural| {
                if alignment == 0 {
                    natural
                } else {
                    u64::from(alignment)
                }
            })
    }

    /// The run-time layout of the record `ty` names, if it has a member of
    /// variable size (GNU).
    pub(crate) fn variable_record(&self, ty: TypeId) -> Option<&'tu VariableRecord<'tu>> {
        match self.nodes[ty.index] {
            | TypeKind::Tag(id) => self.tags[id].variable.get(),
            | _ => None,
        }
    }

    /// Canonical alignment before typedef/declaration storage overrides.
    /// Record packing remains part of the nominal record layout. System V
    /// AMD64 ABI section 3.2.3 classifies unaligned fields using this boundary,
    /// even when GNU `aligned` lowers the field's storage alignment.
    /// C99: §6.7.2.1p12, p. 103; PDF p. 115 (implementation-defined alignment).
    pub(crate) fn natural_alignment(&self, ty: TypeId) -> Option<u64> {
        layout(self.nodes, self.tags, &self.target, ty, true).map(|layout| layout.align)
    }

    /// The nominal record's value layout, independent of alignment requested
    /// by a typedef or an object's declaration. Argument passing classifies
    /// the record itself; stronger storage alignment is not a value property.
    /// C99: §6.2.5p20, pp. 35-36; PDF pp. 47-48 (nominal aggregate types).
    pub(crate) fn aggregate_value_layout(&self, ty: TypeId) -> Option<Layout> {
        self.tag(ty)
            .filter(|tag| tag.kind != TagKind::Enum)?
            .layout
            .get()
    }

    /// The unqualified type constructor; qualifiers stay on the `TypeId`.
    /// C99: §6.2.5p26, p. 36; PDF p. 48.
    pub(crate) fn kind(&self, ty: TypeId) -> TypeKind<'tu> {
        self.nodes[ty.index]
    }

    /// The structure, union or enumeration a type names, if any.
    /// C99: §6.7.2.3p4-8, pp. 106-107; PDF pp. 118-119.
    pub(crate) fn tag(&self, ty: TypeId) -> Option<&'tu Tag<'tu>> {
        match self.kind(ty) {
            | TypeKind::Tag(id) => Some(self.tags[id]),
            | _ => None,
        }
    }

    /// The representations of `ty` if it is a GCC `hardbool` type, atomic
    /// or not.
    /// GNU extension: GCC manual, "Common Type Attributes", `hardbool`.
    pub(crate) fn hardbool(&self, ty: TypeId) -> Option<Hardbool> {
        if !self.any_hardbool {
            return None;
        }
        hardbool_of(self.nodes, self.tags, ty)
    }

    /// Removes atomicity, keeping the qualifiers of `ty`, as lvalue
    /// conversion does.
    /// C11: §6.3.2.1 paragraph 2, p. 54; PDF p. 72.
    pub(crate) fn non_atomic(&self, ty: TypeId) -> TypeId {
        match self.kind(ty) {
            | TypeKind::Atomic(value) => value.qualified(ty.qualifiers),
            | _ => ty,
        }
    }

    /// Whether analysis gave up on this type: an unmodeled extension or a
    /// recovered declaration makes the terminal node of its array derivations
    /// `Unknown` or a tainted tag, sometimes without a diagnostic. Lowering
    /// treats such a type as unsupported. The scratch interner caches the
    /// array tail; this walks the derivations instead.
    /// C99: array derivations §6.2.5p20, pp. 35-36; PDF pp. 47-48.
    pub(crate) fn unanalyzed(&self, mut ty: TypeId) -> bool {
        while let TypeKind::Array(element, _) = self.kind(ty) {
            ty = element;
        }
        match self.kind(ty) {
            | TypeKind::Unknown | TypeKind::Unmodeled(_) => true,
            | TypeKind::Tag(id) => self.tags[id].tainted.get(),
            | _ => false,
        }
    }
}
