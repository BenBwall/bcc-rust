//! Type-site evaluation facts produced during semantic type construction.
//! GNU extension: GCC Typeof evaluates operands of variably modified type.
//! <https://gcc.gnu.org/onlinedocs/gcc/Typeof.html>
//! C99: §6.5.3.4p2, p. 80; PDF p. 92 (runtime size operands).

use super::{
    Analyzer,
    ArrayBound,
    BindingKind,
    BoundEvaluationSite,
    ExtendedType,
    LayoutRefusal,
    RecordLayouts,
    SyntaxOperand,
    TypeId,
    TypeKind,
    TypeName,
    TypeSpecifiers,
};
use crate::{
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
        },
        preprocessing::KeywordTokenType,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    pub(super) fn record_bound_origins(&mut self, bounds: &[usize], site: BoundEvaluationSite) {
        for &bound in bounds {
            _ = self.bound_origins.entry(bound).or_insert(site);
        }
    }

    /// A cast, compound literal or `va_arg` evaluates the size expressions
    /// and typeof operands of its type name when the expression is
    /// evaluated, as GCC does for `va_arg`.
    /// C99: §6.7.5.2p5, p. 117; PDF p. 129; §6.5.2.5p6, p. 76; PDF p. 88;
    /// §7.15.1.1, p. 250; PDF p. 262.
    pub(super) fn retain_expression_actions(&mut self, expression: &'tu Expression<'tu>) {
        // Normalize the written type site once. Both effect classification and
        // value/effects lowering consume this same generic prelude record.
        let type_name = match expression.kind {
            | ExpressionType::Cast {
                target_type: type_name,
                ..
            }
            | ExpressionType::CompoundLiteral { type_name, .. } => Some(type_name),
            | ExpressionType::Builtin(builtin)
                if builtin.keyword == KeywordTokenType::BuiltinVaArg =>
                builtin.operands.iter().find_map(|operand| match *operand {
                    | SyntaxOperand::Type(name) => Some(name),
                    | SyntaxOperand::Expression(_) => None,
                }),
            | _ => None,
        };
        if let Some(type_name) = type_name
            && let Some(&site) = self
                .type_name_sites
                .get(&super::type_name_identity(type_name))
        {
            _ = self
                .expression_actions
                .insert(std::ptr::from_ref(expression).addr(), site);
        }
    }

    /// Newly written bounds; a typedef's remembered extent is not an action.
    /// C99: §6.7.5.2p5, p. 117; PDF p. 129.
    pub(super) fn bound_actions(&self, mut ty: TypeId, start: usize) -> &'tu [usize] {
        if start == self.types.runtime_bounds.len() || !self.types.variably_modified(ty) {
            return &[];
        }
        let mut bounds = ArenaVec::new_in(self.scratch);
        loop {
            match self.types.nodes[ty.index] {
                | TypeKind::Array(element, bound) => {
                    if let ArrayBound::Variable(index) = bound
                        && index >= start
                    {
                        bounds.push(index);
                    }
                    ty = element;
                },
                | TypeKind::Pointer(element) => ty = element,
                // A function result's bounds are written at this site, as in
                // the parameter `int (*a(void))[n]`; its own parameters' are
                // at prototype scope and never evaluated.
                // C99: §6.9.1p10, p. 142; PDF p. 154.
                | TypeKind::Function { result, .. } => ty = result,
                | _ => break,
            }
        }
        self.types.tu.alloc_slice_copy(&bounds)
    }

    /// The bounds a type site evaluates, in the order they are written:
    /// those its specifiers' `typeof` inherited, those written from
    /// `member_start` in the member lists of records its specifiers define,
    /// and those its declarator wrote from `start` (a type name's specifiers
    /// are typed before the bounds of its declarator start).
    /// C99: §6.7.5.2p5, p. 117; PDF p. 129; GNU extension: GCC manual,
    /// "Variable Length".
    pub(super) fn site_bounds(
        &self,
        ty: TypeId,
        start: usize,
        member_start: usize,
        spec: TypeSpecifiers<'tu>,
    ) -> &'tu [usize] {
        let new = self.bound_actions(ty, start);
        let new = self.with_member_bounds(new, member_start);
        let inherited = self.spec_bounds(spec);
        if inherited.is_empty() {
            return new;
        }
        if new.is_empty() {
            return inherited;
        }
        self.types
            .tu
            .alloc_slice_fill_iter(inherited.iter().chain(new).copied())
    }

    /// A runtime bound for `expression`, noting one written in a record's
    /// member list, which the declaration or type name that defines the
    /// record evaluates (GNU; [`Self::with_member_bounds`]).
    /// C99: §6.7.5.2p5, p. 117; PDF p. 129.
    pub(super) fn variable_bound(&mut self, expression: &'tu Expression<'tu>) -> ArrayBound {
        let bound = self.types.variable_bound(expression);
        self.bound_scopes.push(self.scope);
        if !self.defining.is_empty()
            && let ArrayBound::Variable(index) = bound
        {
            self.member_bounds.push(index);
            _ = self.layouts.members.insert(index, ());
        }
        bound
    }

    /// Gives back to the records being defined around a type name of type
    /// `ty` the bounds it wrote, `bounds` (from `member_start`; its
    /// declarator's from `bound_start`): a type name in a member's type, as
    /// `struct { typeof (char[n]) a; }` writes, is part of that member's
    /// type, which the record's layout evaluates, as GCC does where the type
    /// has variable size; the records the type name defines are laid out
    /// either way. GCC leaves the bound of `typeof (char (*)[n])` alone.
    /// GNU extension: GCC manual, "Variable Length".
    pub(super) fn return_member_bounds(
        &mut self,
        bounds: &[usize],
        member_start: usize,
        bound_start: usize,
        ty: TypeId,
    ) {
        if self.defining.is_empty() {
            return;
        }
        let variable_size = self.types.layout(ty).is_none();
        let first = self.member_bounds.len();
        for &bound in bounds {
            if bound >= member_start
                && (bound < bound_start || variable_size)
                && !self.member_bounds[first..].contains(&bound)
            {
                self.member_bounds.push(bound);
                _ = self.layouts.members.insert(bound, ());
            }
        }
        self.member_bounds[first..].sort_unstable();
    }

    /// The bounds written since `start` in the member lists of records and,
    /// after them, `bounds`: GCC lays such a record out, evaluating its
    /// members' sizes, where its definition is reached, which in a type
    /// name or declaration is before any declarator's bound, as in
    /// `sizeof (struct { char a[f ()]; }[g ()])`, which calls `f` first.
    /// GNU extension: GCC manual, "Variable Length".
    pub(super) fn with_member_bounds(&self, bounds: &'tu [usize], start: usize) -> &'tu [usize] {
        let first = self.member_bounds.partition_point(|&bound| bound < start);
        let members = &self.member_bounds[first..];
        if members.is_empty() {
            return bounds;
        }
        self.types.tu.alloc_slice_fill_iter(
            members.iter().copied().chain(
                bounds
                    .iter()
                    .copied()
                    .filter(|bound| !members.contains(bound)),
            ),
        )
    }

    /// Takes the member bounds written from `start` out of those an
    /// enclosing declaration or definition would evaluate: the site that
    /// wrote them evaluates them itself ([`Self::with_member_bounds`]).
    /// GNU extension: GCC manual, "Variable Length".
    ///
    /// In an operand code generation omits, that site never runs, so the
    /// records wait for the statement around it instead, which GCC lays
    /// out all the same: a cast, a compound literal or a `sizeof` of
    /// variable size in `0 && ...` ([`Self::unevaluated_layouts`]).
    pub(super) fn claim_member_bounds(&mut self, start: usize) {
        let first = self.member_bounds.partition_point(|&bound| bound < start);
        if self.functions.elided {
            for index in first..self.member_bounds.len() {
                let bound = self.member_bounds[index];
                if self.layouts.members.remove(&bound).is_some() {
                    self.layouts.pending.push(bound);
                }
            }
        }
        self.member_bounds.truncate(first);
    }

    pub(super) fn spec_bounds(&self, spec: TypeSpecifiers<'tu>) -> &'tu [usize] {
        if let TypeSpecifiers::Extended(syntax @ ExtendedType::Typeof { .. }) = spec {
            self.typeof_sites
                .get(&std::ptr::from_ref(syntax).addr())
                .map_or(&[], |site| site.bounds)
        } else {
            &[]
        }
    }

    /// Keep execution at the written type site: typedef reuse does not execute
    /// the original typeof operand again. Nested type operands copy their
    /// retained actions; expression operands execute only when their type is
    /// VM. GNU extension: GCC Typeof; C99: §6.7.5.2p5, p. 117;
    /// PDF p. 129 (remembered array extents).
    pub(super) fn finish_typeof(&mut self, syntax: &'tu ExtendedType<'tu>) {
        let ExtendedType::Typeof {
            operand,
            unqualified,
        } = *syntax
        else {
            return;
        };
        let ty = self.operand_type(operand);
        if let SyntaxOperand::Expression(expression) = operand {
            let info = self.expression_info(expression);
            self.inferred_storage_order(info, expression.source_vectors);
            // GNU: GCC's type of a hardbool bit-field is one of its width,
            // which `typeof` may not name (`attributes/hardbool.rs`).
            if info.bit_field.is_some()
                && self.types.hardbool(info.ty).is_some()
                && self.context.configuration.hardbool()
            {
                self.error(
                    super::SemanticErrorKind::Hardbool(
                        super::errors::HardboolFault::TypeofBitField,
                    ),
                    expression.source_vectors,
                    None,
                    None,
                );
                self.values.push(self.types.unknown());
                return;
            }
            // Refused, but the declaration keeps the bit-field's declared
            // type, as Clang's recovery keeps it, and goes on being checked.
            // C23 (N3220): §6.7.3.6 paragraph 3, p. 117; PDF p. 130.
            if info.bit_field.is_some() {
                self.error(
                    super::SemanticErrorKind::TypeofBitField,
                    expression.source_vectors,
                    None,
                    None,
                );
            }
        }
        let mut bounds = &[][..];
        if !self.types.variably_modified(ty) {
            self.unevaluated_layouts(std::ptr::from_ref(syntax).addr());
        }
        let evaluations = if self.types.variably_modified(ty) {
            match operand {
                | SyntaxOperand::Expression(expression) =>
                    self.types.tu.alloc_slice_copy(&[expression]),
                | SyntaxOperand::Type(name) => {
                    let Some(site) = self.type_name_sites.get(&super::type_name_identity(name))
                    else {
                        self.values.push(self.types.unknown());
                        return;
                    };
                    bounds = site.bounds;
                    site.operand_evaluations
                },
            }
        } else {
            &[]
        };
        _ = self.typeof_sites.insert(
            std::ptr::from_ref(syntax).addr(),
            super::BoundSiteFacts {
                ty,
                bounds,
                operand_evaluations: evaluations,
            },
        );
        let ty = if unqualified {
            self.types.unqualified_array(self.types.non_atomic(ty))
        } else {
            ty
        };
        self.values.push(ty);
    }

    /// The producer consumes an immediate specifier identity, never provenance.
    pub(super) fn spec_evaluations(
        &self,
        spec: TypeSpecifiers<'tu>,
    ) -> Option<&'tu [&'tu Expression<'tu>]> {
        if let TypeSpecifiers::Extended(syntax @ ExtendedType::Typeof { .. }) = spec {
            self.typeof_sites
                .get(&std::ptr::from_ref(syntax).addr())
                .map(|site| site.operand_evaluations)
        } else {
            Some(&[])
        }
    }
}

