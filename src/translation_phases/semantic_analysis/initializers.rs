//! Phase-7 current-object initializer traversal.
//! C99: §6.7.8, pp. 125-130; PDF pp. 137-142. Cursors and brace frames
//! live in arenas; brace elision and designators never recurse on the host
//! stack. `overrides.rs` records which subobjects an initializer has
//! written, for Clang's `-Winitializer-overrides`.

pub(super) mod bss;
mod overrides;
mod plan;

use overrides::{
    Step,
    Write,
    Writes,
};
use plan::{
    Completion,
    Container,
    PlanBuilder,
    Site,
};
use rustc_hash::FxBuildHasher;

use super::{
    super::parsing::declaration_syntax::BracedInitializerList,
    Analyzer,
    BindingKind,
    BitRange,
    Duration,
    FlexibleArray,
    InitOperation,
    Linkage,
    ScopeKind,
    SemanticErrorKind,
    Subobject,
    WideStore,
    cl_warnings::ClTarget,
    comma_initializers::{
        CommaSite,
        GccComma,
    },
    compiler_wording::VoidUse,
    errors::InitializedObject,
    expressions::{
        ConstantClass,
        ConstantFolding,
        ConversionKind,
    },
    integer::Integer,
    types::{
        ArrayBound,
        Member,
        Scalar,
        TagKind,
        TypeId,
        TypeKind,
    },
};
use crate::{
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::{
                Designator,
                DesignatorType,
                Initializer,
                InitializerElement,
                InitializerType,
                TypeQualifiers,
            },
            syntax::{
                BinaryOperator,
                Expression,
                ExpressionType,
                UnaryOperator,
            },
        },
        preprocessing::{
            KeywordTokenType,
            LiteralEncoding,
            StringTokenType,
        },
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Gives the static initializer `e` the arithmetic `value` Clang's
    /// evaluator folds it to, which its object stores; returns whether it
    /// is one. The expression is the initializer's alone, so code
    /// generation of functions sees no change.
    fn record_folded_value(
        &mut self,
        e: &'tu Expression<'tu>,
        value: super::emission::Value,
    ) -> bool {
        let Some(&index) = self.expression_indices.get(&std::ptr::from_ref(e).addr()) else {
            return false;
        };
        let info = &mut self.expressions[index];
        match value {
            | super::emission::Value::Integer(integer) => info.integer = Some(integer),
            | super::emission::Value::Floating(floating) => info.set_floating(Some(floating)),
            | _ => return false,
        }
        info.constant = ConstantClass::Arithmetic;
        true
    }

    /// The index an array designator selects: an integer constant
    /// expression's value, or under Clang's rules what Clang folds where
    /// the expression is none, which `-pedantic` reports.
    /// C99: §6.7.8 paragraph 6, p. 125; PDF p. 137; §6.6 paragraph 10,
    /// p. 96; PDF p. 108.
    /// Clang warns of an old-style field designator (`x: 1`) by default
    /// (`ext_gnu_old_style_field_designator`, `-Wgnu-designator`); GCC under
    /// `-Wpedantic`, which the parser reports.
    /// GNU extension: GCC manual, "Designated Initializers".
    fn report_old_style_designator(&mut self, kind: DesignatorType<'tu>) {
        if let DesignatorType::GnuField(name) = kind
            && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang
        {
            self.value_warning(
                crate::configuration::DiagnosticGroup::GnuDesignator,
                name.source_vectors,
                "use of GNU old-style field designator extension",
            );
        }
    }

    fn designator_index(&mut self, expression: &'tu Expression<'tu>) -> Option<u64> {
        let info = self.expression_info(expression);
        if info.ice {
            return info.integer.and_then(Integer::to_u64);
        }
        // A designator's index must have integer type before its value is
        // read: an atomic object is none, as measured on Clang 23.
        if matches!(self.types.nodes[info.ty.index], TypeKind::Atomic(_)) {
            return None;
        }
        let value = self.clang_constant_fold(expression)?;
        if !self.tainted {
            self.report_folded_constant(expression);
        }
        value.to_u64()
    }

    /// Applies scalar assignment conversion and aggregate current-object rules.
    /// The returned type completes an array of unknown size from its highest
    /// initialized index. C99: §6.7.8p11-22, pp. 126-127; PDF pp. 138-139.
    ///
    /// The second result describes the flexible array member the
    /// initializer gives elements to; only a static object
    /// (`static_object`) may initialize its own structure's member, a GNU
    /// extension. Elsewhere only an empty list may, as in Clang.
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
    ///
    /// An initializer that replaces an earlier one for the same subobject
    /// is reported as Clang's `-Winitializer-overrides` reports it.
    /// C99: §6.7.8 paragraph 19, p. 127; PDF p. 139.
    pub(super) fn check_initializer(
        &mut self,
        ty: TypeId,
        initializer: &'tu Initializer<'tu>,
        static_storage: bool,
        static_object: bool,
        declaration_site: Option<SourceVectors>,
    ) -> (TypeId, Option<FlexibleArray>) {
        // §6.7.8p3 excludes variable length array types, not pointers to them
        // or arrays of such pointers. GCC's record with a variably modified
        // member is variable-sized too ("variable-sized object may not be
        // initialized"), though analysis does not model it otherwise.
        let variable_size = self.variable_size(ty);
        if initializer.recovered || (self.types.unanalyzed(ty) && !variable_size) {
            self.reject_subobject_order(initializer);
            return (ty, None);
        }
        if self.unused.missing_fields
            && let InitializerType::InitializerList(list) = initializer.kind
        {
            self.check_missing_fields(list, ty);
        }
        // An empty initializer fills a variable length array with zeros at
        // run time, as C23 lets it (an extension before C23, which the
        // parser reports, as GCC and Clang accept it in every mode).
        // C23: §6.7.10 paragraphs 4 and 11, pp. 128-129; PDF pp. 141-142.
        if variable_size
            && matches!(initializer.kind, InitializerType::InitializerList(list)
                if list.elements.is_empty())
        {
            return (ty, None);
        }
        if variable_size
            || (!self.complete_object(ty)
                && !matches!(
                    self.types.nodes[ty.index],
                    TypeKind::Array(_, ArrayBound::Incomplete)
                ))
        {
            self.error(
                SemanticErrorKind::InvalidInitializer,
                initializer.source_vectors,
                None,
                None,
            );
            self.reject_subobject_order(initializer);
            return (ty, None);
        }
        // The scratch arena lives for the whole translation unit, so buffers
        // made per initializer would never be freed (issue #92); reuse one
        // set instead. A nested check, should analysis ever start one, takes
        // a fresh set.
        let mut buffers = self
            .initializer_buffers
            .take()
            .unwrap_or_else(|| CheckBuffers::new_in(self.scratch));
        buffers.reset(initializer.source_vectors);
        let hard_errors = self.hard_errors;
        let checked = self.check_initializer_with(
            &mut buffers,
            ty,
            initializer,
            static_storage,
            static_object,
            declaration_site,
        );
        // Clang checks the conversions of the elements in the order of the
        // subobjects they initialize ([`super::reachability`]), which its
        // structured list keeps after an error that is a warning by its
        // nature, as an incompatible conversion is; one it rejects outright
        // becomes a recovery expression, whose conversions it does not check.
        if self.hard_errors == hard_errors && !self.types.unanalyzed(checked.0) {
            self.record_subobject_order(
                initializer,
                buffers.writes.values_in_order(SUBOBJECT_VISITS),
            );
        } else {
            self.reject_subobject_order(initializer);
        }
        self.initializer_buffers = Some(buffers);
        checked
    }

    /// Whether an object of type `ty` has a size known only at run time: a
    /// variable length array, an array of them, or GCC's record with a
    /// member of variable size.
    /// C99: §6.7.5.2 paragraph 4, p. 116; PDF p. 128.
    pub(super) fn variable_size(&self, mut ty: TypeId) -> bool {
        loop {
            match self.types.nodes[ty.index] {
                | TypeKind::Array(_, ArrayBound::Variable(_) | ArrayBound::Star) => return true,
                | TypeKind::Array(element, _) => ty = element,
                // A record with only pointers to arrays of variable length
                // has a constant size; one Microsoft layout leaves unmodeled
                // counts as variable.
                | TypeKind::Tag(id) => {
                    let tag = self.types.tags[id];
                    return tag.variable.get().is_some()
                        || (tag.tainted.get() && self.variably_modified(ty));
                },
                | _ => return false,
            }
        }
    }

    /// [`Self::check_initializer`] once the object's type admits an
    /// initializer, over cleared `buffers`.
    fn check_initializer_with(
        &mut self,
        buffers: &mut CheckBuffers<'tu, 's>,
        ty: TypeId,
        initializer: &'tu Initializer<'tu>,
        static_storage: bool,
        static_object: bool,
        declaration_site: Option<SourceVectors>,
    ) -> (TypeId, Option<FlexibleArray>) {
        let CheckBuffers {
            work,
            writes,
            leaves,
            plan,
        } = buffers;
        // Whether an element has reached a flexible array member that the
        // initializer may fill; its extent is read from the finished plan.
        let mut filling = false;
        let mut count = 0;
        let before = self.semantic_errors;
        self.initializer_checks += 1;
        let mut unmodeled = false;
        work.push(InitWork::Value(
            ty,
            initializer,
            Writes::ROOT,
            self.cl_root_site(initializer.source_vectors),
        ));
        while let Some(task) = work.pop() {
            #[cfg(test)]
            self.review_step(3);
            match task {
                | InitWork::Value(target, init, node, site) => {
                    if init.recovered {
                        continue;
                    }
                    let destination = site.destination(target);
                    if self.initializer_unanalyzed(target, leaves) {
                        plan.unmodeled(destination, site.source);
                        continue;
                    }
                    let completion =
                        self.completion(target, std::ptr::eq(init, initializer), &site);
                    match init.kind {
                        | InitializerType::AssignmentExpression(e) => {
                            let info = self.expression_info(e);
                            if self.types.unanalyzed(info.ty) {
                                if self.aggregate(target) {
                                    plan.invalidate();
                                } else {
                                    plan.store(
                                        e,
                                        destination,
                                        site.bits,
                                        self.reverse_store(&site, target),
                                        site.scalar_source.unwrap_or(e.source_vectors),
                                    );
                                }
                                continue;
                            }
                            if let Some(extent) = self.initialize_string(target, e, &site) {
                                plan.string(e, destination, completion, site.string_extent(extent));
                                if std::ptr::eq(init, initializer) {
                                    count = count.max(extent);
                                }
                                continue;
                            }
                            let diagnostic_site = if std::ptr::eq(init, initializer) {
                                declaration_site.unwrap_or(e.source_vectors)
                            } else {
                                e.source_vectors
                            };
                            if let Some(length) =
                                self.copy_array_literal(plan, target, e, &site, static_storage)
                            {
                                if std::ptr::eq(init, initializer) {
                                    count = count.max(length);
                                }
                                continue;
                            }
                            let errors_before_conversion = self.semantic_errors;
                            // Clang's context for the conversion is the
                            // declarator, or the list the element belongs to.
                            let context = if std::ptr::eq(init, initializer) {
                                declaration_site.unwrap_or(e.source_vectors)
                            } else {
                                site.context
                            };
                            if matches!(self.types.nodes[target.index], TypeKind::Array(..))
                                || !self.with_conversion_context(context, |analyzer| {
                                    analyzer.initializer_conversion(
                                        target,
                                        info,
                                        diagnostic_site,
                                        site.braced,
                                    )
                                })
                            {
                                self.invalid_initializer(target, info, diagnostic_site);
                                continue;
                            }
                            if self.semantic_errors != errors_before_conversion {
                                // Suppress constant-initializer errors after a
                                // rejected conversion (C99 §6.7.8p11).
                                continue;
                            }
                            self.convert(e, target.unqualified(), ConversionKind::Assignment);
                            let root = std::ptr::eq(init, initializer);
                            self.plan_expression_value(
                                plan,
                                target,
                                info,
                                &site,
                                static_storage,
                                root,
                            );
                        },
                        | InitializerType::InitializerList(list) => {
                            if let Some(element) = self.braced_vector(target, list, writes, node) {
                                work.push(InitWork::Value(
                                    target,
                                    element,
                                    node,
                                    Site {
                                        scalar_source: Some(
                                            site.scalar_source.unwrap_or(site.source),
                                        ),
                                        context: init.source_vectors,
                                        ..site
                                    },
                                ));
                                continue;
                            }
                            // A character or wide array may have its string
                            // enclosed in braces (§6.7.8p14-15). A string that
                            // does not fit the array, as `{ "x" }` for an array
                            // of pointers, initializes its first element like
                            // any other list (§6.7.8p17), as in Clang. What
                            // follows the string in the braces is excess.
                            if let Some((e, extent)) =
                                self.braced_string(target, list, writes, node, site.cl_target)
                            {
                                plan.string(e, destination, completion, site.string_extent(extent));
                                if std::ptr::eq(init, initializer) {
                                    count = count.max(extent);
                                }
                                continue;
                            }
                            // A brace pair around a scalar's initializer is
                            // part of it (§6.7.8p11): the scalar is its only
                            // subobject, with the outer pair's provenance.
                            let (zero, scalar) = if self.aggregate(target) {
                                (
                                    plan.zero(destination, completion, site.trailing, site.source),
                                    None,
                                )
                            } else {
                                if list.elements.as_slice().is_empty() {
                                    self.empty_atomic_initializer(target, init.source_vectors);
                                    plan.empty_scalar(
                                        destination,
                                        site.bits.is_some(),
                                        init.source_vectors,
                                    );
                                }
                                (
                                    PlanBuilder::NO_SCOPE,
                                    Some(Site {
                                        scalar_source: Some(
                                            site.scalar_source.unwrap_or(site.source),
                                        ),
                                        braced: true,
                                        ..site
                                    }),
                                )
                            };
                            let container = self.plan_container(&site, target);
                            let current = self.scratch.alloc(Current {
                                container:  target,
                                index:      self.first_subobject(target),
                                parent:     None,
                                root_index: 0,
                                at:         container,
                                elided:     None,
                            });
                            work.push(InitWork::List(ListWork {
                                root: target,
                                list,
                                position: 0,
                                cursor: current,
                                infer: std::ptr::eq(init, initializer),
                                base: node,
                                container,
                                zero,
                                close: 0,
                                scalar,
                                pending: None,
                                last_written: 0,
                            }));
                        },
                    }
                },
                | InitWork::List(task) => {
                    let ListWork {
                        root,
                        list,
                        position,
                        cursor,
                        infer,
                        base,
                        container,
                        zero,
                        close,
                        scalar,
                        last_written,
                        ..
                    } = task;
                    // The previous element is checked, with every range
                    // designator it repeated over.
                    plan.close_repeats(close);
                    // So are the subobjects whose braces it left out.
                    self.complete_elided(&task);
                    let Some(element) = list.elements.as_slice().get(position) else {
                        plan.close_zero(zero);
                        continue;
                    };
                    // `written` is where this element was written, if it was.
                    let next_task = |cursor, close, written: Option<&'s Current<'s>>| {
                        InitWork::List(ListWork {
                            position: position + 1,
                            cursor,
                            close,
                            pending: written,
                            last_written: written.map_or(last_written, |_| position),
                            ..task
                        })
                    };
                    let source = scalar.map_or(element.source_vectors, |site| site.source);
                    let mut cursor = *cursor;
                    // The step of the designation's last range designator
                    // and its lower bound: the element writes every element
                    // of that range (an earlier range, its last).
                    let mut range = None;
                    // Where writes inside each designated subobject begin.
                    let mut starts = ArenaVec::new_in(self.scratch);
                    // The range designators whose elements the plan repeats
                    // this element's operations for.
                    let mut repeats = 0;
                    if let Some(designation) = element.designation {
                        let mut selected = root;
                        let mut selected_at = container;
                        let mut parent = None;
                        let mut valid = true;
                        let mut unknown_designator = false;
                        // The designator that names a flexible array member,
                        // the member, and the cursor at it.
                        let mut flexible_designator = None;
                        let mut depth = 0_usize;
                        let designators = designation.designators.as_slice();
                        for (ordinal, designator) in designators.iter().enumerate() {
                            // A member of an anonymous member is reached
                            // through that member (C11 §6.7.2.1p13).
                            let mut path = ArenaVec::new_in(self.scratch);
                            let mut lower = None;
                            self.report_old_style_designator(designator.kind);
                            let index = match designator.kind {
                                | DesignatorType::Array(expression) => {
                                    let info = self.expression_info(expression.expression());
                                    unknown_designator |= self.types.unanalyzed(info.ty);
                                    if matches!(
                                        self.types.nodes[selected.index],
                                        TypeKind::Array(..)
                                    ) {
                                        self.designator_index(expression.expression())
                                    } else {
                                        None
                                    }
                                },
                                | DesignatorType::Field(name) | DesignatorType::GnuField(name) =>
                                    if let TypeKind::Tag(id) = self.types.nodes[selected.index]
                                        && let Some(&index) =
                                            self.member_indices.get(&(id, name.name))
                                        && let Some(field) =
                                            self.types.tags[id].fields.get().get(index)
                                    {
                                        path.extend(field.path.iter().map(|i| i as u64));
                                        path.pop()
                                    } else {
                                        None
                                    },
                                // GNU Designated Initializers: both inclusive
                                // endpoints are integer constant expressions.
                                // All elements have the same type; checking the
                                // last also validates the bound and
                                // continuation. <https://gcc.gnu.org/onlinedocs/gcc/Designated-Inits.html>
                                | DesignatorType::Range(range) => {
                                    let lower_info = self.expression_info(range.lower.expression());
                                    let upper = self.expression_info(range.upper.expression());
                                    unknown_designator |= self.types.unanalyzed(lower_info.ty)
                                        || self.types.unanalyzed(upper.ty);
                                    match (
                                        self.designator_index(range.lower.expression()),
                                        self.designator_index(range.upper.expression()),
                                    ) {
                                        | (Some(lower_index), Some(upper_index))
                                            if lower_index <= upper_index
                                                && matches!(
                                                    self.types.nodes[selected.index],
                                                    TypeKind::Array(..)
                                                ) =>
                                        {
                                            lower = Some(lower_index);
                                            Some(upper_index)
                                        },
                                        | _ => None,
                                    }
                                },
                                | DesignatorType::Error => {
                                    valid = false;
                                    break;
                                },
                            };
                            let Some(index) = index else {
                                valid = false;
                                break;
                            };
                            path.push(index);
                            let steps = path.len();
                            for (step, &index) in path.iter().enumerate() {
                                #[cfg(test)]
                                self.review_step(3);
                                let Some(child) = self.subobject(selected, index) else {
                                    valid = false;
                                    break;
                                };
                                cursor = Current {
                                    container: selected,
                                    index,
                                    parent,
                                    root_index: parent
                                        .map_or(index, |p: &Current<'_>| p.root_index),
                                    at: selected_at,
                                    elided: None,
                                };
                                if flexible_designator.is_none()
                                    && let Some(member) = self.flexible_member(selected, index)
                                {
                                    flexible_designator = Some((ordinal, member, cursor));
                                }
                                self.plan_container_entry(
                                    plan,
                                    &cursor,
                                    zero,
                                    designator.source_vectors,
                                );
                                if let Some(lower) = lower {
                                    match self.subobject_stride(selected) {
                                        | Some(stride) => plan.open_repeat(lower, index, stride),
                                        | None => plan.invalidate(),
                                    }
                                    repeats += 1;
                                }
                                match self.plan_child(selected, &selected_at, index, child) {
                                    | Some(at) => selected_at = at,
                                    | None => plan.invalidate(),
                                }
                                parent = Some(&*self.scratch.alloc(cursor));
                                selected = child;
                                depth += 1;
                                starts.push(if step + 1 < steps {
                                    designator.source_vectors
                                } else {
                                    designators
                                        .get(ordinal + 1)
                                        .map_or(element.initializer.source_vectors, |next| {
                                            next.source_vectors
                                        })
                                });
                            }
                            if !valid {
                                break;
                            }
                            if let Some(lower) = lower {
                                range = Some((depth - 1, lower));
                            }
                        }
                        if !valid {
                            unmodeled |= unknown_designator;
                            if !unknown_designator
                                && !designation.recovered
                                && !designation
                                    .designators
                                    .iter()
                                    .any(|d| matches!(d.kind, DesignatorType::Error))
                            {
                                self.error(
                                    SemanticErrorKind::InvalidDesignator,
                                    designation.source_vectors,
                                    None,
                                    None,
                                );
                            }
                            work.push(next_task(self.scratch.alloc(cursor), repeats, None));
                            continue;
                        }
                        // As in GCC and Clang, a designator may name a
                        // flexible array member, and only a brace-enclosed
                        // list or a string literal initializes it there.
                        // Clang refuses a designator that leads further, into
                        // an element of the member. GCC accepts one into a
                        // static object's own member, at the outermost level
                        // (`{ .b[2] = 'a' }`), which then extends the member
                        // as an element of its own list would; elsewhere GCC
                        // refuses it too ("in a nested context", "non-static
                        // initialization").
                        // GNU extension: GCC manual, "Arrays of Length Zero".
                        // <https://gcc.gnu.org/onlinedocs/gcc/Zero-Length.html>
                        if let Some((at, _, at_member)) = flexible_designator
                            && designators.len() > at + 1
                            && static_object
                            && infer
                            && at_member.parent.is_none()
                            && at_member.container.index == ty.index
                            && self.context.configuration.compiler_identity()
                                == crate::configuration::CompilerIdentity::Gcc
                        {
                            filling = true;
                            self.enter_flexible_array(true, false, element.source_vectors);
                        } else if let Some((at, member, at_member)) = flexible_designator
                            && self.flexible_designation(designators, at, member, element)
                        {
                            work.push(next_task(
                                self.scratch.alloc(self.advance_current(at_member)),
                                repeats,
                                None,
                            ));
                            continue;
                        }
                    }
                    let Some(mut target) = self.subobject(cursor.container, cursor.index) else {
                        if self.excess_element(cursor.container, element.source_vectors) {
                            self.hold_excess(writes, list.elements.as_slice().get(position..));
                            plan.close_zero(zero);
                        } else {
                            work.push(next_task(self.scratch.alloc(cursor), repeats, None));
                        }
                        continue;
                    };
                    if infer {
                        count = count.max(cursor.root_index.saturating_add(1));
                    }
                    let mut own_flexible = false;
                    if self
                        .flexible_member(cursor.container, cursor.index)
                        .is_some()
                    {
                        // Only the object's own list reaches its structure's
                        // member at the outermost level.
                        let own =
                            infer && cursor.parent.is_none() && cursor.container.index == ty.index;
                        own_flexible = static_object
                            && (own
                                || self.nested_flexible_string(
                                    target,
                                    &cursor,
                                    element.initializer,
                                ));
                        filling |= own_flexible;
                        let empty = matches!(
                            element.initializer.kind,
                            InitializerType::InitializerList(list)
                                if list.elements.as_slice().is_empty()
                        );
                        self.enter_flexible_array(own_flexible, empty, element.source_vectors);
                    } else if element.designation.is_none() {
                        self.plan_container_entry(plan, &cursor, zero, source);
                    }
                    // Without explicit braces, descend until an expression can
                    // initialize the complete current subobject or a scalar
                    // leaf.
                    let mut no_subobjects = false;
                    if let InitializerType::AssignmentExpression(e) = element.initializer.kind {
                        while self.aggregate(target) && !self.whole_object_expression(target, e) {
                            #[cfg(test)]
                            self.review_step(3);
                            let next_index = self.first_subobject(target);
                            let Some(child) = self.subobject(target, next_index) else {
                                no_subobjects = true;
                                break;
                            };
                            if self.flexible_member(target, next_index).is_some() {
                                self.enter_flexible_array(false, false, element.source_vectors);
                            }
                            cursor = self.plan_descent(
                                plan,
                                cursor,
                                (target, next_index),
                                (zero, position),
                                source,
                            );
                            target = child;
                        }
                    }
                    if no_subobjects && self.gcc_drops_element(target, element.source_vectors) {
                        let next = self.advance_current(cursor);
                        work.push(next_task(self.scratch.alloc(next), repeats, None));
                        continue;
                    }
                    if filling {
                        self.plan_flexible_element(plan, &cursor, ty);
                    }
                    writes.abbreviate(repeats > 1);
                    let (node, context) =
                        self.record_write(writes, base, &cursor, &starts, range, element);
                    // A braced scalar's element initializes the scalar itself.
                    let site = match scalar {
                        | Some(site) => site,
                        | None =>
                            match self.plan_site(cursor.container, &cursor.at, cursor.index, source)
                            {
                                // Brace elision or a designator may have gone
                                // inside the list's own object.
                                | Some(site) => Site {
                                    own_flexible,
                                    braced: cursor.container == root,
                                    ..site
                                },
                                | None => {
                                    plan.invalidate();
                                    Site::root(source)
                                },
                            },
                    };
                    // Clang's context for the element's conversion is the
                    // place of the list that holds it.
                    let site = Site { context, ..site };
                    let next = self.advance_current(cursor);
                    let written = self.written_for_missing_braces(cursor);
                    work.push(next_task(self.scratch.alloc(next), repeats, written));
                    work.push(InitWork::Value(target, element.initializer, node, site));
                },
            }
        }
        if unmodeled {
            return (self.types.unknown(), None);
        }
        let Some(ty) = self.complete_initialized_type(ty, initializer, count, before) else {
            return (self.types.unknown(), None);
        };
        if self.semantic_errors != before {
            return (ty, None);
        }
        // Only now is every overriding initializer known (§6.7.8p19).
        let Ok(flexible) = self.resolve_flexible(plan, initializer.source_vectors) else {
            return (self.types.unknown(), None);
        };
        if let Some(plan) = plan.finish(self.types.tu, ty) {
            _ = self
                .initializers
                .plans
                .insert(std::ptr::from_ref(initializer).addr(), plan);
        }
        (ty, flexible)
    }

    /// Plans what the expression `info`, already converted, stores in the
    /// subobject `target` at `site`, and checks a static object's value and
    /// the conversion `cl` warns of; `root` when the expression is the
    /// object's own initializer.
    /// C99: §6.7.8p4, p. 125; PDF p. 137; §6.7.8p13, p. 126; PDF p. 138.
    fn plan_expression_value(
        &mut self,
        plan: &mut PlanBuilder<'tu, 's>,
        target: TypeId,
        info: super::ExpressionInfo<'tu>,
        site: &Site<'s>,
        static_storage: bool,
        root: bool,
    ) {
        self.cl_initializer(target, info, site.cl_target, static_storage);
        let e = info.expression;
        let destination = site.destination(target);
        let bit_field = site.bits.is_some();
        if let Some(bits) = site.bits {
            self.check_bit_field_initializer(e, target, bits.width);
        }
        if !root {
            self.note_braced_element(e, target);
        }
        let reverse = self.reverse_store(site, target);
        // GNU: a static object's compound literal of its type gives it the
        // literal's bytes, so the plan takes the literal from inside the
        // wrappers GCC folds away, fewer of them inside braces, where Clang's
        // evaluator still reads through them.
        let (literal, converted) = if static_storage {
            self.static_literal(target, e, root)
        } else {
            (None, None)
        };
        // C99 §6.7.8p13: a structure or union initialized by an expression
        // of its type is copied whole, as is a static scalar's compound
        // literal of its type (GNU), whose bytes are the literal's own.
        if matches!(
            self.types.nodes[self.types.non_atomic(target).index],
            TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum
        ) || (literal.is_some() && !bit_field && !reverse)
        {
            plan.copy(
                literal.unwrap_or(e),
                destination,
                self.enclosing_unions(site),
                site.trailing,
            );
        } else {
            plan.store(
                literal.or(converted).unwrap_or(e),
                destination,
                site.bits,
                reverse,
                site.scalar_source.unwrap_or(e.source_vectors),
            );
        }
        // GCC cannot emit an address in reverse storage order, so a scalar
        // of a record in that order, a pointer included, takes only an
        // arithmetic constant (`initializer_constant_valid_p` in GCC's
        // `varasm.cc`). GNU extension: GCC manual, "Common Type
        // Attributes", `scalar_storage_order`.
        if static_storage
            && site.reverse
            && info.constant == ConstantClass::Address
            && info.integer.is_none()
        {
            self.error(
                SemanticErrorKind::NonConstantInitializer,
                e.source_vectors,
                None,
                None,
            );
        }
        if let Some(literal) = literal.or(converted) {
            self.check_static_compound_literal(e, literal, root);
        } else if static_storage && let Some((cast, member)) = self.union_cast(e) {
            self.check_static_union_cast(e, cast, member);
        } else if static_storage {
            let comma = if root {
                CommaSite::Root
            } else {
                CommaSite::Element
            };
            self.check_static_initializer(target, info, e, site.bits, comma);
        }
    }

    /// Reports the expression `info` that cannot initialize a `target`: a
    /// void value, or any other that assignment would not convert.
    /// C99: §6.7.8p11, p. 126; PDF p. 138.
    fn invalid_initializer(
        &mut self,
        target: TypeId,
        info: super::ExpressionInfo<'tu>,
        site: SourceVectors,
    ) {
        let (kind, words) = if self.void_value(info.ty) {
            (
                SemanticErrorKind::VoidValueUsed,
                self.void_value_wording(VoidUse::Initialization, target),
            )
        } else {
            (SemanticErrorKind::InvalidInitializer, None)
        };
        self.error(kind, site, words, None);
    }

    /// An initializer of an object with static storage duration is a
    /// constant expression: an arithmetic constant, an address constant or
    /// a null pointer constant fitting the target type.
    /// C99: §6.7.8 paragraph 4, p. 125; PDF p. 137; §6.6 paragraphs 7-9,
    /// pp. 95-96; PDF pp. 107-108.
    fn check_static_initializer(
        &mut self,
        target: TypeId,
        info: super::ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
        bits: Option<BitRange>,
        site: CommaSite,
    ) {
        if let Some(function) = self.functions.current
            && mentions_label_address(e)
        {
            self.function_records[function.id].static_label = true;
        }
        if self.named_constant_initializer(target, info, e) {
            return;
        }
        // Clang's `CheckForConstantInitializer` takes what its evaluator
        // folds, a read of a `const` object included, with no report.
        // C99: §6.6 paragraph 10, p. 96; PDF p. 108.
        // The folded value then passes the checks of a constant's. Clang
        // warns of an undefined operation on an automatic object's value
        // (`-Winteger-overflow`), which bcc does not give; `main`'s refusal
        // stays.
        let info = if info.constant == ConstantClass::None
            && self.arithmetic(target)
            && let Some(value) = self.clang_defined_fold_value(e)
            && self.record_folded_value(e, value)
        {
            self.expression_info(e)
        } else {
            info
        };
        self.report_exceptional_initializer(e, info);
        match self.gcc_comma_initializer(target, info, e, site) {
            | GccComma::Absent => self.check_static_value(target, info, e, bits),
            | GccComma::Refused => self.error(
                SemanticErrorKind::NonConstantInitializer,
                e.source_vectors,
                None,
                None,
            ),
            // GCC's report of the comma follows its check of the value.
            | GccComma::Taken(value) => {
                let errors = self.semantic_errors;
                if let Some(value) = value {
                    let info = self.expression_info(value);
                    self.check_static_value(target, info, value, bits);
                }
                if self.semantic_errors == errors {
                    self.gcc_pedantic_comma("initializer element is not constant", e);
                }
            },
            | GccComma::Folded =>
                self.gcc_pedantic_comma("initializer element is not a constant expression", e),
            | GccComma::Reported => {},
        }
    }

    /// Checks the cast to a union type `cast`, inside the static
    /// initializer `e`, whose operand initializes the member of type
    /// `member`. GCC and Clang accept it as if the member were initialized
    /// in braces, so the operand must be a constant that member accepts,
    /// through nested casts to unions. GCC folds the operand as an
    /// expression, not as an initializer, so it refuses a comma, a compound
    /// literal and the operations [`Self::gcc_leaves_unfolded`] names
    /// ("initializer element is not constant"), and it has no `-pedantic`
    /// report of an undefined or overflowed value there; Clang's evaluator
    /// reads all of them.
    /// GNU extension: GCC manual, "Cast to a Union Type"; C99 §6.6
    /// paragraph 10, p. 96; PDF p. 108 permits other forms of constant
    /// expression. C99: §6.7.8 paragraph 4, p. 125; PDF p. 137; §6.7.8
    /// paragraph 17, pp. 126-127; PDF pp. 138-139.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html>
    fn check_static_union_cast(
        &mut self,
        e: &'tu Expression<'tu>,
        mut cast: &'tu Expression<'tu>,
        mut member: TypeId,
    ) {
        let operand = loop {
            let ExpressionType::Cast {
                operand_expression, ..
            } = cast.kind
            else {
                return;
            };
            match self.union_cast(operand_expression) {
                | Some((inner, ty)) => (cast, member) = (inner, ty),
                | None => break operand_expression,
            }
        };
        let identity = self.context.configuration.compiler_identity();
        let gcc = identity.rules() == crate::configuration::RuleSet::Gcc;
        let mut inner = operand;
        while let ExpressionType::Parenthesized { expression } = inner.kind {
            inner = expression;
        }
        let literal = matches!(inner.kind, ExpressionType::CompoundLiteral { .. });
        if gcc
            && (literal
                || self.evaluates_comma(operand)
                || self.gcc_leaves_unfolded(
                    operand,
                    identity == crate::configuration::CompilerIdentity::Gcc,
                ))
        {
            self.error(
                SemanticErrorKind::NonConstantInitializer,
                e.source_vectors,
                None,
                None,
            );
        } else if literal {
            self.check_static_compound_literal(operand, inner, false);
        } else {
            let info = self.expression_info(operand);
            let errors = self.semantic_errors;
            if !self.named_constant_initializer(member, info, operand) {
                self.check_static_value(member, info, operand, None);
            }
            // As in braces, an address constant cannot initialize a scalar
            // of a union in reverse storage order, a pointer included.
            let union = self.expression_info(cast).ty;
            if self.semantic_errors == errors
                && self.reverse_record(self.types.non_atomic(union))
                && !self.aggregate(member)
                && info.constant == ConstantClass::Address
                && info.integer.is_none()
            {
                self.error(
                    SemanticErrorKind::NonConstantInitializer,
                    e.source_vectors,
                    None,
                    None,
                );
            }
        }
    }

    /// The cast to a union type that `e` is, inside parentheses and
    /// `__extension__`, and the type of the member its operand initializes.
    /// GNU extension: GCC manual, "Cast to a Union Type".
    fn union_cast(&self, mut e: &'tu Expression<'tu>) -> Option<(&'tu Expression<'tu>, TypeId)> {
        loop {
            e = match e.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                | ExpressionType::Cast { .. } => {
                    // Semantic analysis gives a cast an operation type only
                    // for a cast to a union, the member's.
                    let member = self.expression_info(e).operation_type?;
                    return Some((e, member));
                },
                | _ => return None,
            };
        }
    }

    /// Whether GCC leaves an operation in `e` unfolded, as it does outside
    /// an initializer: arithmetic between a real and a complex operand,
    /// whose real one keeps its type domain, which GCC's front end builds
    /// from saved operands, and, while math may trap (`-ftrapping-math`,
    /// its default), a floating division by zero, or an operation that
    /// overflows to an infinity or gives a NaN from operands that are
    /// neither, which raise IEC 60559 exceptions where a constant
    /// expression is evaluated as during execution.
    ///
    /// With `parsed`, for the GCC identity alone, GCC also reads the cast as
    /// constant only when the operand it parsed was (`TREE_CONSTANT`),
    /// before folding: so not when it holds a `?:` whose operands are not
    /// all integer constant expressions, which GCC folds as it builds them,
    /// nor a comparison of floating or complex operands, nor a `&&` or `||`
    /// whose operand is no integer constant. A conversion to another type
    /// folds a `?:` it converts, picking the operand its constant condition
    /// selects (`fold_unary`), though not the condition itself. Without it,
    /// for the TCC and MSVC identities, which take GCC's rules here, the
    /// operand a constant condition selects stands for the `?:`.
    /// C99: §6.3.1.8 paragraph 1, pp. 44-45; PDF pp. 56-57; §F.7.4
    /// paragraph 1, p. 449; PDF p. 461; §6.6 paragraph 6, p. 95; PDF p. 107.
    fn gcc_leaves_unfolded(&self, e: &'tu Expression<'tu>, parsed: bool) -> bool {
        use ExpressionType as E;
        let traps = !self.context.configuration.no_trapping_math();
        let integer_operand = |e: &'tu Expression<'tu>| self.expression_info(e).integer.is_some();
        // An arithmetic operand's type after lvalue conversion.
        let value_type = |e: &'tu Expression<'tu>| {
            self.types
                .non_atomic(self.expression_info(e).ty)
                .unqualified()
        };
        let floating = |e: &'tu Expression<'tu>| {
            let ty = value_type(e);
            self.arithmetic(ty) && self.integer_type(ty).is_none()
        };
        // Each expression, and whether a conversion to another type holds it.
        let mut work = ArenaVec::new_in(self.scratch);
        work.push((e, false));
        while let Some((e, converted)) = work.pop() {
            match e.kind {
                | E::Parenthesized { expression }
                | E::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression: expression,
                } => work.push((expression, converted)),
                | E::Unary {
                    operand_expression, ..
                } => work.push((operand_expression, false)),
                | E::Cast {
                    operand_expression, ..
                } => {
                    let to = self.expression_info(e).ty.unqualified();
                    work.push((operand_expression, to != value_type(operand_expression)));
                },
                | E::Binary {
                    operator: BinaryOperator::LogicalAnd | BinaryOperator::LogicalOr,
                    left_expression,
                    right_expression,
                } if parsed =>
                    if !integer_operand(left_expression) || !integer_operand(right_expression) {
                        return true;
                    },
                | E::Binary {
                    operator,
                    left_expression,
                    right_expression,
                } => {
                    let comparison = matches!(
                        operator,
                        BinaryOperator::Equal
                            | BinaryOperator::NotEqual
                            | BinaryOperator::LessThan
                            | BinaryOperator::LessThanOrEqual
                            | BinaryOperator::GreaterThan
                            | BinaryOperator::GreaterThanOrEqual
                    );
                    if parsed
                        && comparison
                        && (floating(left_expression) || floating(right_expression))
                    {
                        return true;
                    }
                    let arithmetic = matches!(
                        operator,
                        BinaryOperator::Addition
                            | BinaryOperator::Subtraction
                            | BinaryOperator::Multiplication
                            | BinaryOperator::Division
                    );
                    let (left, right) = (
                        self.expression_info(left_expression),
                        self.expression_info(right_expression),
                    );
                    if arithmetic && self.complex_type(left.ty) != self.complex_type(right.ty) {
                        return true;
                    }
                    // An integer operand converts to a finite value.
                    let class = |info: super::ExpressionInfo<'tu>| {
                        info.floating().map_or(
                            (info.integer.is_some_and(Integer::is_zero), false, false),
                            |value| {
                                (
                                    value.real.is_zero(),
                                    value.real.is_infinite(),
                                    value.real.is_nan(),
                                )
                            },
                        )
                    };
                    let result = self.expression_info(e);
                    if arithmetic
                        && traps
                        && let Some(value) = result.floating()
                    {
                        let ((_, left_infinite, left_nan), (right_zero, right_infinite, right_nan)) =
                            (class(left), class(right));
                        if (operator == BinaryOperator::Division && right_zero)
                            || (value.real.is_nan() && !left_nan && !right_nan)
                            || (value.real.is_infinite() && !left_infinite && !right_infinite)
                        {
                            return true;
                        }
                    }
                    // The usual arithmetic conversions convert an operand
                    // of another type.
                    let operand_type = result.ty.unqualified();
                    let converts =
                        |e: &'tu Expression<'tu>| arithmetic && value_type(e) != operand_type;
                    work.push((right_expression, converts(right_expression)));
                    work.push((left_expression, converts(left_expression)));
                },
                | E::Conditional(c) | E::OmittedConditional(c) if parsed => {
                    let condition = self.expression_info(c.condition_expression);
                    let folded = condition.ice
                        && self.expression_info(c.then_expression).ice
                        && self.expression_info(c.else_expression).ice;
                    if folded {
                        continue;
                    }
                    // The condition stays as GCC parsed it.
                    match Self::constant_truth(condition) {
                        | Some(true) if converted => work.push((c.then_expression, true)),
                        | Some(false) if converted => work.push((c.else_expression, true)),
                        | _ => return true,
                    }
                    work.push((c.condition_expression, false));
                },
                | E::Conditional(c) => {
                    match Self::constant_truth(self.expression_info(c.condition_expression)) {
                        | Some(true) => work.push((c.then_expression, false)),
                        | Some(false) => work.push((c.else_expression, false)),
                        | None => {},
                    }
                },
                | _ => {},
            }
        }
        false
    }

    /// Whether `e` is a C23 named constant that initializes a `target`,
    /// which is then constant: one of structure or union type, or one of
    /// pointer type that is null.
    /// C23 (N3220): §6.6 paragraph 9, p. 95; PDF p. 108.
    fn named_constant_initializer(
        &self,
        target: TypeId,
        info: super::ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
    ) -> bool {
        self.constant_place(e).is_some()
            && (!self.scalar_type(target)
                || (self.pointer_target(target).is_some()
                    && info.integer.is_some_and(Integer::is_zero)))
    }

    /// Checks the value `e` gives a static `target`, after GCC's reports of
    /// the initializer's form.
    /// C99: §6.7.8 paragraph 4, p. 125; PDF p. 137; §6.6 paragraphs 7-9,
    /// pp. 95-96; PDF pp. 107-108.
    fn check_static_value(
        &mut self,
        target: TypeId,
        info: super::ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
        bits: Option<BitRange>,
    ) {
        let bit_width = bits.map(|bits| bits.width);
        let bit_field = bits.is_some();
        let folds = self.context.configuration.folds_exceptional_constants();
        let boolean = self.converts_by_truth(target);
        // An address's truth converts without a relocation (C99 §6.3.1.2p1).
        if folds
            && boolean
            && info.integer.is_none()
            && (self.pointer_like(info) || info.constant == ConstantClass::Address)
        {
            if !self.boolean_address_initializer(e) {
                self.error(
                    SemanticErrorKind::NonConstantInitializer,
                    e.source_vectors,
                    None,
                    None,
                );
            }
            return;
        }
        // C99 §6.6p10: what an address's truth decides is a constant here.
        let mut info = info;
        if folds
            && info.constant != ConstantClass::Arithmetic
            && info.constant != ConstantClass::Address
            && self.integer_type(info.ty).is_some()
            && let Some(value) = self.folded_address_value(e, 0)
            && let Some(&index) = self.expression_indices.get(&std::ptr::from_ref(e).addr())
        {
            let record = &mut self.expressions[index];
            record.integer = Some(value);
            record.constant = ConstantClass::Arithmetic;
            record.folding = ConstantFolding::Address;
            info = *record;
        }
        let overflow = self.static_float_conversion(target, info, e, bit_width)
            || info.folding == ConstantFolding::Overflow;
        if overflow
            && self.context.configuration.float_conversion_rules()
                == crate::configuration::RuleSet::Gcc
        {
            self.group_diagnostic(
                crate::configuration::DiagnosticGroup::PedanticOverflow,
                SemanticErrorKind::PedanticOverflow,
                e.source_vectors,
                None,
                None,
            );
        } else if overflow && bit_field {
            // Clang's evaluator gives up on the undefined conversion, once
            // per initializer, and its code generation emits no bit-field
            // without a value.
            if std::mem::replace(&mut self.bit_field_overflowed, self.initializer_checks)
                != self.initializer_checks
            {
                self.error(
                    SemanticErrorKind::NonConstantInitializer,
                    e.source_vectors,
                    None,
                    None,
                );
            }
            return;
        }
        let address = info.constant == ConstantClass::Address
            || (info.static_address
                && matches!(
                    self.types.nodes[info.ty.index],
                    TypeKind::Array(..) | TypeKind::Function { .. }
                ));
        // C99 §6.3.1.2p1 and §6.6p7: address constants initialize bool,
        // including C11 atomic bool, and a GNU hardbool type.
        let valid = if (self.truth_type(target) || self.takes_pointer_truth(target)) && address {
            true
        } else if self.arithmetic(target) {
            (info.constant == ConstantClass::Arithmetic
                && (info.integer.is_some()
                    || info.floating().is_some()
                    || info.binary128().is_some()
                    || info.decimal().is_some()
                    || info.unfolded_binary128))
                // GNU extension: GCC "Labels as
                // Values"; as in Clang, not into a
                // bit-field.
                || (info.constant == ConstantClass::LabelDifference
                    && !bit_field
                    && self.label_difference_fits(target, info.ty))
                || (address && self.pointer_width_integer(target))
        } else {
            address
                || self.null_pointer_constant(info)
                || (matches!(
                    self.types.nodes[self.types.non_atomic(target).index],
                    TypeKind::Pointer(_)
                ) && (info.ice || info.folding.exceptional())
                    && info.integer.is_some())
        };
        if !valid {
            self.error(
                if info.constant == ConstantClass::Arithmetic
                    && !self.context.configuration.folds_exceptional_constants()
                {
                    SemanticErrorKind::ConstantOverflow
                } else {
                    SemanticErrorKind::NonConstantInitializer
                },
                e.source_vectors,
                None,
                None,
            );
        }
    }

    /// Folds the conversion of the floating constant `e` to the integer
    /// type `target` of a static object, out of the integer's range, to the
    /// value its identity's compiler stores, which lowering then writes:
    /// GCC (`convert_and_check`) saturates to the bit-field's own width
    /// (`100.0` stores 7 in a 4-bit `int`) and warns under `-Woverflow`;
    /// Clang saturates to the declared type, whose low bits a bit-field
    /// keeps, and warns only for a literal (`-Wliteral-conversion`, in
    /// [`Self::literal_conversion_warning`]). Returns whether the value was
    /// out of range. The behavior is undefined in C.
    /// C99: §6.3.1.4 paragraph 1, p. 43; PDF p. 55; §6.7.8 paragraph 4,
    /// p. 125; PDF p. 137.
    fn static_float_conversion(
        &mut self,
        target: TypeId,
        info: super::ExpressionInfo<'tu>,
        e: &'tu Expression<'tu>,
        bit_width: Option<u32>,
    ) -> bool {
        use super::super::preprocessing::FloatTokenType;
        let value = match (info.floating(), info.binary128()) {
            | (Some(value), _) => FloatTokenType::LongDouble(value.real),
            | (_, Some(value)) => FloatTokenType::Float128(value.real),
            | _ => return false,
        };
        if info.integer.is_some() || self.integer_type(info.ty).is_some() {
            return false;
        }
        let gcc = self.context.configuration.float_conversion_rules()
            == crate::configuration::RuleSet::Gcc;
        let Some((stored, true)) =
            self.saturated_float_cast(target, value, bit_width.filter(|_| gcc))
        else {
            return false;
        };
        if let Some(&index) = self.expression_indices.get(&std::ptr::from_ref(e).addr()) {
            self.expressions[index].integer = Some(stored);
        }
        if gcc {
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "overflow in conversion from `{}` to `{}` changes value to {}",
                self.conversion_spelling(info.ty),
                self.conversion_spelling(target),
                self.wide.display(stored)
            );
            let text = self.context.string_cache.intern(text);
            self.group_diagnostic(
                crate::configuration::DiagnosticGroup::Overflow,
                SemanticErrorKind::FloatOverflow(text),
                e.source_vectors,
                None,
                None,
            );
        }
        true
    }

    /// The compound literal whose bytes `e` gives a static object or
    /// element of type `target`, and else the arithmetic literal of another
    /// type whose value GCC converts to an element's type. The initializer
    /// is `whole` when it is the object's own, without braces; inside
    /// braces GCC peels fewer wrappers, where Clang's evaluator still reads
    /// through them.
    /// GNU extension: GCC manual, "Compound Literals".
    fn static_literal(
        &mut self,
        target: TypeId,
        e: &'tu Expression<'tu>,
        whole: bool,
    ) -> (Option<&'tu Expression<'tu>>, Option<&'tu Expression<'tu>>) {
        let peel = if whole || self.context.configuration.folds_compound_literals() {
            Peel::Whole
        } else {
            Peel::Element
        };
        let literal = self.whole_compound_literal(target, e, peel);
        let converted = if whole || literal.is_some() {
            None
        } else {
            self.converted_element_literal(target, e)
        };
        (literal, converted)
    }

    /// The storage duration of the compound literal `e` and whether it is
    /// `register`, as for an object its storage-class specifiers declare in
    /// the literal's scope: static at file scope or with `static`, thread
    /// with `thread_local`, else automatic. A file-scope `register` literal
    /// and a block-scope `thread_local` one without `static` break the
    /// constraints on such a declaration.
    /// C23 (N3220): §6.5.3.6 paragraphs 4 and 7, p. 79; PDF p. 92;
    /// §6.7.2 paragraph 3, p. 99; PDF p. 112; §6.9 paragraph 2.
    pub(super) fn literal_storage(
        &mut self,
        e: &'tu Expression<'tu>,
        type_name: &'tu crate::translation_phases::parsing::declaration_syntax::TypeName<'tu>,
    ) -> (Duration, bool) {
        use crate::translation_phases::parsing::syntax::StorageClass;
        let specifiers = type_name.declaration_specifiers;
        let file = self.scope == 0;
        let thread = self.thread_storage(specifiers.extensions);
        let register = specifiers.storage_class == Some(StorageClass::Register);
        let static_class = specifiers.storage_class == Some(StorageClass::Static);
        if file && register {
            self.error(
                SemanticErrorKind::InvalidStorage,
                e.source_vectors,
                None,
                None,
            );
        } else if !file && thread && !static_class {
            self.error(
                SemanticErrorKind::ThreadLocalBlockScope,
                e.source_vectors,
                None,
                None,
            );
        }
        let duration = if thread {
            Duration::Thread
        } else if file || static_class {
            Duration::Static
        } else {
            Duration::Automatic
        };
        (duration, register && !file)
    }

    /// Checks the compound literal `literal`, which
    /// [`Self::whole_compound_literal`] found in `e`, as the initializer of a
    /// static object, which GCC and Clang accept as if its braced list were
    /// written in its place. GCC reports it under `-pedantic` ("initializer
    /// element is not constant"); Clang, whose evaluator reads the literal,
    /// reports nothing, even under `-pedantic-errors`. Each value the
    /// literal's plan stores is checked against its destination as the
    /// static object's own would be. A literal in a block is an automatic
    /// object (§6.5.2.5p6), so neither it nor an array literal nested in it
    /// gives an address constant (§6.6p9).
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.6 paragraph
    /// 10, p. 96; PDF p. 108 permits other forms of constant expression;
    /// §6.5.2.5 paragraph 6, p. 75; PDF p. 87.
    fn check_static_compound_literal(
        &mut self,
        e: &'tu Expression<'tu>,
        literal: &'tu Expression<'tu>,
        root: bool,
    ) {
        // A literal whose list was refused has no plan, and GCC says no
        // more about it.
        let refused = matches!(
            literal.kind,
            ExpressionType::CompoundLiteral { initializer, .. }
                if self.initializers.plan(initializer).is_none()
        );
        // C23 §6.6p9: a `constexpr` literal is a compound literal constant.
        if !refused
            && !self.context.configuration.folds_compound_literals()
            && self.constant_place(literal).is_none()
        {
            self.report_extension(
                crate::configuration::Feature::ConstantCompoundLiteral,
                "compound literal as a constant initializer",
                e.source_vectors,
            );
        }
        if let ExpressionType::CompoundLiteral { initializer, .. } = literal.kind {
            // GCC read a block's scalar literal as no constant, and judges
            // its value as the static object's own initializer.
            let block_scalar = root
                && self.scopes[self.scope].kind != ScopeKind::File
                && self.scalar_type(self.expression_info(literal).ty);
            let site = if block_scalar {
                CommaSite::BlockLiteral
            } else {
                CommaSite::Element
            };
            self.check_static_plan(initializer, site);
        }
    }

    /// Copies the compound literal of array type, possibly parenthesized,
    /// that initializes the array `target` at `site` as if its braced list
    /// were written in its place, and returns the number of elements it
    /// has, which completes an array of unknown size. GCC requires static
    /// storage, and rejects an automatic array ("array initialized from
    /// non-constant array expression", or "invalid initializer" for a
    /// literal with side effects); Clang accepts any storage, but only a
    /// literal without side effects, and reports the extension under
    /// `-Wgnu-compound-literal-initializer`. Any other array expression is
    /// no initializer of an array, which the caller reports.
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.7.8
    /// paragraph 16, p. 126; PDF p. 138.
    fn copy_array_literal(
        &mut self,
        plan: &mut PlanBuilder<'tu, 's>,
        target: TypeId,
        e: &'tu Expression<'tu>,
        site: &Site<'s>,
        static_storage: bool,
    ) -> Option<u64> {
        let (literal, length) = self.matching_array_literal(target, e, true)?;
        let gcc =
            self.context.configuration.array_literal_rules() == crate::configuration::RuleSet::Gcc;
        let side_effects = self.has_side_effects(literal);
        if gcc && !static_storage || !gcc && side_effects {
            // GCC wraps a literal with side effects, which is then no
            // literal ("invalid initializer").
            let kind = if gcc && side_effects {
                SemanticErrorKind::InvalidInitializer
            } else {
                SemanticErrorKind::NonConstantArrayInitializer
            };
            self.error(kind, e.source_vectors, None, None);
        } else if !gcc {
            self.report_extension(
                crate::configuration::Feature::ArrayCompoundLiteral,
                "array initialized from a compound literal",
                e.source_vectors,
            );
        }
        if static_storage {
            self.check_static_compound_literal(e, literal, false);
        }
        let ty = match self.types.nodes[target.index] {
            | TypeKind::Array(element, ArrayBound::Incomplete) => self
                .types
                .intern(TypeKind::Array(element, ArrayBound::Constant(length))),
            | _ => target,
        };
        plan.copy(
            literal,
            site.destination(ty),
            self.enclosing_unions(site),
            site.trailing,
        );
        Some(length)
    }

    /// The compound literal, possibly parenthesized, of an array type that
    /// may initialize the array `target`, and its number of elements. GCC
    /// requires array types compatible once each element type's qualifiers
    /// are dropped (`digest_init` compares main variants). Clang requires
    /// the same element type, and the same bound unless `target`'s is
    /// unknown (`hasCompatibleArrayTypes`). Only the `whole` object's
    /// unknown bound completes from the literal: a flexible array member
    /// inside braces is no array a literal initializes, and neither
    /// compiler accepts one there.
    /// GNU extension: GCC manual, "Compound Literals".
    fn matching_array_literal(
        &mut self,
        target: TypeId,
        e: &'tu Expression<'tu>,
        whole: bool,
    ) -> Option<(&'tu Expression<'tu>, u64)> {
        let TypeKind::Array(target_element, target_bound) = self.types.nodes[target.index] else {
            return None;
        };
        let literal = unparenthesized(e);
        if !matches!(literal.kind, ExpressionType::CompoundLiteral { .. }) {
            return None;
        }
        let ty = self.expression_info(literal).ty;
        let TypeKind::Array(element, ArrayBound::Constant(length)) = self.types.nodes[ty.index]
        else {
            return None;
        };
        let bounds = match target_bound {
            | ArrayBound::Incomplete => whole,
            | ArrayBound::Constant(target_length) => target_length == length,
            | _ => false,
        };
        let compatible = bounds
            && if self.context.configuration.array_literal_rules()
                == crate::configuration::RuleSet::Gcc
            {
                let [a, b] = [target_element, element].map(|ty| self.element_main_variant(ty));
                self.types.composite(a, b).is_some()
            } else {
                target_element == element
            };
        compatible.then_some((literal, length))
    }

    /// `ty` without the qualifiers, `_Atomic` included, of its innermost
    /// element type, which GCC's main variant of an array type drops.
    fn element_main_variant(&mut self, mut ty: TypeId) -> TypeId {
        let mut bounds = ArenaVec::new_in(self.scratch);
        while let TypeKind::Array(element, bound) = self.types.nodes[ty.index] {
            bounds.push(bound);
            ty = element;
        }
        let mut ty = self.types.non_atomic(ty).unqualified();
        while let Some(bound) = bounds.pop() {
            ty = self.types.intern(TypeKind::Array(ty, bound));
        }
        ty
    }

    /// The compound literal whose bytes `e` gives an object of type
    /// `target`: `e` is the literal, possibly parenthesized, and `target` is
    /// a structure or union, or a scalar type compatible with the
    /// literal's, qualifiers aside (GCC rejects `static double d =
    /// (int){3};`). `peel` adds the wrappers GCC's folder removes before
    /// it checks a static initializer; GCC folds no other operator away, so
    /// `(int){3} + 1`, `(int)(double)(int){3}` and `(unsigned)(int){3}` for
    /// an `int` are not literals here.
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.5.3.2
    /// paragraph 4, p. 79; PDF p. 91 (`*&`); §6.5.4 paragraph 4, p. 81;
    /// PDF p. 93 (casts); §6.5.15 paragraph 4, p. 90; PDF p. 102 (`?:`).
    fn whole_compound_literal(
        &mut self,
        target: TypeId,
        e: &'tu Expression<'tu>,
        peel: Peel,
    ) -> Option<&'tu Expression<'tu>> {
        let target = self.types.non_atomic(target);
        let record = matches!(
            self.types.nodes[target.index],
            TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum
        );
        let (e, reference) = self.peel_compound_literal(target, e, peel)?;
        let literal = self.expression_info(e).ty;
        // A GNU vector literal gives a vector object its lanes as a record
        // literal gives a record its members (GCC and Clang).
        let fits = record
            || self.vector_assignment(target, literal)
            || self.compatible_value(literal, target);
        let fits = match reference {
            // Clang reads an atomic literal only as a whole initializer.
            | Some(_) if self.context.configuration.folds_compound_literals() =>
                fits && self.types.non_atomic(literal) == literal,
            | Some(reference) => self.exact_literal_type(e) && literal.index == reference.index,
            | None => fits,
        };
        fits.then_some(e)
    }

    /// The compound literal inside the wrappers `peel` allows around `e`,
    /// the initializer of an object of type `target`, and the reference
    /// type of the outermost cast or `?:` among them, if any.
    fn peel_compound_literal(
        &mut self,
        target: TypeId,
        mut e: &'tu Expression<'tu>,
        peel: Peel,
    ) -> Option<(&'tu Expression<'tu>, Option<TypeId>)> {
        let target = self.types.non_atomic(target);
        let record = matches!(
            self.types.nodes[target.index],
            TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum
        );
        let scalar = !record && self.scalar_type(target);
        if !record && !scalar && self.vector(target).is_none() {
            return None;
        }
        // GCC folds a pair of conversions away only where the literal has
        // exactly the type of the outermost cast or `?:` around it, its
        // reference type, which must be the object's own type, qualifiers
        // aside: it never folds the implicit conversion to the object's
        // type. Clang's evaluator reads through any conversion that keeps
        // the value.
        let clang = self.context.configuration.folds_compound_literals();
        let mut reference: Option<TypeId> = None;
        loop {
            e = match e.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::CompoundLiteral { .. } => break,
                | _ if peel == Peel::Parentheses => return None,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                | ExpressionType::Generic(_) => self.expression_info(e).selected_expression?,
                | ExpressionType::Builtin(builtin)
                    if builtin.keyword == KeywordTokenType::BuiltinChooseExpr =>
                    self.expression_info(e).selected_expression?,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    operand_expression,
                } => {
                    let mut address = operand_expression;
                    while let ExpressionType::Parenthesized { expression } = address.kind {
                        address = expression;
                    }
                    let ExpressionType::Unary {
                        operator: UnaryOperator::AddressOf,
                        operand_expression,
                    } = address.kind
                    else {
                        return None;
                    };
                    operand_expression
                },
                | _ if peel == Peel::Element => return None,
                | ExpressionType::Cast {
                    operand_expression, ..
                } => {
                    let ty = self.expression_info(e).ty;
                    let peeled = match reference {
                        | Some(reference) => self.round_trips(ty, reference),
                        | None if clang => self.round_trips(ty, target),
                        | None => self.compatible_value(ty, target),
                    };
                    if !peeled {
                        return None;
                    }
                    _ = reference.get_or_insert(ty);
                    operand_expression
                },
                | ExpressionType::Conditional(c) => {
                    let ty = self.expression_info(e).ty;
                    if !self.compatible_value(ty, reference.unwrap_or(target)) {
                        return None;
                    }
                    _ = reference.get_or_insert(ty);
                    let condition = self.expression_info(c.condition_expression);
                    if condition.constant != ConstantClass::Arithmetic {
                        return None;
                    }
                    if Self::constant_truth(condition)? {
                        c.then_expression
                    } else {
                        c.else_expression
                    }
                },
                | _ => return None,
            };
        }
        Some((e, reference))
    }

    /// Whether the compound literal `literal` has a type GCC's folder
    /// treats as one cast's: written without a typedef name, qualifiers or
    /// `_Atomic`, so that it is the main variant of its type.
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.7.7
    /// paragraph 3, p. 123; PDF p. 135 (a typedef name only names a type).
    fn exact_literal_type(&self, literal: &'tu Expression<'tu>) -> bool {
        let ExpressionType::CompoundLiteral { type_name, .. } = literal.kind else {
            return false;
        };
        let ty = self.expression_info(literal).ty;
        !matches!(
            type_name.declaration_specifiers.type_specifiers,
            super::super::parsing::declaration_syntax::TypeSpecifiers::TypedefName(_)
        ) && ty.qualifiers.is_empty()
            && !matches!(self.types.nodes[ty.index], TypeKind::Atomic(_))
    }

    /// Whether values of types `a` and `b` have compatible types, atomic
    /// and other qualifiers aside.
    /// C99: §6.2.7 paragraph 1, p. 37; PDF p. 49.
    pub(super) fn compatible_value(&mut self, a: TypeId, b: TypeId) -> bool {
        let [a, b] = [a, b].map(|ty| self.types.non_atomic(ty).unqualified());
        self.types.composite(a, b).is_some()
    }

    /// Whether GCC's folder removes the pair of conversions of a value of
    /// type `value` to `wide` and back, which keeps the value: compatible
    /// types, qualifiers aside; integer or pointer types at least as wide
    /// (`_Bool` is one bit wide); or real floating types at least as wide.
    /// GCC compares the floating types' precision in bits, so it also
    /// removes `(_Float16)(__bf16)`, whose value it then keeps unrounded;
    /// under the Clang identity, whose evaluator converts through `wide`,
    /// `wide`'s significand and exponent range must cover `value`'s.
    /// C99: §6.3.1.3 paragraph 1, p. 43; PDF p. 55; §6.3.1.5 paragraph 1,
    /// p. 44; PDF p. 56; §6.3.2.3 paragraphs 5-6, p. 47; PDF p. 59.
    fn round_trips(&mut self, wide: TypeId, value: TypeId) -> bool {
        if self.compatible_value(wide, value) {
            return true;
        }
        let [wide, value] = [wide, value].map(|ty| self.types.non_atomic(ty).unqualified());
        let width = |ty| {
            if self.pointer_target(ty).is_some() {
                Some(self.types.target.pointer.size * 8)
            } else {
                self.integer_type(ty).map(|(bits, _)| u64::from(bits))
            }
        };
        if let (Some(wide), Some(value)) = (width(wide), width(value)) {
            return wide >= value;
        }
        let format = |ty: TypeId| match self.types.nodes[ty.index] {
            | TypeKind::Scalar(scalar) => self.floating_format(scalar),
            | _ => None,
        };
        let (Some(wide), Some(value)) = (format(wide), format(value)) else {
            return false;
        };
        if self.context.configuration.folds_compound_literals() {
            wide.digits >= value.digits && wide.max_exponent >= value.max_exponent
        } else {
            wide.bits >= value.bits
        }
    }

    /// The format of a real floating type.
    /// C99: §5.2.4.2.2 paragraphs 8-9, pp. 24-25; PDF pp. 36-37.
    fn floating_format(&self, scalar: Scalar) -> Option<FloatingFormat> {
        let format = |digits, max_exponent, bits| FloatingFormat {
            digits,
            max_exponent,
            bits,
        };
        Some(match scalar.representation() {
            | Scalar::Float16 | Scalar::Fp16 => format(11, 16, 16),
            | Scalar::BFloat16 => format(8, 128, 16),
            | Scalar::Float => format(24, 128, 32),
            | Scalar::Double => format(53, 1024, 64),
            | Scalar::LongDouble if self.types.target.long_double_is_double() =>
                format(53, 1024, 64),
            | Scalar::LongDouble => format(64, 16384, 80),
            | Scalar::Float128 => format(113, 16384, 128),
            | _ => return None,
        })
    }

    /// Gives a scalar compound literal of type `info.ty` the value its
    /// initializer stores, converted to its type, where Clang's evaluator
    /// reads it: an arithmetic, non-volatile literal whose one stored value
    /// is an arithmetic constant folds into the expressions around it in
    /// every mode, at file and block scope, so `(int){3} + 1` initializes a
    /// static object and `enum { E = (int){3} }` folds as
    /// `-Wgnu-folding-constant` reports. The literal stays an lvalue and is
    /// no integer constant expression (§6.6p6). GCC folds no read of a
    /// literal; [`Self::whole_compound_literal`] has the forms it accepts.
    /// C99: §6.5.2.5 paragraph 4, p. 75; PDF p. 87 (the literal's value);
    /// implementation latitude of §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(super) fn fold_compound_literal(
        &mut self,
        info: &mut super::ExpressionInfo<'tu>,
        initializer: &'tu Initializer<'tu>,
    ) {
        let ty = info.ty;
        if self.context.configuration.folds_compound_literals()
            && !ty.qualifiers.contains(TypeQualifiers::VOLATILE)
            && self.literal_value(info, initializer)
        {
            info.folding = ConstantFolding::CompoundLiteral;
        }
    }

    /// Gives `info`, an arithmetic, non-atomic compound literal's record,
    /// the value its initializer stores converted to its type, and returns
    /// whether that value is an arithmetic constant; the literal stays no
    /// integer constant expression.
    /// C99: §6.5.2.5 paragraph 4, p. 75; PDF p. 87; §6.7.8 paragraph 11,
    /// p. 126; PDF p. 138.
    fn literal_value(
        &mut self,
        info: &mut super::ExpressionInfo<'tu>,
        initializer: &'tu Initializer<'tu>,
    ) -> bool {
        let ty = info.ty;
        if !self.arithmetic(ty) || self.types.non_atomic(ty) != ty {
            return false;
        }
        let Some(&plan) = self.initializers.plan(initializer) else {
            return false;
        };
        let value = match plan.operations {
            | [
                InitOperation::Store {
                    value,
                    bit_field: None,
                    ..
                },
            ] => self.expression_info(plan.values[value.0 as usize].expression),
            // C23 (N3220) §6.7.11p11: an empty initializer gives zero.
            | [InitOperation::EmptyScalar { .. }] => {
                let mut zero =
                    Self::expression_result(info.expression, self.types.scalar(Scalar::Int));
                zero.integer = Some(Integer::int(0));
                zero.constant = ConstantClass::Arithmetic;
                zero
            },
            | _ => return false,
        };
        if value.constant != ConstantClass::Arithmetic {
            return false;
        }
        self.fold_conversion(info, ty, value);
        info.ice = false;
        info.constant == ConstantClass::Arithmetic
    }

    /// The arithmetic compound literal of another type than `target`'s
    /// that GCC accepts as an element of a static object's braced list,
    /// inside the wrappers [`Peel::Element`] allows: GCC takes the value
    /// the literal's own initializer gives it and converts that to the
    /// element's type (`static double a[1] = { (int){1} };`), unlike a
    /// whole initializer; Clang's evaluator converts it too, also through
    /// `*&`. The literal's record gets that value, which lowering stores as
    /// the element's.
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.7.8
    /// paragraph 11, p. 126; PDF p. 138.
    fn converted_element_literal(
        &mut self,
        target: TypeId,
        e: &'tu Expression<'tu>,
    ) -> Option<&'tu Expression<'tu>> {
        if !self.arithmetic(target) {
            return None;
        }
        let (literal, None) = self.peel_compound_literal(target, e, Peel::Element)? else {
            return None;
        };
        let ExpressionType::CompoundLiteral { initializer, .. } = literal.kind else {
            return None;
        };
        let key = std::ptr::from_ref(literal).addr();
        let &index = self.expression_indices.get(&key)?;
        let mut info = self.expressions[index];
        if !self.literal_value(&mut info, initializer) {
            return None;
        }
        self.expressions[index] = info;
        Some(literal)
    }

    /// Applies [`Self::check_static_initializer`] to every value the plan
    /// of a compound literal's `initializer` stores, and descends into the
    /// compound literals it copies. A literal without a plan was rejected,
    /// with its own diagnostics, or is unmodeled and refused by lowering.
    fn check_static_plan(&mut self, initializer: &'tu Initializer<'tu>, site: CommaSite) {
        let Some(&plan) = self.initializers.plan(initializer) else {
            return;
        };
        for operation in plan.operations {
            match *operation {
                | InitOperation::Store {
                    value,
                    destination,
                    bit_field,
                    ..
                } => {
                    let e = plan.values[value.0 as usize].expression;
                    let info = self.expression_info(e);
                    self.check_static_initializer(destination.ty, info, e, bit_field, site);
                },
                | InitOperation::Copy {
                    value, destination, ..
                } => {
                    let e = plan.values[value.0 as usize].expression;
                    // A static plan already copies the literal itself; an
                    // automatic one copies its expression as written.
                    if let Some(nested) =
                        self.whole_compound_literal(destination.ty, e, Peel::Parentheses)
                        && let ExpressionType::CompoundLiteral { initializer, .. } = nested.kind
                    {
                        self.check_static_plan(initializer, CommaSite::Element);
                    } else if let Some((cast, member)) = self.union_cast(e) {
                        self.check_static_union_cast(e, cast, member);
                    } else {
                        let info = self.expression_info(e);
                        self.check_static_initializer(
                            destination.ty,
                            info,
                            e,
                            None,
                            CommaSite::Element,
                        );
                    }
                },
                | InitOperation::Zero { .. }
                | InitOperation::Select { .. }
                | InitOperation::String { .. }
                | InitOperation::Repeat { .. }
                | InitOperation::EmptyScalar { .. }
                | InitOperation::Unmodeled { .. } => {},
            }
        }
    }

    /// The object type an initializer completes: an array of unknown size
    /// gets `count` elements. `None` after an error that leaves the type
    /// incomplete or too large, which retains no plan.
    /// C99: §6.7.8 paragraph 22, p. 127; PDF p. 139.
    fn complete_initialized_type(
        &mut self,
        ty: TypeId,
        initializer: &'tu Initializer<'tu>,
        count: u64,
        before: usize,
    ) -> Option<TypeId> {
        Some(
            if let TypeKind::Array(element, ArrayBound::Incomplete) = self.types.nodes[ty.index] {
                if count == 0 {
                    if self.semantic_errors > before {
                        return None;
                    }
                    // An empty list gives an array of unknown size no
                    // elements: GCC and Clang complete it as a zero-length
                    // array, which C forbids (C99 §6.7.5.2p1, p. 116; PDF
                    // p. 128; N3220 §6.7.11p4).
                    // GNU extension: GCC manual, "Arrays of Length Zero".
                    // GCC refuses it only while its `pedantic` flag is set
                    // (`complete_array_type` in `c-common.cc`), so neither
                    // without `-pedantic` nor inside `__extension__`, which
                    // clears the flag over its operand or the declaration
                    // it marks. A pragma that silences the `-Wpedantic`
                    // reports leaves the flag set, and the refusal with it.
                    if self.context.configuration.compiler_extensions()
                        && self.context.configuration.compiler_identity().rules()
                            == crate::configuration::RuleSet::Gcc
                        && self
                            .context
                            .gcc_pedantic_at(initializer.source_vectors, self.under_extension())
                    {
                        // Though GCC 14's words here are its own.
                        self.compiler_refusal(
                            "zero or negative size array",
                            initializer.source_vectors,
                        );
                        return None;
                    }
                    self.report_extension(
                        crate::configuration::Feature::ZeroLengthArrays,
                        "zero-length array",
                        initializer.source_vectors,
                    );
                }
                // C99 §6.7.8p22, p. 127; PDF p. 139: completion produces an
                // object type subject to the same size limit as a declared
                // bound.
                if !self.validate_array_size(element, i128::from(count), initializer.source_vectors)
                {
                    return None;
                }
                self.types
                    .intern(TypeKind::Array(element, ArrayBound::Constant(count)))
            } else {
                ty
            },
        )
    }

    /// Only the root array of unknown size (`root`) and a flexible array
    /// member the initializer may fill are completed by their initializers;
    /// any other flexible array member takes only an empty list, which
    /// stores nothing.
    /// GNU extension: GCC manual, "Arrays of Length Zero".
    fn completion(&self, target: TypeId, root: bool, site: &Site<'_>) -> Completion {
        if !matches!(
            self.types.nodes[target.index],
            TypeKind::Array(_, ArrayBound::Incomplete)
        ) {
            Completion::Complete
        } else if root {
            Completion::Root
        } else if site.own_flexible {
            Completion::Flexible
        } else {
            Completion::Skip
        }
    }

    /// Reports the subobjects whose braces were left out that `task`'s list
    /// completed before its element: those the previous element's advance
    /// left, and when the element has a designator or the list has ended,
    /// all that remain ([`Self::missing_braces`]).
    /// C99: §6.7.8 paragraph 20, p. 127; PDF p. 139.
    fn complete_elided(&mut self, task: &ListWork<'tu, 's>) {
        if !self.missing_braces_may_warn() {
            return;
        }
        if let Some(written) = task.pending {
            self.missing_braces(task.list, written, Some(task.cursor), task.last_written);
        }
        if task
            .list
            .elements
            .as_slice()
            .get(task.position)
            .is_none_or(|element| element.designation.is_some())
        {
            self.missing_braces(task.list, task.cursor, None, task.last_written);
        }
    }

    /// Clang's `-Wmissing-braces` for each subobject of `list`'s object
    /// that brace elision entered at `from`, innermost first, that `to` no
    /// longer holds (all of them without `to`): its elements, from the one
    /// that entered it to the element at `final_position`, initialize an array
    /// or a structure or union whose braces were left out. Clang warns at the
    /// first with their range underlined, and suggests the braces. A list
    /// that is `{0}` alone warns of none, and neither does the only member
    /// of a structure or union (`InitListChecker::CheckImplicitInitList`
    /// and `isIdiomaticBraceElisionEntity` in `SemaInit.cpp`;
    /// `warn_missing_braces` in `DiagnosticSemaKinds.td`). GCC's form of the
    /// warning is not modeled.
    /// C99: §6.7.8 paragraph 20, p. 127; PDF p. 139.
    fn missing_braces(
        &mut self,
        list: &'tu BracedInitializerList<'tu>,
        from: &Current<'s>,
        to: Option<&Current<'s>>,
        final_position: usize,
    ) {
        if self.idiomatic_zero(list) {
            return;
        }
        let elements = list.elements.as_slice();
        let depth = |mut current: &Current<'_>| {
            let mut depth = 0_usize;
            while let Some(parent) = current.parent {
                current = parent;
                depth += 1;
            }
            depth
        };
        // The two paths are walked together, each level of `from` beside
        // the level of `to` at its depth, so that a deep path costs no more
        // than its length.
        let mut level = Some((from, depth(from)));
        let mut open = to.map(|to| (to, depth(to)));
        while let Some((current, at)) = level {
            level = current.parent.map(|parent| (parent, at - 1));
            while let Some((other, other_at)) = open
                && other_at > at
            {
                open = other.parent.map(|parent| (parent, other_at - 1));
            }
            let Some(opener) = current.elided else {
                continue;
            };
            let still_open = open
                .is_some_and(|(other, other_at)| other_at == at && other.elided == Some(opener));
            let only_member = current.parent.is_some_and(|parent| {
                matches!(
                    self.types.nodes[parent.container.index],
                    TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum
                        && self.types.tags[id].members.get().len() == 1
                )
            });
            if still_open || only_member || self.vector(current.container).is_some() {
                continue;
            }
            let (Some(first), Some(closer)) = (elements.get(opener), elements.get(final_position))
            else {
                continue;
            };
            let range = self
                .context
                .range_through(first.initializer.source_vectors, closer.source_vectors);
            let group = crate::configuration::DiagnosticGroup::MissingBraces;
            let name = self
                .context
                .string_cache
                .intern("suggest braces around initialization of subobject");
            // The range, which Clang underlines from its caret on, is drawn
            // as the operands are, each end a macro wrote at the invocation.
            let site = crate::translation_phases::Context::first_token_vector(
                first.initializer.source_vectors,
            );
            self.with_highlights([range, SourceVectors::default()], |analyzer| {
                analyzer.group_diagnostic(
                    group,
                    SemanticErrorKind::ValueWarning(group),
                    site,
                    Some(name),
                    None,
                );
            });
        }
    }

    /// Where an element was written, kept for [`Self::complete_elided`]
    /// only when `-Wmissing-braces` may report anything.
    fn written_for_missing_braces(&self, cursor: Current<'s>) -> Option<&'s Current<'s>> {
        self.missing_braces_may_warn()
            .then(|| &*self.scratch.alloc(cursor))
    }

    /// Whether `-Wmissing-braces` may report anything, as only Clang's
    /// rules do: the command line turns it on, or a diagnostic pragma may.
    /// Without it, brace elision is not followed for the warning.
    fn missing_braces_may_warn(&self) -> bool {
        self.context.configuration.compiler_identity().rules()
            == crate::configuration::RuleSet::Clang
            && (self.context.has_diagnostic_pragmas()
                || self
                    .context
                    .configuration
                    .diagnostic_severity(crate::configuration::DiagnosticGroup::MissingBraces)
                    .is_some())
    }

    /// Whether `list` is `{0}`, Clang's idiom for a zeroed object, which no
    /// brace elision inside it warns of: its one element, without a
    /// designator, is the integer constant `0`, which may be spelled in any
    /// base or with any suffix but not in parentheses
    /// (`InitListExpr::isIdiomaticZeroInitializer` in `Expr.cpp`).
    fn idiomatic_zero(&self, list: &BracedInitializerList<'tu>) -> bool {
        let [element] = list.elements.as_slice() else {
            return false;
        };
        element.designation.is_none()
            && matches!(
                element.initializer.kind,
                InitializerType::AssignmentExpression(e)
                    if matches!(
                        e.kind,
                        ExpressionType::Constant(
                            crate::translation_phases::parsing::syntax::Constant::Integer(_)
                        )
                    ) && self.expression_info(e).integer.is_some_and(Integer::is_zero)
            )
    }

    /// Tells `plan` that an element is written at `cursor` if that is in a
    /// flexible array member of an object of type `root`, which the member's
    /// own list or brace elision reached: the member is then on the
    /// cursor's path, and the element extends it.
    fn plan_flexible_element(
        &self,
        plan: &mut PlanBuilder<'tu, 's>,
        cursor: &Current<'s>,
        root: TypeId,
    ) {
        let mut path = Some(cursor);
        while let Some(current) = path {
            if current.container.index != root.index
                && let TypeKind::Array(element, ArrayBound::Incomplete) =
                    self.types.nodes[current.container.index]
            {
                plan.flexible_element(current.at.offset, element, current.index.saturating_add(1));
                break;
            }
            path = current.parent;
        }
    }

    /// Brace elision descends from `cursor` into its subobject `container`,
    /// whose subobject `index` the element at `position` of its list
    /// initializes next, within the list's zero scope `zero`. A vector's
    /// lanes are placed as an array's elements are, as GCC and Clang
    /// initialize them. `source` is the element's provenance.
    /// C99: §6.7.8 paragraph 20, p. 127; PDF p. 139.
    fn plan_descent(
        &self,
        plan: &mut PlanBuilder<'tu, 's>,
        cursor: Current<'s>,
        (container, index): (TypeId, u64),
        (zero, position): (u32, usize),
        source: SourceVectors,
    ) -> Current<'s> {
        let at = self
            .plan_child(cursor.container, &cursor.at, cursor.index, container)
            .unwrap_or_else(|| {
                plan.invalidate();
                cursor.at
            });
        let cursor = Current {
            container,
            index,
            parent: Some(self.scratch.alloc(cursor)),
            root_index: cursor.root_index,
            at,
            elided: Some(position),
        };
        self.plan_container_entry(plan, &cursor, zero, source);
        cursor
    }

    /// The checker's current subobject is subobject `cursor.index` of
    /// `cursor.container`: if that is a union, the element selects that
    /// member (§6.7.8p17), within the list whose zero scope is `zero`.
    fn plan_container_entry(
        &self,
        plan: &mut PlanBuilder<'tu, 's>,
        cursor: &Current<'s>,
        zero: u32,
        source: SourceVectors,
    ) {
        let destination = Subobject {
            offset: cursor.at.offset,
            ty:     cursor.container.qualified(cursor.at.qualifiers),
        };
        if self.union_type(cursor.container) {
            plan.select(destination, cursor.index, zero, cursor.at.trailing, source);
        }
    }

    /// The size of an element of the array `ty`.
    fn subobject_stride(&self, ty: TypeId) -> Option<u64> {
        match self.types.nodes[ty.index] {
            | TypeKind::Array(element, _) => self.types.layout(element).map(|layout| layout.size),
            | _ => None,
        }
    }

    /// Member `index` of `container`, if it is a flexible array member.
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
    fn flexible_member(&self, container: TypeId, index: u64) -> Option<Member> {
        let TypeKind::Tag(id) = self.types.nodes[container.index] else {
            return None;
        };
        if self.types.tags[id].kind == TagKind::Enum {
            return None;
        }
        usize::try_from(index)
            .ok()
            .and_then(|index| self.types.tags[id].members.get().get(index))
            .copied()
            .filter(|member| {
                matches!(
                    self.types.nodes[member.ty.index],
                    TypeKind::Array(_, ArrayBound::Incomplete)
                )
            })
    }

    /// Checks an element whose designator `designators[at]` names the
    /// flexible array member `member`: as GCC and Clang require, no further
    /// designator may lead inside it, and its initializer is a
    /// brace-enclosed list or a string literal. Reports each violation as
    /// Clang does and returns whether there was one, so that the element
    /// initializes nothing.
    /// GNU extension: GCC manual, "Arrays of Length Zero".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Zero-Length.html>
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115; §6.7.8 paragraph 16,
    /// p. 126; PDF p. 138.
    fn flexible_designation(
        &mut self,
        designators: &[Designator<'tu>],
        at: usize,
        member: Member,
        element: &InitializerElement<'tu>,
    ) -> bool {
        let declared = member
            .name
            .map_or(member.source_vectors, |name| name.source_vectors);
        let mut invalid = false;
        if let Some(inner) = designators.get(at + 1) {
            self.error(
                SemanticErrorKind::FlexibleArrayDesignator,
                inner.source_vectors,
                None,
                Some(declared),
            );
            invalid = true;
        }
        if let InitializerType::AssignmentExpression(e) = element.initializer.kind
            && !matches!(unparenthesized(e).kind, ExpressionType::StringLiteral(_))
        {
            self.error(
                SemanticErrorKind::FlexibleArrayBraces,
                e.source_vectors,
                None,
                Some(declared),
            );
            invalid = true;
        }
        invalid
    }

    /// Records that `element` writes the subobject at `cursor`, through
    /// every element of a range designator's range when `range` gives its
    /// step and lower bound, inside the list whose object has the node
    /// `base`; `inner` holds where writes inside each subobject the
    /// element's designation names begin. Reports what the write overrides
    /// as Clang's `-Winitializer-overrides` does, and returns the
    /// subobject's node and the place of the list that holds it, Clang's
    /// context for the element's conversion. A range of more than
    /// [`RANGE_WRITES`] elements records only its last.
    /// C99: §6.7.8 paragraph 19, p. 127; PDF p. 139; §6.7.8 paragraph 20,
    /// p. 127; PDF p. 139.
    fn record_write(
        &mut self,
        writes: &mut Writes<'_>,
        base: u32,
        cursor: &Current<'_>,
        inner: &[SourceVectors],
        range: Option<(usize, u64)>,
        element: &InitializerElement<'tu>,
    ) -> (u32, SourceVectors) {
        let mut steps = ArenaVec::new_in(self.scratch);
        let mut path = Some(cursor);
        while let Some(current) = path {
            steps.push(Step {
                index: current.index,
                union: matches!(
                    self.types.nodes[current.container.index],
                    TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Union
                ),
                inner: element.initializer.source_vectors,
            });
            path = current.parent;
        }
        steps.reverse();
        for (step, &source) in steps.iter_mut().zip(inner) {
            step.inner = source;
        }
        let kind = match element.initializer.kind {
            | InitializerType::InitializerList(_) => Write::List,
            | InitializerType::AssignmentExpression(_) => Write::Expression,
        };
        let source = element.initializer.source_vectors;
        let recorded = range.filter(|&(step, lower)| {
            steps
                .get(step)
                .is_some_and(|upper| upper.index - lower < RANGE_WRITES)
        });
        writes.abbreviate(recorded.is_none() && range.is_some());
        let range = recorded;
        let (node, found, list) = writes.write(base, &steps, range, kind, source);
        if let InitializerType::AssignmentExpression(e) = element.initializer.kind {
            writes.hold(node, std::ptr::from_ref(e).addr());
        }
        // Clang reports a replaced union member at the element's
        // designation, a partly replaced expression where the element
        // enters it, and a replaced subobject at the new initializer.
        let reports = [
            found.member.map(|previous| {
                (
                    SemanticErrorKind::InitializerOverride,
                    element.source_vectors,
                    previous,
                )
            }),
            found.partial.map(|(at, previous)| {
                (SemanticErrorKind::PartialInitializerOverride, at, previous)
            }),
            found
                .whole
                .map(|previous| (SemanticErrorKind::InitializerOverride, source, previous)),
        ];
        for (kind, at, previous) in reports.into_iter().flatten() {
            self.group_diagnostic(
                crate::configuration::DiagnosticGroup::InitializerOverrides,
                kind,
                at,
                None,
                Some(previous),
            );
        }
        (node, list)
    }

    /// An initializer reached a flexible array member. A static object may
    /// initialize its own structure's member, or under GCC's rules a nested
    /// one with a string ([`Self::nested_flexible_string`]): it `fills` the
    /// member then. An empty list may initialize any, which Clang accepts
    /// as an extension (`-Wgnu-flexible-array-initializer`); anything else
    /// is an error. The extent the member ends with is read from the
    /// finished plan ([`Self::resolve_flexible`]).
    /// GNU extension: GCC manual, "Arrays of Length Zero".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Zero-Length.html>
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
    fn enter_flexible_array(&mut self, fills: bool, empty: bool, source: SourceVectors) {
        if !fills && !empty {
            self.error(
                SemanticErrorKind::FlexibleArrayInitializer,
                source,
                None,
                None,
            );
            return;
        }
        self.report_extension(
            crate::configuration::Feature::FlexibleArrayInitializers,
            "flexible array initialization",
            source,
        );
    }

    /// Whether `initializer` is a string literal that GCC lets initialize
    /// the flexible array member `member` below the outermost level of a
    /// static object: the member of a structure that is itself a member,
    /// at `cursor`. GCC's C front end checks only that no array holds the
    /// structure (`process_init_element`: "initialization of flexible array
    /// member in a nested context"), and refuses a brace-enclosed list of
    /// elements there (`pop_init_level`), though not the optional braces
    /// around the string (§6.7.8p14); it then emits the string where the
    /// member begins. bcc also requires that nothing of the object follows
    /// the structure, since GCC writes the string over what does. Both are
    /// judged on the path the initializer took to the structure, which the
    /// cursor's container records, never on the object's type: a union
    /// member the initializer did not select says nothing about the one it
    /// did. Clang refuses every nested initializer but an empty list.
    /// GNU extension: GCC manual, "Arrays of Length Zero".
    /// <https://gcc.gnu.org/onlinedocs/gcc/Zero-Length.html>
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115; §6.7.8 paragraph 14,
    /// p. 126; PDF p. 138.
    fn nested_flexible_string(
        &mut self,
        member: TypeId,
        cursor: &Current<'_>,
        initializer: &'tu Initializer<'tu>,
    ) -> bool {
        // A bare string of the wrong character kind is still a string for
        // the member, which reports it once; in braces it is the member's
        // first element, like any other list.
        let (string, braced) = match initializer.kind {
            | InitializerType::AssignmentExpression(e) => (e, false),
            | InitializerType::InitializerList(list) => match list.elements.as_slice() {
                | [element] if element.designation.is_none() => match element.initializer.kind {
                    | InitializerType::AssignmentExpression(e) => (e, true),
                    | InitializerType::InitializerList(_) => return false,
                },
                | _ => return false,
            },
        };
        cursor.at.trailing
            && self.context.configuration.compiler_identity()
                == crate::configuration::CompilerIdentity::Gcc
            && if braced {
                self.braced_string_fits(member, string)
            } else {
                matches!(
                    unparenthesized(string).kind,
                    ExpressionType::StringLiteral(_)
                ) && matches!(
                    self.types.nodes[member.index],
                    TypeKind::Array(element, _) if !self.aggregate(element)
                )
            }
    }

    /// Checks declaration initialization, completes array types and retains
    /// constant values.
    /// C99: §6.7.8 paragraphs 3-5, p. 125; PDF p. 137.
    /// C99: §6.7.8 paragraph 22, p. 127; PDF p. 139.
    /// C99: §6.7 paragraph 7, p. 98; PDF p. 110.
    /// C99: §6.6 paragraph 10, p. 96; PDF p. 108.
    pub(super) fn initialize_declaration(
        &mut self,
        index: usize,
        initializer: &'tu Initializer<'tu>,
    ) {
        let binding = self.bindings[index];
        if initializer.recovered {
            self.bindings[index].ty = self.types.unknown();
            return;
        }
        // C99 §6.7.8p5, p. 125; PDF p. 137.
        if binding.kind == BindingKind::Object
            && binding.linkage != Linkage::None
            && self.scopes[binding.scope].kind != ScopeKind::File
        {
            self.error(
                SemanticErrorKind::LinkedBlockInitializer,
                initializer.source_vectors,
                Some(binding.name.name),
                None,
            );
            return;
        }
        if binding.kind != BindingKind::Object {
            self.error(
                SemanticErrorKind::InvalidInitializer,
                initializer.source_vectors,
                None,
                None,
            );
            return;
        }
        let outer_target = self.cl_initialized.replace(index);
        let (ty, flexible) = self.check_initializer(
            binding.ty,
            initializer,
            binding.duration.is_static_or_thread(),
            binding.duration.is_static_or_thread(),
            Some(binding.name.source_vectors),
        );
        self.cl_initialized = outer_target;
        self.bindings[index].ty = ty;
        if let Some(flexible) = flexible {
            _ = self.flexible_arrays.insert(index, flexible);
        }
        if !self.types.unanalyzed(ty) && !self.complete_object(ty) {
            self.error(
                SemanticErrorKind::IncompleteObject,
                initializer.source_vectors,
                Some(binding.name.name),
                None,
            );
        }
        // GCC folds a static const, non-volatile integer object's constant
        // initializer where its value is read in GNU modes.
        if binding.duration == Duration::Static
            && ty.qualifiers.contains(TypeQualifiers::CONST)
            && !ty.qualifiers.contains(TypeQualifiers::VOLATILE)
            && let Some((bits, signed)) = self.integer_type(ty)
            && let Some(e) = scalar_initializer_expression(initializer)
            && let info = self.expression_info(e)
            && info.constant == ConstantClass::Arithmetic
            && let Some(value) = info.integer
        {
            // C99 §6.3.1.2p1, p. 43; PDF p. 55: _Bool uses truth
            // conversion rather than truncating to its one-bit model.
            self.bindings[index].value = if self.converts_by_truth(ty) {
                Some(Integer::int(i128::from(!value.is_zero())).cast(bits, signed))
            } else {
                Some(self.wide.convert(value, bits, signed))
            };
        }
    }

    /// Clang refuses an empty initializer for an object of atomic type,
    /// scalar or not ("illegal initializer type"); GCC zero-initializes it.
    /// C23 (N3220): §6.7.11 paragraph 11, p. 159; PDF p. 172.
    fn empty_atomic_initializer(&mut self, target: TypeId, source: SourceVectors) {
        if !matches!(self.types.nodes[target.index], TypeKind::Atomic(_))
            || self.context.configuration.compiler_identity().rules()
                != crate::configuration::RuleSet::Clang
        {
            return;
        }
        let spelling = self.type_spelling(target.unqualified(), false);
        let text = match spelling {
            | Some(spelling) => crate::diagnostics::format_in!(
                self.scratch,
                "illegal initializer type '{spelling}'"
            ),
            | None => crate::diagnostics::format_in!(self.scratch, "illegal initializer type"),
        };
        self.compiler_refusal(text, source);
    }

    pub(in crate::translation_phases::semantic_analysis) fn aggregate(&self, ty: TypeId) -> bool {
        matches!(
            self.types.nodes[ty.index],
            TypeKind::Array(..) | TypeKind::Vector { .. }
        ) || matches!(self.types.nodes[ty.index], TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum)
    }

    /// Cache immutable array-tail identities, not mutable tag taint. Each
    /// classification still checks the terminal tag's current taint state.
    /// C99: §6.7.8p3, p. 125; PDF p. 137.
    fn initializer_unanalyzed(
        &self,
        mut ty: TypeId,
        leaves: &mut ArenaMap<'_, usize, TypeId>,
    ) -> bool {
        let mut path = ArenaVec::new_in(self.scratch);
        loop {
            #[cfg(test)]
            self.review_step(2);
            if let Some(&leaf) = leaves.get(&ty.index) {
                ty = leaf;
                break;
            }
            if let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
                path.push(ty.index);
                ty = element;
            } else {
                break;
            }
        }
        for index in path {
            _ = leaves.insert(index, ty);
        }
        self.types.unanalyzed(ty)
    }

    /// Recognizes string and compatible record expressions that initialize a
    /// whole object.
    /// C99: §6.7.8 paragraphs 13-15, p. 126; PDF p. 138.
    fn whole_object_expression(&mut self, target: TypeId, e: &'tu Expression<'tu>) -> bool {
        if let ExpressionType::StringLiteral(_) = unparenthesized(e).kind {
            // C99 §6.7.8p15: wchar_t is target-specific (unsigned short
            // on Windows), including when braces are elided in aggregates.
            // C11 §6.7.9p15: so are char16_t and char32_t arrays, which a
            // `u` or `U` literal initializes.
            let TypeKind::Array(element, _) = self.types.nodes[target.index] else {
                return false;
            };
            return match self.types.nodes[element.index] {
                | TypeKind::Scalar(Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar) =>
                    true,
                | TypeKind::Scalar(scalar) =>
                    scalar == self.types.target.wchar_t
                        || matches!(scalar, Scalar::UnsignedShort | Scalar::UnsignedInt),
                | _ => false,
            };
        }
        let info = self.expression_info(e);
        if self.vector_value_assignment(target, info, info.ty) {
            return true;
        }
        // GCC: an array compound literal initializes an array element or
        // member whole, as it does the object (Clang only the object).
        if self.context.configuration.array_literal_rules() == crate::configuration::RuleSet::Gcc
            && self.matching_array_literal(target, e, false).is_some()
        {
            return true;
        }
        matches!(self.types.nodes[target.index], TypeKind::Tag(_))
            && self
                .types
                .composite(
                    target.unqualified(),
                    self.expression_info(e).ty.unqualified(),
                )
                .is_some()
    }

    /// The single compatible vector that initializes the whole vector
    /// `target` from its braces, recorded as the value of `target`'s node
    /// `node`.
    /// C99: §6.7.8p13, p. 126; PDF p. 138.
    /// GNU extension: GCC manual, "Vector Extensions".
    fn braced_vector(
        &self,
        target: TypeId,
        list: &BracedInitializerList<'tu>,
        writes: &mut Writes<'_>,
        node: u32,
    ) -> Option<&'tu Initializer<'tu>> {
        _ = self.vector(target)?;
        let [element] = list.elements.as_slice() else {
            return None;
        };
        let InitializerType::AssignmentExpression(e) = element.initializer.kind else {
            return None;
        };
        let info = self.expression_info(e);
        if element.designation.is_some()
            || !self.vector_value_assignment(target, info, self.types.non_atomic(info.ty))
        {
            return None;
        }
        writes.hold(node, std::ptr::from_ref(e).addr());
        Some(element.initializer)
    }

    /// The string that initializes the whole array `target`, the array of
    /// `holder` ([`Self::initialize_string`]), from its first element in
    /// braces, with the array's extent, reporting what follows it and
    /// recording the string as the value of `target`'s node `node`.
    /// C99: §6.7.8 paragraphs 14-15, pp. 126-127; PDF pp. 138-139.
    fn braced_string(
        &mut self,
        target: TypeId,
        list: &BracedInitializerList<'tu>,
        writes: &mut Writes<'_>,
        node: u32,
        holder: ClTarget,
    ) -> Option<(&'tu Expression<'tu>, u64)> {
        let [element, rest @ ..] = list.elements.as_slice() else {
            return None;
        };
        if element.designation.is_some() || rest.iter().any(|next| next.designation.is_some()) {
            return None;
        }
        let InitializerType::AssignmentExpression(e) = element.initializer.kind else {
            return None;
        };
        if !self.braced_string_fits(target, e) {
            return None;
        }
        let extent = self.string_initialization(target, e, holder)?;
        self.excess_after_string(rest);
        writes.hold(node, std::ptr::from_ref(e).addr());
        self.hold_excess(writes, Some(rest));
        Some((e, extent))
    }

    /// Whether the first element `e` of a braced list initializes the whole
    /// array `target` as a string: a string literal of the array's own
    /// character or wide kind. Any other expression, or a string that does
    /// not fit, initializes the first element instead.
    /// C99: §6.7.8 paragraphs 14-15 and 17, pp. 126-127; PDF pp. 138-139.
    fn braced_string_fits(&mut self, target: TypeId, e: &'tu Expression<'tu>) -> bool {
        let ExpressionType::StringLiteral(value) = unparenthesized(e).kind else {
            return false;
        };
        let TypeKind::Array(element, _) = self.types.nodes[target.index] else {
            return false;
        };
        let (literal_element, _) = self.string_type(value);
        self.string_fits(element, value, literal_element)
    }

    /// Whether a string literal `value`, whose elements have type
    /// `literal_element`, may initialize an array of `element`.
    /// A character array takes a character or UTF-8 literal (C23 `char8_t`
    /// included); a wide array the literal of its own element type.
    /// C11: §6.7.9 paragraphs 14-15, p. 140; PDF p. 158.
    fn string_fits(
        &self,
        element: TypeId,
        value: StringTokenType,
        literal_element: TypeId,
    ) -> bool {
        if matches!(
            value,
            StringTokenType::String(_) | StringTokenType::EncodedString(_, LiteralEncoding::Utf8)
        ) {
            matches!(
                self.types.nodes[element.index],
                TypeKind::Scalar(Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar)
            )
        } else {
            element.unqualified() == literal_element
        }
    }

    /// The subobject is at `site`, which names the declaration `target`'s
    /// array belongs to ([`Self::unterminated_string`]).
    /// C99: §6.7.8p14-15, p. 126; PDF p. 138; §6.5.1p5,
    /// p. 69; PDF p. 81. Parentheses retain the literal's type and value.
    fn initialize_string(
        &mut self,
        target: TypeId,
        e: &'tu Expression<'tu>,
        site: &Site<'s>,
    ) -> Option<u64> {
        self.string_initialization(target, e, site.cl_target)
    }

    /// [`Self::initialize_string`] for the array of `holder`: the object's,
    /// a member's, or none, reached through arrays only.
    fn string_initialization(
        &mut self,
        target: TypeId,
        e: &'tu Expression<'tu>,
        holder: ClTarget,
    ) -> Option<u64> {
        let ExpressionType::StringLiteral(value) = unparenthesized(e).kind else {
            return None;
        };
        let TypeKind::Array(element, bound) = self.types.nodes[target.index] else {
            return None;
        };
        // An array of arrays receives the string through brace elision into
        // its first element instead (§6.7.8p20).
        if self.aggregate(element) {
            return None;
        }
        let (literal_element, count) = self.string_type(value);
        if !self.string_fits(element, value, literal_element) {
            self.error(
                SemanticErrorKind::InvalidInitializer,
                e.source_vectors,
                None,
                None,
            );
            return Some(count);
        }
        if let ArrayBound::Constant(extent) = bound
            && extent < count - 1
        {
            // Only the characters that fit are stored.
            self.group_diagnostic(
                crate::configuration::DiagnosticGroup::ExcessInitializers,
                SemanticErrorKind::ExcessString,
                e.source_vectors,
                None,
                None,
            );
        } else if let ArrayBound::Constant(extent) = bound
            && extent == count - 1
        {
            self.unterminated_string(value, extent, e, holder);
        }
        Some(count)
    }

    /// Clang's `-Wunterminated-string-initialization` (in `-Wextra`): the
    /// array holds every character of string literal `value` but its null
    /// character, which it drops, and the last it keeps is no null
    /// character either. GNU `nonstring` on the declaration the array
    /// belongs to (`holder`: the object, or the member, reached through
    /// arrays only) says it is meant to hold no string, and silences it.
    /// GCC 14 has no such warning in C.
    /// Clang: `CheckStringInit` in `clang/lib/Sema/SemaInit.cpp`.
    /// C99: §6.7.8p14, p. 126; PDF p. 138.
    fn unterminated_string(
        &mut self,
        value: StringTokenType,
        extent: u64,
        e: &'tu Expression<'tu>,
        holder: ClTarget,
    ) {
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Clang
        {
            return;
        }
        let last = match value {
            | StringTokenType::String(id) => match self.context.literal_units(id).last() {
                | Some(crate::translation_phases::preprocessing::LiteralUnit::Character(c)) =>
                    Some(u32::from(*c)),
                | Some(crate::translation_phases::preprocessing::LiteralUnit::Numeric(n)) =>
                    Some(*n),
                | None => None,
            },
            | StringTokenType::WideString(id) => self.context.wide_literal_units(id).last(),
            | StringTokenType::EncodedString(id, encoding) =>
                self.context.encoded_literal_units(id, encoding).last(),
        };
        // Clang's words carry the sizes; bcc's own headline stands alone.
        let clang_format = self.context.configuration.diagnostic_format()
            == crate::configuration::DiagnosticFormat::Clang;
        if (extent == 0 || last != Some(0)) && !self.nonstring_silences(holder) {
            let message = crate::diagnostics::format_in!(
                self.scratch,
                "initializer-string for character array is too long, array size is {extent} but \
                 initializer has size {} (including the null terminating character); did you mean \
                 to use the 'nonstring' attribute?",
                extent + 1
            );
            let message = clang_format.then(|| self.context.string_cache.intern(message));
            self.group_diagnostic(
                crate::configuration::DiagnosticGroup::UnterminatedStringInitialization,
                SemanticErrorKind::UnterminatedString,
                e.source_vectors,
                message,
                None,
            );
        }
        // Clang gives C++'s compatibility warning whatever `nonstring` says,
        // and whatever the last character kept is.
        let message = crate::diagnostics::format_in!(
            self.scratch,
            "initializer-string for character array is too long for C++, array size is {extent} \
             but initializer has size {} (including the null terminating character)",
            extent + 1
        );
        let message = clang_format.then(|| self.context.string_cache.intern(message));
        self.group_diagnostic(
            crate::configuration::DiagnosticGroup::CxxUnterminatedStringInitialization,
            SemanticErrorKind::CxxUnterminatedString,
            e.source_vectors,
            message,
            None,
        );
    }

    /// Whether an element brace elision took down to `target`, an aggregate
    /// with no subobjects, is dropped: GCC reports it as excess and goes on to
    /// the next member. Clang requires braces there, which the caller reports.
    /// C99: §6.7.8 paragraphs 2 and 20, pp. 125-127; PDF pp. 137-139.
    fn gcc_drops_element(&mut self, target: TypeId, source: SourceVectors) -> bool {
        let gcc = self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc;
        if gcc {
            _ = self.excess_element(target, source);
        }
        gcc
    }

    /// Reports the elements that follow a string in the braces of the array it
    /// initializes. GCC refuses each. Clang warns once, by default, and drops
    /// them unevaluated. TCC and `cl` refuse the first.
    /// C99: §6.7.8 paragraph 2, p. 125; PDF p. 137.
    fn excess_after_string(&mut self, rest: &[InitializerElement<'tu>]) {
        use crate::configuration::CompilerIdentity as Identity;
        let Some(first) = rest.first() else {
            return;
        };
        // Clang drops them unevaluated, which the uninitialized-values graph
        // does not model.
        self.uninitialized.unsupported |= self.functions.current.is_some();
        match self.context.configuration.compiler_identity() {
            | Identity::Clang | Identity::ClangCl => self.group_diagnostic(
                crate::configuration::DiagnosticGroup::ExcessInitializers,
                SemanticErrorKind::ExcessCharArray,
                first.source_vectors,
                None,
                None,
            ),
            | Identity::Gcc =>
                for next in rest {
                    self.error(
                        SemanticErrorKind::ExcessCharArray,
                        next.source_vectors,
                        None,
                        None,
                    );
                },
            | Identity::Tcc | Identity::Msvc => self.error(
                SemanticErrorKind::ExcessInitializer,
                first.source_vectors,
                None,
                None,
            ),
        }
    }

    /// Reports a list's element with no subobject of `container` left for it.
    /// C99 §6.7.8p2 makes this a constraint violation, which GCC and Clang
    /// diagnose with a warning, dropping the element unevaluated; TCC and `cl`
    /// refuse it. An array of variable size has no elements to count against.
    /// Returns whether the rest of the list is dropped too: Clang's
    /// `InitListChecker` stops there, so a later designator applies nothing,
    /// while GCC goes on and reports each element.
    /// C99: §6.7.8 paragraph 2, p. 125; PDF p. 137.
    fn excess_element(&mut self, container: TypeId, source: SourceVectors) -> bool {
        use crate::configuration::CompilerIdentity as Identity;
        // Clang drops the element unevaluated, which the uninitialized-values
        // graph does not model.
        self.uninitialized.unsupported |= self.functions.current.is_some();
        let identity = self.context.configuration.compiler_identity();
        let object = match self.types.nodes[container.index] {
            | TypeKind::Array(_, ArrayBound::Constant(_)) => Some(InitializedObject::Array),
            | TypeKind::Array(..) => None,
            | TypeKind::Vector { .. } => Some(InitializedObject::Vector),
            | TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Union =>
                Some(InitializedObject::Union),
            | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum =>
                Some(InitializedObject::Struct),
            | _ => Some(InitializedObject::Scalar),
        };
        match (identity, object) {
            | (Identity::Tcc | Identity::Msvc, _) | (_, None) => {
                self.error(SemanticErrorKind::ExcessInitializer, source, None, None);
                false
            },
            | (Identity::Gcc | Identity::Clang | Identity::ClangCl, Some(object)) => {
                self.group_diagnostic(
                    crate::configuration::DiagnosticGroup::ExcessInitializers,
                    SemanticErrorKind::ExcessElements(object),
                    source,
                    None,
                    None,
                );
                identity.rules() == crate::configuration::RuleSet::Clang
            },
        }
    }

    /// Records the expressions in `elements`, which are in excess, as
    /// initializing no subobject: Clang drops them from its structured list
    /// unchecked.
    /// C99: §6.7.8 paragraph 2, p. 125; PDF p. 137.
    fn hold_excess(&self, writes: &mut Writes<'_>, elements: Option<&[InitializerElement<'tu>]>) {
        let mut work: ArenaVec<'_, &Initializer<'tu>> = ArenaVec::new_in(self.scratch);
        work.extend(
            elements
                .into_iter()
                .flatten()
                .map(|element| element.initializer),
        );
        while let Some(initializer) = work.pop() {
            match initializer.kind {
                | InitializerType::AssignmentExpression(e) =>
                    writes.hold_excess(std::ptr::from_ref(e).addr()),
                | InitializerType::InitializerList(list) =>
                    work.extend(list.elements.iter().map(|element| element.initializer)),
            }
        }
    }

    /// Selects the first initializable member, skipping unnamed bit-fields.
    /// C99: §6.7.8 paragraph 9, p. 126; PDF p. 138.
    /// C99: §6.7.8 paragraph 17, pp. 126-127; PDF pp. 138-139.
    fn first_subobject(&self, ty: TypeId) -> u64 {
        if let TypeKind::Tag(id) = self.types.nodes[ty.index]
            && self.types.tags[id].kind != TagKind::Enum
        {
            self.types.tags[id]
                .members
                .get()
                .iter()
                .position(Member::initializable)
                .map_or(u64::MAX, |n| n as u64)
        } else {
            0
        }
    }

    /// Selects an available array element or record member for initialization.
    /// C99: §6.7.8 paragraphs 2-3, p. 125; PDF p. 137.
    /// C99: §6.7.2.1 paragraph 16, p. 103; PDF p. 115.
    /// C99: §6.7.8 paragraph 9, p. 126; PDF p. 138.
    fn subobject(&self, ty: TypeId, index: u64) -> Option<TypeId> {
        match self.types.nodes[ty.index] {
            | TypeKind::Vector { element, count, .. } => (index < count).then_some(element),
            | TypeKind::Array(element, bound) =>
                if matches!(bound, ArrayBound::Constant(n) if index >= n)
                    || matches!(bound, ArrayBound::Variable(_) | ArrayBound::Star)
                {
                    None
                } else {
                    Some(element)
                },
            | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum => self.types.tags[id]
                .members
                .get()
                .get(usize::try_from(index).ok()?)
                .filter(|m| m.initializable())
                .map(|m| m.ty),
            | _ => (index == 0).then_some(ty),
        }
    }

    /// Advances the current object in member/element order after
    /// initialization.
    /// C99: §6.7.8 paragraphs 17-20, pp. 126-127; PDF pp. 138-139.
    fn advance_current(&self, mut cursor: Current<'s>) -> Current<'s> {
        loop {
            let mut next = cursor.index.saturating_add(1);
            if let TypeKind::Tag(id) = self.types.nodes[cursor.container.index]
                && self.types.tags[id].kind != TagKind::Enum
            {
                let members = self.types.tags[id].members.get();
                next = if self.types.tags[id].kind == TagKind::Union {
                    members.len() as u64
                } else {
                    members
                        .iter()
                        .enumerate()
                        .skip(usize::try_from(next).unwrap_or(members.len()))
                        .find(|(_, m)| m.initializable())
                        .map_or(members.len() as u64, |(i, _)| i as u64)
                };
            }
            if self.subobject(cursor.container, next).is_some() || cursor.parent.is_none() {
                return Current {
                    index: next,
                    root_index: if cursor.parent.is_none() {
                        next
                    } else {
                        cursor.root_index
                    },
                    ..cursor
                };
            }
            cursor = *cursor.parent.unwrap_or(&cursor);
        }
    }
}

