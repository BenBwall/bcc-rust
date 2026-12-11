//! Type-site evaluation facts produced during semantic type construction.
//! GNU extension: GCC Typeof evaluates operands of variably modified type.
//! <https://gcc.gnu.org/onlinedocs/gcc/Typeof.html>
//! C99: §6.5.3.4p2, p. 80; PDF p. 92 (runtime size operands).

use super::{
    Analyzer,
    ArrayBound,
    ExtendedType,
    SyntaxOperand,
    TypeId,
    TypeKind,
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
    util::bump::ArenaVec,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    pub(super) fn record_bound_origins(
        &mut self,
        bounds: &[usize],
        site: super::BoundEvaluationSite,
    ) {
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
        }
        bound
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
    pub(super) fn claim_member_bounds(&mut self, start: usize) {
        let first = self.member_bounds.partition_point(|&bound| bound < start);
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
        }
        let mut bounds = &[][..];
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