/// The layouts of GNU records with members of variable size that no
/// evaluation reaches: a record defined in the operand of a constant
/// `sizeof`, of `_Alignof`, of a `typeof` whose type is not variably
/// modified, or in a prototype's parameter. GCC lays such a record out all
/// the same, as a statement before the statement or declaration it is
/// written in (`finish_struct` adds a `DECL_EXPR` to the statement list
/// being built), so `sizeof (struct { char a[f ()]; } *)` calls `f`, and
/// [`RecordLayouts`] runs the record's member bounds there too.
/// GNU extension: GCC manual, "Variable Length".
pub(super) struct UnevaluatedLayouts<'tu, 's> {
    /// The runtime bounds written in a record's member list.
    members: ArenaMap<'s, usize, ()>,
    /// Where the runtime bounds of a `sizeof`, `_Alignof` or `typeof`
    /// operand begin, by the address of its syntax.
    starts: ArenaMap<'s, usize, usize>,
    /// Member bounds no evaluation reaches, waiting for the statement or
    /// declaration around them.
    pending: ArenaVec<'s, usize>,
    /// The statements and declarations being analyzed: the address of each,
    /// where its part of `pending` begins, how many bindings there were
    /// when it began, and what it refuses to lay out.
    targets: ArenaVec<'s, (usize, usize, usize, Option<LayoutRefusal>)>,
    /// The declarations that begin `for` statements, by address.
    pub(super) for_declarations: ArenaMap<'s, usize, ()>,
    /// `pending`'s length where each function definition being typed began:
    /// its parameters' records are laid out on entry.
    definitions: ArenaVec<'s, usize>,
    pub(super) hoisted: ArenaMap<'tu, usize, RecordLayouts<'tu>>,
}