fn unparenthesized<'tu>(mut e: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
    while let ExpressionType::Parenthesized { expression } = e.kind {
        e = expression;
    }
    e
}

/// C99: §6.7.8p11, p. 126; PDF p. 138. Scalar braces preserve the
/// initializing expression and its assignment conversion.
fn scalar_initializer_expression<'tu>(
    mut initializer: &'tu Initializer<'tu>,
) -> Option<&'tu Expression<'tu>> {
    loop {
        if initializer.recovered {
            return None;
        }
        match initializer.kind {
            | InitializerType::AssignmentExpression(expression) => return Some(expression),
            | InitializerType::InitializerList(list) => {
                let [element] = list.elements.as_slice() else {
                    return None;
                };
                if element.designation.is_some() {
                    return None;
                }
                initializer = element.initializer;
            },
        }
    }
}

/// One selected subobject; parent cursors preserve continuation after a nested
/// designator or an elided brace. C99: §6.7.8p17-20, pp. 126-127;
/// PDF pp. 138-139.
#[derive(Clone, Copy)]
struct Current<'s> {
    container:  TypeId,
    index:      u64,
    parent:     Option<&'s Current<'s>>,
    root_index: u64,
    /// Where `container` is in the plan.
    at:         Container<'s>,
    /// The position in its list of the element brace elision entered this
    /// subobject for, or `None` for the list's own object and a subobject
    /// a designator names.
    elided:     Option<usize>,
}

/// The checker's working storage, kept by the analyzer between
/// initializers. Its vectors and maps keep their capacity when cleared, so
/// a translation unit of many initializers grows the scratch arena only to
/// fit the largest one.
pub(super) struct CheckBuffers<'tu, 's> {
    work:   ArenaVec<'s, InitWork<'tu, 's>>,
    writes: Writes<'s>,
    leaves: ArenaMap<'s, usize, TypeId>,
    plan:   PlanBuilder<'tu, 's>,
}

impl<'s> CheckBuffers<'_, 's> {
    fn new_in(scratch: &'s Bump) -> Self {
        Self {
            work:   ArenaVec::new_in(scratch),
            writes: Writes::new_in(scratch),
            leaves: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            plan:   PlanBuilder::new_in(scratch),
        }
    }

    /// Empties every buffer for the initializer at `source`.
    fn reset(&mut self, source: SourceVectors) {
        self.work.clear();
        self.writes.reset(source);
        self.leaves.clear();
        self.plan.reset();
    }
}

/// Resumable brace-list and current-object initialization tasks. Each
/// carries the [`Writes`] node of the subobject it initializes.
/// C99: §6.7.8 paragraphs 17-20, pp. 126-127; PDF pp. 138-139.
#[derive(Clone, Copy)]
enum InitWork<'tu, 's> {
    /// A target type, its initializer, its node, and where the plan places
    /// it.
    Value(TypeId, &'tu Initializer<'tu>, u32, Site<'s>),
    List(ListWork<'tu, 's>),
}

/// The next element of a brace-enclosed list for an object of type `root`.
#[derive(Clone, Copy)]
struct ListWork<'tu, 's> {
    root:         TypeId,
    list:         &'tu BracedInitializerList<'tu>,
    position:     usize,
    cursor:       &'s Current<'s>,
    /// The list is the declared object's own, whose array it completes.
    infer:        bool,
    /// The [`Writes`] node of the list's object.
    base:         u32,
    /// Where the list's object is in the plan, and its zero scope.
    container:    Container<'s>,
    zero:         u32,
    /// Range repeats the previous element opened.
    close:        u32,
    /// For a braced scalar, the scalar's site.
    scalar:       Option<Site<'s>>,
    /// Where the previous element was written, when it was: the elided
    /// subobjects there that `cursor` has left are complete.
    pending:      Option<&'s Current<'s>>,
    /// The position of the last element written.
    last_written: usize,
}

/// The most elements of a GNU range designator whose writes are recorded
/// for `-Winitializer-overrides`; a longer range records only its last
/// element, so it may miss a warning but never invents one.
/// GNU extension: GCC manual, "Designated Initializers".
const RANGE_WRITES: u64 = 1 << 16;

/// The most subobjects whose initializing expressions are listed in order
/// for the checks of their conversions; past it, written order stands in.
const SUBOBJECT_VISITS: usize = 1 << 16;

/// The wrappers around a compound literal that still let it give a static
/// object its bytes, as GCC's folder removes them.
/// GNU extension: GCC manual, "Compound Literals".
#[derive(Clone, Copy, PartialEq, Eq)]
enum Peel {
    /// Parentheses only: a literal an automatic literal copies as written.
    Parentheses,
    /// Also `__extension__`, `*&` and the operand `_Generic` or
    /// `__builtin_choose_expr` selects: an element of a braced list, where
    /// GCC keeps casts and `?:` (`{ (int)(int){3} }` is not constant).
    Element,
    /// Also an outermost cast to the object's own type, casts inside it
    /// through types that keep every value of that type
    /// (`(double)(double){0x1p20}`, `(int)(long)(int){3}`, but not
    /// `(double)(float){1}` for a `float`), and the operand a `?:` of the
    /// object's type with a constant condition selects (`1 ? (short){3} :
    /// (short)4` is an `int`): an initializer without braces.
    Whole,
}

/// The characteristics of a real floating format that decide whether a
/// conversion through it keeps a value: `DBL_MANT_DIG`, `DBL_MAX_EXP` and,
/// as GCC compares them, the precision in bits.
/// C99: §5.2.4.2.2 paragraphs 8-9, pp. 24-25; PDF pp. 36-37.
#[derive(Clone, Copy)]
struct FloatingFormat {
    digits:       u32,
    max_exponent: u32,
    bits:         u32,
}

/// Whether the static initializer value `e` holds a label's address, alone
/// or in the arithmetic of an address constant (a label difference too).
/// GNU extension: GCC manual, "Labels as Values".
fn mentions_label_address(e: &Expression<'_>) -> bool {
    match e.kind {
        | ExpressionType::LabelAddress(_) => true,
        | ExpressionType::Parenthesized { expression } => mentions_label_address(expression),
        | ExpressionType::Cast {
            operand_expression, ..
        }
        | ExpressionType::Unary {
            operand_expression, ..
        } => mentions_label_address(operand_expression),
        | ExpressionType::Binary {
            left_expression,
            right_expression,
            ..
        } => mentions_label_address(left_expression) || mentions_label_address(right_expression),
        | ExpressionType::Conditional(conditional) =>
            mentions_label_address(conditional.then_expression)
                || mentions_label_address(conditional.else_expression),
        | _ => false,
    }
}