impl<'tu, 's> UnevaluatedLayouts<'tu, 's> {
    pub(super) fn new(tu: &'tu Bump, scratch: &'s Bump) -> Self {
        Self {
            members:          ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            starts:           ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            pending:          ArenaVec::new_in(scratch),
            targets:          ArenaVec::new_in(scratch),
            for_declarations: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            definitions:      ArenaVec::new_in(scratch),
            hoisted:          ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tu),
        }
    }
}

impl Analyzer<'_, '_, '_> {
    /// Notes where the operand at `syntax` (its address) begins writing
    /// runtime bounds, for [`Self::unevaluated_layouts`].
    pub(super) fn note_operand_start(&mut self, syntax: usize) {
        _ = self
            .layouts
            .starts
            .insert(syntax, self.types.runtime_bounds.len());
    }

    /// The operand at `syntax` is not evaluated: the member bounds of the
    /// records defined in it wait for the statement around it, also inside
    /// an operand code generation omits (`0 && ...`, an arm
    /// `__builtin_choose_expr` does not select), as GCC lays them out
    /// ([`Self::end_layout_target`] lowers them there).
    ///
    /// A bound is queued once, for the innermost such operand: a record in
    /// a statement expression inside `sizeof` waits for that statement,
    /// which never runs, not for the one around the `sizeof`, as GCC adds
    /// the layout to the innermost statement list.
    pub(super) fn unevaluated_layouts(&mut self, syntax: usize) {
        let Some(&start) = self.layouts.starts.get(&syntax) else {
            return;
        };
        for index in start..self.types.runtime_bounds.len() {
            if self.layouts.members.remove(&index).is_some() {
                self.layouts.pending.push(index);
            }
        }
    }

    /// A parameter's specifiers define records whose member bounds were
    /// written from `member_start` (its declarator's from `bound_start`);
    /// unless the parameter is a function definition's, which lays them out
    /// on entry, nothing else evaluates them. A prototype's own bounds stay
    /// unevaluated, as in GCC.
    pub(super) fn parameter_layouts(&mut self, member_start: usize, bound_start: usize) {
        let first = self
            .member_bounds
            .partition_point(|&bound| bound < member_start);
        for index in first..self.member_bounds.len() {
            let bound = self.member_bounds[index];
            if bound < bound_start {
                _ = self.layouts.members.remove(&bound);
                self.layouts.pending.push(bound);
            }
        }
    }

    /// A function definition's type begins.
    pub(super) fn begin_definition_layouts(&mut self) {
        self.layouts.definitions.push(self.layouts.pending.len());
    }

    /// A function definition's type ends: its parameters' records are its
    /// own to lay out on entry.
    pub(super) fn end_definition_layouts(&mut self) {
        if let Some(length) = self.layouts.definitions.pop() {
            self.layouts.pending.truncate(length);
        }
    }

    /// The statement or declaration at `syntax` (its address) begins; it
    /// takes the layouts no evaluation inside it reaches, unless GCC lays
    /// them out at a point inside it, where bcc refuses them (`refusal`).
    pub(super) fn begin_layout_target(&mut self, syntax: usize, refusal: Option<LayoutRefusal>) {
        let refusal = refusal.or_else(|| {
            self.layouts
                .for_declarations
                .contains_key(&syntax)
                .then_some(LayoutRefusal::ForStatement)
        });
        self.layouts.targets.push((
            syntax,
            self.layouts.pending.len(),
            self.bindings.len(),
            refusal,
        ));
        self.work.push(super::Work::EndLayoutTarget);
    }

    /// A statement expression's body begins writing runtime bounds at
    /// `start`; [`Self::end_statement_expression_layouts`] keeps them
    /// inside it.
    pub(super) fn end_statement_expression_layouts(&mut self, start: usize) {
        // Its own statements laid out what they define; nothing in it is
        // laid out for a statement around it, as GCC adds those layouts to
        // the statement expression's own statement list.
        for index in start..self.types.runtime_bounds.len() {
            _ = self.layouts.members.remove(&index);
        }
    }

    /// Retains the layouts the statement or declaration that ends runs
    /// before itself. Where bcc cannot run a bound when and as often as GCC
    /// does, the statement is refused by name instead ([`LayoutRefusal`]):
    /// a bound reading a prototype's parameter or an object declared in the
    /// statement, which has no value before it; one running a statement
    /// expression; and in an omitted operand one evaluating a type of
    /// variable size, whose bounds lowering would run there too.
    pub(super) fn end_layout_target(&mut self) {
        let Some((syntax, start, bindings, refusal)) = self.layouts.targets.pop() else {
            return;
        };
        if self.layouts.pending.len() <= start {
            return;
        }
        let mut bounds = ArenaVec::new_in(self.scratch);
        bounds.extend_from_slice(&self.layouts.pending[start..]);
        self.layouts.pending.truncate(start);
        bounds.sort_unstable();
        bounds.dedup();
        if let Some(reason) = refusal {
            let at = self.types.runtime_bounds[bounds[0]].source_vectors;
            _ = self
                .layouts
                .hoisted
                .insert(syntax, RecordLayouts::Refused(at, reason));
            return;
        }
        let mut work = ArenaVec::new_in(self.scratch);
        let mut names = ArenaVec::new_in(self.scratch);
        for &bound in &bounds {
            let root = self.types.runtime_bounds[bound];
            work.push((root, self.expression_info(root).elided));
        }
        while let Some((expression, omitted)) = work.pop() {
            let refused = |reason| RecordLayouts::Refused(expression.source_vectors, reason);
            // Its statements belong to the operand that holds them.
            if matches!(expression.kind, ExpressionType::StatementExpression(_)) {
                _ = self
                    .layouts
                    .hoisted
                    .insert(syntax, refused(LayoutRefusal::StatementExpression));
                return;
            }
            if omitted && self.variable_type_operand(expression) {
                _ = self
                    .layouts
                    .hoisted
                    .insert(syntax, refused(LayoutRefusal::OmittedVariableType));
                return;
            }
            // A bound typed in an operand code generation omits runs here.
            if let Some(&index) = self
                .expression_indices
                .get(&std::ptr::from_ref(expression).addr())
            {
                self.expressions[index].elided = false;
            }
            if let Some(binding) = self.expression_info(expression).binding {
                if binding >= bindings {
                    let reason = if self.bindings[binding].kind == BindingKind::Parameter {
                        LayoutRefusal::PrototypeParameter
                    } else {
                        LayoutRefusal::SameStatementObject
                    };
                    _ = self.layouts.hoisted.insert(syntax, refused(reason));
                    return;
                }
                if let ExpressionType::Identifier(name) = expression.kind {
                    names.push((binding, name));
                }
            }
            super::emission::labels::expression_children(self.scratch, expression, |child| {
                work.push((child, omitted));
            });
        }
        // What the bounds name is used where they now run, not only in the
        // operand no evaluation reached.
        for (binding, name) in names {
            self.record_binding_use(binding, name);
        }
        let bounds = self.types.tu.alloc_slice_copy(&bounds);
        self.record_bound_origins(bounds, BoundEvaluationSite::Specifiers);
        _ = self
            .layouts
            .hoisted
            .insert(syntax, RecordLayouts::Evaluate(bounds));
    }

    /// Whether `expression` has a type name operand of variably modified
    /// type, whose bounds lowering evaluates with the expression: a cast,
    /// a compound literal, `sizeof`, `_Alignof`, `_Countof`, a builtin's
    /// type operand. C99: §6.7.5.2 paragraph 5, p. 117; PDF p. 129.
    fn variable_type_operand(&self, expression: &Expression<'_>) -> bool {
        let variable = |name: &TypeName<'_>| {
            self.resolved_type_names
                .get(&super::type_name_identity(name))
                .is_some_and(|&ty| self.types.variably_modified(ty))
        };
        match expression.kind {
            | ExpressionType::Cast { target_type, .. } => variable(target_type),
            | ExpressionType::CompoundLiteral { type_name, .. }
            | ExpressionType::SizeofType(type_name)
            | ExpressionType::AlignofType(type_name)
            | ExpressionType::Countof(SyntaxOperand::Type(type_name)) => variable(type_name),
            | ExpressionType::Builtin(b) => b
                .operands
                .iter()
                .any(|operand| matches!(operand, SyntaxOperand::Type(name) if variable(name))),
            | _ => false,
        }
    }
}
