//! GCC's statements for each statement and declaration of a function body:
//! the flat sequence its gimplifier leaves, with the labels it makes for
//! conditions and loops and the scopes it ends in a `finally`.
//! GCC: `gimplify_cond_expr`, `shortcut_cond_expr`, `gimplify_bind_expr`
//! and `gimplify_switch_expr` in `gimplify.cc`; `genericize_c_loop` in
//! `c-gimplify.cc`.
//! C99: §6.8, pp. 131-139; PDF pp. 143-151; §6.7.5.2 paragraphs 4-5,
//! p. 117; PDF p. 129.

use rustc_hash::FxBuildHasher;

use super::{
    Lowering,
    expressions::logical,
    sequence::{
        Gimple,
        LabelKind,
        NO_LABEL,
        Switch,
        first_token,
    },
};
use crate::{
    translation_phases::{
        Context,
        parsing::{
            declaration_syntax::{
                Declaration,
                InitializerType,
            },
            syntax::{
                BlockItem,
                Expression,
                ExpressionSlot,
                Identifier,
                Statement,
                StorageClass,
            },
        },
        semantic_analysis::{
            Analyzer,
            ExpressionType as E,
            TagKind,
            TypeKind,
            UnaryOperator,
            reachability::{
                B,
                ForInitializer,
                S,
            },
            statements::slot_expression,
            unused::GccLocation,
        },
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Appends GCC's statements for `statement`, noting at its end when
    /// that end depends on an approximated step ([`Lowering::approximate`]).
    pub(super) fn gcc_lower(&mut self, l: &mut Lowering<'s>, statement: &'tu Statement<'tu>) {
        let approximations = l.approximations();
        self.gcc_lower_statement(l, statement);
        l.settle_since(approximations);
    }

    fn gcc_lower_statement(&mut self, l: &mut Lowering<'s>, statement: &'tu Statement<'tu>) {
        match statement.kind {
            | S::Compound { items } => {
                let items = items.as_slice();
                // A block with a declaration of its own is a scope.
                let scope = items.iter().any(|item| match *item {
                    | BlockItem::Declaration(_) => true,
                    | BlockItem::Statement(child) => labeled_declaration(child),
                    | BlockItem::FunctionDefinition(_) => false,
                });
                let place = GccLocation::point(first_token(statement));
                let bind = scope.then(|| l.open(place, false));
                let mut effects = Declared::default();
                // The scopes that begin after a declaration with a
                // `cleanup` function, innermost last.
                let mut cleanups: ArenaVec<'s, usize> = ArenaVec::new_in(self.scratch);
                // Whether the statements so far may fall through, as GCC's
                // front end asks before it adds a `break` or a `continue`;
                // a block asks it of its own statements as it lowers them,
                // so that the answer for one inside it is at hand.
                let mut falls = true;
                for item in items {
                    let approximations = l.approximations();
                    let declared = match *item {
                        // GCC's parser drops a jump out after a statement
                        // that cannot fall through (`c_finish_bc_stmt`),
                        // which `block_may_fallthru` answers of trees the
                        // lowering only approximates.
                        | BlockItem::Statement(child)
                            if !falls
                                && matches!(
                                    child.kind,
                                    S::Break | S::Continue | S::NamedBreak(_) | S::NamedContinue(_)
                                ) =>
                        {
                            l.approximate();
                            Declared::default()
                        },
                        // A label may stand before a declaration.
                        | BlockItem::Statement(child) => {
                            l.declared = Declared::default();
                            self.gcc_lower(l, child);
                            if !matches!(child.kind, S::Null) {
                                falls = self.gcc_generic_falls(l, child);
                            }
                            std::mem::take(&mut l.declared)
                        },
                        | BlockItem::Declaration(declaration) => {
                            falls = true;
                            self.gcc_lower_declaration(l, declaration)
                        },
                        | BlockItem::FunctionDefinition(_) => Declared::default(),
                    };
                    l.settle_since(approximations);
                    effects.in_memory |= declared.in_memory;
                    if declared.cleanup {
                        cleanups.push(l.open(place, false));
                    }
                }
                while let Some(cleanup) = cleanups.pop() {
                    l.finish_try(cleanup);
                    l.close(cleanup);
                }
                if let Some(bind) = bind {
                    if effects.in_memory {
                        l.finish_try(bind);
                    }
                    l.close(bind);
                }
                _ = l
                    .generic_falls
                    .insert(std::ptr::from_ref(statement).addr(), falls);
            },
            | S::Declaration(declaration) => {
                let declared = self.gcc_lower_declaration(l, declaration);
                l.declared.in_memory |= declared.in_memory;
                l.declared.cleanup |= declared.cleanup;
            },
            | S::Expression(slot) =>
                if let Some(e) = slot_expression(slot) {
                    self.gcc_lower_expression(l, e);
                },
            | S::Attributed(attributed) =>
                if let Some(form) = self.fallthrough_statement_form(attributed) {
                    // GCC places `[[fallthrough]];` at its `;`.
                    let at = if form.standard {
                        Context::last_source_vector(statement.source_vectors)
                    } else {
                        first_token(statement)
                    };
                    l.sequence.push(Gimple::Fallthrough { at });
                } else {
                    self.gcc_lower(l, attributed.statement);
                },
            | S::Label(name, child) => {
                let quiet = self
                    .context
                    .follows_fallthrough_comment(name.source_vectors);
                let id = l.label();
                l.sequence.push(Gimple::Label {
                    id,
                    kind: LabelKind::User,
                    at: name.source_vectors,
                    quiet,
                    unused: false,
                });
                self.gcc_lower(l, child);
            },
            | S::Case(_, child) | S::Default(child) => self.gcc_lower_case(l, statement, child),
            | S::CaseRange(range) => self.gcc_lower_case(l, statement, range.statement),
            | S::If {
                condition_expression,
                then_statement,
                else_statement,
            } => {
                // The statement's place is its `(`.
                let keyword = first_token(statement);
                let at = GccLocation::point(
                    self.context
                        .following_token_vector(keyword)
                        .unwrap_or(keyword),
                );
                self.gcc_lower_if(
                    l,
                    at,
                    slot_expression(condition_expression),
                    Branch::Statement(then_statement),
                    else_statement.map(Branch::Statement),
                );
            },
            | S::While {
                condition_expression,
                body_statement,
            } => self.gcc_lower_loop(
                l,
                statement,
                Some(condition_expression),
                None,
                body_statement,
                true,
            ),
            | S::DoWhile {
                condition_expression,
                body_statement,
            } => self.gcc_lower_loop(
                l,
                statement,
                Some(condition_expression),
                None,
                body_statement,
                false,
            ),
            | S::For(for_loop) => {
                // A declaration in the first clause gives the loop a scope.
                let place = GccLocation::point(first_token(statement));
                let bind = match for_loop.initializer {
                    | Some(ForInitializer::Declaration(declaration)) => {
                        let bind = l.open(place, false);
                        let declared = self.gcc_lower_declaration(l, declaration);
                        Some((bind, declared.in_memory || declared.cleanup))
                    },
                    | Some(ForInitializer::Expression(slot)) => {
                        if let Some(e) = slot_expression(slot) {
                            self.gcc_lower_expression(l, e);
                        }
                        None
                    },
                    | None => None,
                };
                self.gcc_lower_loop(
                    l,
                    statement,
                    for_loop.condition_expression,
                    for_loop.iteration_expression,
                    for_loop.body_statement,
                    true,
                );
                if let Some((bind, cleanup)) = bind {
                    if cleanup {
                        l.finish_try(bind);
                    }
                    l.close(bind);
                }
            },
            | S::Switch {
                condition_expression,
                body_statement,
            } => {
                if let Some(e) = slot_expression(condition_expression) {
                    self.gcc_lower_operands(l, e);
                }
                self.gcc_lower_switch(l, statement, body_statement);
            },
            | S::Return(value) => {
                // A value is first stored in the function's result.
                if let Some(e) = value.and_then(slot_expression) {
                    self.gcc_lower_operands(l, e);
                    l.sequence.push(Gimple::Statement {
                        at:    GccLocation::point(first_token(e)),
                        falls: true,
                    });
                }
                l.sequence.push(Gimple::Return);
            },
            | S::Goto(_) | S::ComputedGoto(_) => l.sequence.push(Gimple::Goto {
                to:      NO_LABEL,
                located: true,
            }),
            | S::Break => {
                let to = l.breaks.last_mut().map_or(NO_LABEL, |target| {
                    target.1 = true;
                    target.0
                });
                l.sequence.push(Gimple::Goto { to, located: true });
            },
            | S::Continue => {
                let to = l.continues.last_mut().map_or(NO_LABEL, |target| {
                    target.1 = true;
                    target.0
                });
                l.sequence.push(Gimple::Goto { to, located: true });
            },
            // GCC's front end makes a named jump a `goto` to the label of
            // the statement it names (`c_finish_bc_stmt`).
            | S::NamedBreak(_) | S::NamedContinue(_) => {
                let owner = self
                    .named_jump_target(statement)
                    .map(|target| std::ptr::from_ref(target).addr());
                let targets = if matches!(statement.kind, S::NamedBreak(_)) {
                    &mut l.breaks
                } else {
                    &mut l.continues
                };
                let to = targets
                    .iter_mut()
                    .rev()
                    .find(|target| Some(target.2) == owner)
                    .map_or(NO_LABEL, |target| {
                        target.1 = true;
                        target.0
                    });
                l.sequence.push(Gimple::Goto { to, located: true });
            },
            | S::Null | S::LocalLabels(_) => {},
            // Anything else is one statement that falls through.
            | _ => l.sequence.push(Gimple::Statement {
                at:    GccLocation::point(first_token(statement)),
                falls: true,
            }),
        }
    }

    /// GCC's `block_may_fallthru` of `statement` as its front end built
    /// it, before folding and lowering: false after a jump, a call that
    /// does not return, the assignment of such a call's value, or an `if`
    /// both of whose branches are such; true of anything else, a loop or a
    /// `switch` included. A null statement adds nothing to the list it
    /// would end, which the caller skips.
    /// GCC: `block_may_fallthru` in `tree.cc`; `c_block_may_fallthru` in
    /// `c-objc-common.cc`.
    fn gcc_generic_falls(&mut self, l: &mut Lowering<'s>, statement: &'tu Statement<'tu>) -> bool {
        match statement.kind {
            | S::Goto(_)
            | S::ComputedGoto(_)
            | S::Return(_)
            | S::Break
            | S::Continue
            | S::NamedBreak(_)
            | S::NamedContinue(_) => false,
            | S::Compound { items } => {
                // A block lowered already knows; asking again at each level
                // of nested blocks would take time quadratic in their depth.
                if let Some(&falls) = l.generic_falls.get(&std::ptr::from_ref(statement).addr()) {
                    return falls;
                }
                let last = items.iter().rev().find(|item| match **item {
                    | BlockItem::Statement(child) => !matches!(child.kind, S::Null),
                    | BlockItem::Declaration(_) => true,
                    | BlockItem::FunctionDefinition(_) => false,
                });
                match last.copied() {
                    | Some(BlockItem::Statement(child)) => self.gcc_generic_falls(l, child),
                    | _ => true,
                }
            },
            | S::Label(_, child) | S::Case(_, child) | S::Default(child) =>
                self.gcc_generic_falls(l, child),
            | S::CaseRange(range) => self.gcc_generic_falls(l, range.statement),
            | S::If {
                then_statement,
                else_statement,
                ..
            } =>
                self.gcc_generic_falls(l, then_statement)
                    || else_statement.is_none_or(|otherwise| self.gcc_generic_falls(l, otherwise)),
            | S::Expression(slot) =>
                slot_expression(slot).is_none_or(|e| self.gcc_generic_expression_falls(l, e)),
            | _ => true,
        }
    }

    /// [`Self::gcc_generic_falls`] of the expression statement `e`.
    fn gcc_generic_expression_falls(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> bool {
        let e = Self::without_parentheses(e);
        match e.kind {
            // An assignment that converts the call's value, or stores it
            // atomically, is no call.
            | E::Binary {
                operator: B::Assignment,
                left_expression,
                right_expression,
            } => match Self::without_parentheses(right_expression).kind {
                | E::Call {
                    function_expression,
                    ..
                } if self.gcc_assigns_call_unconverted(left_expression, right_expression) =>
                    !self.gcc_callee_does_not_return(l, function_expression),
                | _ => true,
            },
            | E::Call {
                function_expression,
                ..
            } => !self.gcc_callee_does_not_return(l, function_expression),
            | E::Conditional(conditional) =>
                self.gcc_generic_expression_falls(l, conditional.then_expression)
                    || self.gcc_generic_expression_falls(l, conditional.else_expression),
            | _ => true,
        }
    }

    fn gcc_lower_case(
        &mut self,
        l: &mut Lowering<'s>,
        statement: &'tu Statement<'tu>,
        child: &'tu Statement<'tu>,
    ) {
        let at = first_token(statement);
        let quiet = self.context.follows_fallthrough_comment(at);
        let id = l.label();
        l.sequence.push(Gimple::Label {
            id,
            kind: LabelKind::Case,
            at,
            quiet,
            unused: false,
        });
        if let Some(switch) = l.switches.last_mut() {
            switch.default |= matches!(statement.kind, S::Default(_));
        }
        self.gcc_lower(l, child);
    }

    /// GCC's statements for `declaration`: the initializer of each
    /// automatic object, a statement at its name, and the bounds of a
    /// variably modified type, which a pointer or a `typedef` evaluates
    /// there too. What it says of the scope's end is the result: GCC ends
    /// a scope in a `finally` that restores the stack after a variable
    /// length array, marks the storage of an object that lives in memory
    /// dead, and calls a `cleanup` function (`gimplify_bind_expr` in
    /// `gimplify.cc`; `push_cleanup` in `c-typeck.cc`).
    /// C99: §6.7.5.2 paragraphs 4-5, p. 117; PDF p. 129; §6.8 paragraph 3,
    /// p. 131; PDF p. 143. GNU extension: GCC manual, "Common Variable
    /// Attributes" (`cleanup`).
    fn gcc_lower_declaration(
        &mut self,
        l: &mut Lowering<'s>,
        declaration: &'tu Declaration<'tu>,
    ) -> Declared {
        let mut declared = Declared::default();
        let storage = declaration.declaration_specifiers.storage_class;
        let automatic = !matches!(
            storage,
            Some(StorageClass::Static | StorageClass::Extern | StorageClass::Typedef)
        );
        for init in declaration.init_declarators {
            let Some(name) = init.declarator.identifier() else {
                continue;
            };
            let at = GccLocation::point(name.source_vectors);
            let binding = self.gcc_declared_binding(l, name);
            let ty = binding.map(|binding| self.bindings[binding].ty);
            let array = ty.is_some_and(|ty| {
                matches!(
                    self.types.nodes[self.types.non_atomic(ty).index],
                    TypeKind::Array(..)
                )
            });
            // The bounds are evaluated where the declarator is, for an
            // object that is no array and for a `typedef`.
            let bounds = ty.is_some_and(|ty| self.types.variably_modified(ty))
                && (storage == Some(StorageClass::Typedef) || (automatic && !array));
            // The initialization stores the value; a call that it is
            // stores its own.
            let mut falls = true;
            let approximations = l.approximations();
            if automatic
                && let Some(initializer) = init.initializer
                && let InitializerType::AssignmentExpression(value) = initializer.kind
            {
                self.gcc_lower_operands(l, value);
                if let E::Call {
                    function_expression,
                    ..
                } = Self::without_parentheses(value).kind
                    && let Some(binding) = binding
                    && self.gcc_call_initializes(binding, value)
                {
                    falls = !self.gcc_callee_does_not_return(l, function_expression);
                }
            }
            if bounds || (automatic && init.initializer.is_some()) {
                l.sequence.push(Gimple::Statement { at, falls });
            }
            // Whether GCC converts the value of a call that does not return
            // first is approximated.
            if !falls {
                l.approximate();
            }
            l.settle_since(approximations);
            if let (true, Some(binding), Some(ty)) = (automatic, binding, ty) {
                let record = matches!(
                    self.types.nodes[self.types.non_atomic(ty).index],
                    TypeKind::Tag(tag) if self.types.tags[tag].kind != TagKind::Enum
                );
                // GCC marks the storage of an object that is no register
                // dead.
                declared.in_memory |= (array || record || self.gcc_addressable(binding))
                    && !ty.is_volatile()
                    && !self.register_variables.contains_key(&binding);
                declared.cleanup |= self
                    .reachability
                    .cleanup_variables
                    .binary_search(&binding)
                    .is_ok();
            }
        }
        declared
    }

    /// The binding of the object or `typedef` the current function
    /// declares at `name`: its bindings are those made since its own, each
    /// at its declarator's name.
    fn gcc_declared_binding(&self, l: &mut Lowering<'s>, name: Identifier) -> Option<usize> {
        let function = l.function?;
        let declared = l.bindings.get_or_insert_with(|| {
            let mut declared = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
            for binding in function + 1..self.bindings.len() {
                _ = declared.insert(self.bindings[binding].name.source_vectors, binding);
            }
            declared
        });
        declared.get(&name.source_vectors).copied()
    }

    /// GCC's `gimplify_cond_expr` for a condition at `at` with the
    /// branches `then` and `otherwise`, after `shortcut_cond_expr` has
    /// split a condition that is an `&&` or an `||`: an `if` statement, or
    /// a conditional expression whose value is not used.
    pub(super) fn gcc_lower_if(
        &mut self,
        l: &mut Lowering<'s>,
        at: GccLocation,
        condition: Option<&'tu Expression<'tu>>,
        then: Branch<'_, 'tu>,
        otherwise: Option<Branch<'_, 'tu>>,
    ) {
        let approximations = l.approximations();
        self.gcc_lower_if_unsettled(l, at, condition, then, otherwise);
        l.settle_since(approximations);
    }

    fn gcc_lower_if_unsettled(
        &mut self,
        l: &mut Lowering<'s>,
        at: GccLocation,
        condition: Option<&'tu Expression<'tu>>,
        then: Branch<'_, 'tu>,
        otherwise: Option<Branch<'_, 'tu>>,
    ) {
        if condition.is_some_and(|e| !self.gcc_condition_certain(l, e)) {
            l.approximate();
        }
        let condition = condition.map(|e| self.gcc_condition_operand(l, e));
        // A condition that folds to a constant beside an operand it keeps
        // evaluates that operand first.
        let mut value = condition.and_then(|e| self.gcc_condition_truth(l, e));
        if let Some(e) = condition {
            if value.is_none()
                && let Some(kept) = self.gcc_kept_truth(l, e)
            {
                self.gcc_lower_kept(l, e);
                value = Some(kept);
            } else {
                self.gcc_lower_operands(l, e);
            }
        }
        let logical = condition.is_some_and(|e| logical(Self::without_parentheses(e)).is_some());
        if let (true, None, Some(e)) = (logical, value, condition) {
            self.gcc_lower_shortcut(l, e, at, then, otherwise);
            return;
        }
        // The false label of a condition that is always true is one no
        // branch reaches, unless an `else` with side effects follows it;
        // which side effects GCC sees there (`TREE_SIDE_EFFECTS`, which a
        // call of a `const` function or a folded builtin lacks) is
        // approximated.
        let nonzero = value == Some(true)
            && otherwise.is_none_or(|otherwise| self.gcc_branch_is_empty(otherwise));
        if value == Some(true)
            && !nonzero
            && !otherwise.is_some_and(|otherwise| self.gcc_branch_surely_effects(otherwise))
        {
            l.approximate();
        }
        let no = l.label();
        l.sequence.push(Gimple::Cond { no, at });
        let yes = l.label();
        l.push_label(yes, false);
        self.gcc_lower_branch(l, then);
        // A branch that is not there jumps to the end by the condition
        // itself; one that holds nothing leaves a jump with no place.
        let end = if matches!(then, Branch::Nothing) {
            otherwise.is_some().then(|| l.label())
        } else {
            (otherwise.is_some() && l.may_fall_through()).then(|| {
                let end = l.label();
                l.sequence.push(Gimple::Goto {
                    to:      end,
                    located: false,
                });
                end
            })
        };
        // A label no branch reaches is one the code before it runs into.
        l.push_label(no, nonzero);
        if let Some(otherwise) = otherwise {
            self.gcc_lower_branch(l, otherwise);
        }
        if let Some(end) = end {
            l.push_label(end, false);
        }
    }

    fn gcc_lower_branch(&mut self, l: &mut Lowering<'s>, branch: Branch<'_, 'tu>) {
        match branch {
            | Branch::Statement(statement) => self.gcc_lower_substatement(l, statement),
            | Branch::Expression(e) => self.gcc_lower_expression(l, e),
            | Branch::Nothing | Branch::Empty => {},
            | Branch::Else(branch) => self.gcc_lower_if(
                l,
                branch.at,
                Some(branch.condition),
                Branch::Empty,
                Some(*branch.otherwise),
            ),
        }
    }

    /// Whether GCC's tree for `branch` has no side effect
    /// (`TREE_SIDE_EFFECTS`), so that it lowers to nothing.
    fn gcc_branch_is_empty(&self, branch: Branch<'_, 'tu>) -> bool {
        match branch {
            | Branch::Statement(statement) => self.gcc_statement_is_empty(statement),
            | Branch::Expression(e) => !self.computes_more(e, true),
            | Branch::Nothing | Branch::Empty => true,
            | Branch::Else(_) => false,
        }
    }

    /// Whether GCC surely gives `branch` a side effect: one of its
    /// statements, or of those of a block it is, is a jump or an expression
    /// statement that surely has one ([`Self::gcc_surely_effects`]). The
    /// statements inside others are not asked, which keeps a chain of
    /// `else if` linear.
    fn gcc_branch_surely_effects(&self, branch: Branch<'_, 'tu>) -> bool {
        let Branch::Statement(statement) = branch else {
            return false;
        };
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(statement);
        while let Some(statement) = work.pop() {
            match statement.kind {
                | S::Return(_)
                | S::Goto(_)
                | S::ComputedGoto(_)
                | S::Break
                | S::Continue
                | S::NamedBreak(_)
                | S::NamedContinue(_) => return true,
                | S::Expression(slot) =>
                    if slot_expression(slot).is_some_and(|e| self.gcc_surely_effects(e)) {
                        return true;
                    },
                | S::Compound { items } =>
                    for item in items {
                        if let BlockItem::Statement(child) = *item {
                            work.push(child);
                        }
                    },
                | _ => {},
            }
        }
        false
    }

    /// [`Self::gcc_branch_is_empty`] of a statement: a null one, an
    /// expression statement without side effect, or a block of such.
    fn gcc_statement_is_empty(&self, statement: &'tu Statement<'tu>) -> bool {
        match statement.kind {
            | S::Null => true,
            | S::Expression(slot) => slot_expression(slot).is_none_or(|e| !self.computes_more(e, true)),
            | S::Compound { items } => items.iter().all(|item| {
                matches!(*item, BlockItem::Statement(child) if self.gcc_statement_is_empty(child))
            }),
            | _ => false,
        }
    }

    /// GCC's `shortcut_cond_expr` for an `if` whose condition `e` is an
    /// `&&` or an `||`: one jump per operand, the first at the statement's
    /// place and each other at its operator.
    fn gcc_lower_shortcut(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
        at: GccLocation,
        then: Branch<'_, 'tu>,
        otherwise: Option<Branch<'_, 'tu>>,
    ) {
        // Without an `else`, `if (a && b && c) d` is `if (a) if (b) if (c)
        // d`, each `if` but the first at the operator before its operand,
        // with a label of its own after it that no branch reaches when its
        // operand is a constant true.
        if otherwise.is_none()
            && matches!(
                logical(Self::without_parentheses(e)),
                Some((B::LogicalAnd, ..))
            )
        {
            let mut operands = ArenaVec::new_in(self.scratch);
            let mut node = e;
            loop {
                let inner = Self::without_parentheses(self.gcc_folded_condition(l, node));
                match self.gcc_split_condition(l, inner) {
                    | Some((B::LogicalAnd, left, right)) => {
                        operands.push((right, self.gcc_operator_place(inner)));
                        node = left;
                    },
                    | _ => {
                        operands.push((inner, at));
                        break;
                    },
                }
            }
            let mut labels = ArenaVec::with_capacity_in(operands.len(), self.scratch);
            while let Some((operand, place)) = operands.pop() {
                let no = l.label();
                let operand = self.gcc_condition_operand(l, operand);
                let unused = if self
                    .gcc_split_condition(l, Self::without_parentheses(operand))
                    .is_some()
                {
                    self.gcc_lower_condition(l, operand, None, Some(no), place, false);
                    false
                } else {
                    let value = self.gcc_lower_leaf_condition(l, operand);
                    l.sequence.push(Gimple::Cond { no, at: place });
                    value == Some(true)
                };
                labels.push((no, unused));
            }
            self.gcc_lower_branch(l, then);
            while let Some((no, unused)) = labels.pop() {
                l.push_label(no, unused);
            }
            return;
        }
        // Without a `then`, `if (a || b); else d` is `if (a); else if (b);
        // else d`, the second `if` at the operator.
        if let Some(otherwise) = otherwise
            && self.gcc_branch_is_empty(then)
            && let E::Binary {
                operator: B::LogicalOr,
                left_expression,
                right_expression,
            } = Self::without_parentheses(e).kind
        {
            let inner = ElseBranch {
                condition: right_expression,
                at:        self.gcc_operator_place(Self::without_parentheses(e)),
                otherwise: &otherwise,
            };
            let inner = Branch::Else(&inner);
            self.gcc_lower_if(l, at, Some(left_expression), Branch::Nothing, Some(inner));
            return;
        }
        // The `else` branch needs a label if it holds code; otherwise a
        // false condition jumps to the end.
        let start = l.sequence.len();
        let no = l.label();
        self.gcc_lower_condition(l, e, None, Some(no), at, false);
        self.gcc_lower_branch(l, then);
        let Some(otherwise) = otherwise else {
            l.push_label(no, false);
            return;
        };
        let end = l.may_fall_through_since(start).then(|| {
            let end = l.label();
            // This jump takes the place of the statement before it.
            l.sequence.push(Gimple::Goto {
                to:      end,
                located: true,
            });
            end
        });
        l.push_label(no, false);
        self.gcc_lower_branch(l, otherwise);
        if let Some(end) = end {
            l.push_label(end, false);
        }
    }

    /// `if (!condition) branch`, which GCC makes of a conditional
    /// expression whose second operand has no side effect: the jumps of
    /// the condition with `&&` and `||` exchanged.
    pub(super) fn gcc_lower_unless(
        &mut self,
        l: &mut Lowering<'s>,
        at: GccLocation,
        condition: &'tu Expression<'tu>,
        branch: Branch<'_, 'tu>,
    ) {
        let condition = self.gcc_folded_condition(l, condition);
        self.gcc_lower_operands(l, condition);
        let no = l.label();
        self.gcc_lower_condition(l, condition, None, Some(no), at, true);
        self.gcc_lower_branch(l, branch);
        l.push_label(no, false);
    }

    /// GCC's statements for `statement` as the body of an `if` or a loop,
    /// where its parser does not read `[[fallthrough]];` as the statement
    /// it is as a block item ([`Analyzer::note_fallthrough_body`]).
    /// A conditional expression with no side effect is no statement there,
    /// though one in a list of block items stores its value.
    fn gcc_lower_substatement(&mut self, l: &mut Lowering<'s>, statement: &'tu Statement<'tu>) {
        if let S::Expression(slot) = statement.kind
            && let Some(e) = slot_expression(slot)
            && let E::Conditional(_) = self.gcc_relocated_operand(e).kind
            && !self.computes_more(e, true)
        {
            l.approximate();
            return;
        }
        self.gcc_lower(l, statement);
    }

    /// GCC's `shortcut_cond_r`: jumps to `yes` if `e` is true and to `no`
    /// if it is false, falling through for the one that is `None`; for the
    /// negation of `e` if `negated`, where `&&` and `||` change places.
    /// The operands are lowered from a stack of work, so that a chain of
    /// `&&` and `||` of any length takes no native frame per operand.
    fn gcc_lower_condition(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
        yes: Option<u32>,
        no: Option<u32>,
        at: GccLocation,
        negated: bool,
    ) {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(ConditionWork::Condition { e, yes, no, at });
        while let Some(item) = work.pop() {
            let (e, yes, no, at) = match item {
                | ConditionWork::Label(id) => {
                    l.push_label(id, false);
                    continue;
                },
                | ConditionWork::Condition { e, yes, no, at } => (e, yes, no, at),
            };
            let inner = Self::without_parentheses(self.gcc_condition_operand(l, e));
            let Some((operator, left_expression, right_expression)) =
                self.gcc_split_condition(l, inner)
            else {
                // The arm without a target gets a label right after, which
                // no branch reaches if it is the false one of a condition
                // that is always true.
                let value = self.gcc_lower_leaf_condition(l, inner);
                let fresh = l.label();
                l.sequence.push(Gimple::Cond {
                    no: no.unwrap_or(fresh),
                    at,
                });
                if yes.is_none() || no.is_none() {
                    l.push_label(fresh, no.is_none() && !negated && value == Some(true));
                }
                continue;
            };
            let inner_at = self.gcc_operator_place(inner);
            // `&&`, or the negation of `||`: both operands must hold.
            let both = if negated {
                operator == B::LogicalOr
            } else {
                operator == B::LogicalAnd
            };
            // The left operand first, then the right, then the label made
            // for the arm without a target.
            if both {
                let local = no.is_none().then(|| l.label());
                let no = no.or(local);
                if let Some(local) = local {
                    work.push(ConditionWork::Label(local));
                }
                work.push(ConditionWork::Condition {
                    e: right_expression,
                    yes,
                    no,
                    at: inner_at,
                });
                work.push(ConditionWork::Condition {
                    e: left_expression,
                    yes: None,
                    no,
                    at,
                });
            } else {
                let local = yes.is_none().then(|| l.label());
                let yes = yes.or(local);
                if let Some(local) = local {
                    work.push(ConditionWork::Label(local));
                }
                work.push(ConditionWork::Condition {
                    e: right_expression,
                    yes,
                    no,
                    at: inner_at,
                });
                work.push(ConditionWork::Condition {
                    e: left_expression,
                    yes,
                    no: None,
                    at,
                });
            }
        }
    }

    /// The operator and operands of the condition `e` if it is an `&&` or
    /// an `||` that `shortcut_cond_expr` splits: one that folding leaves
    /// as it is, not one it makes a constant beside the operand it keeps
    /// ([`Self::gcc_kept_truth`]).
    fn gcc_split_condition(
        &self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> Option<(B, &'tu Expression<'tu>, &'tu Expression<'tu>)> {
        logical(e).filter(|_| self.gcc_kept_truth(l, e).is_none())
    }

    /// The condition `e` as the gimplifier reads it, after the folding of
    /// its operands ([`Self::gcc_folded_condition`]): the left operands of
    /// a comma are statements before it (`gimplify_compound_expr`).
    fn gcc_condition_operand(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> &'tu Expression<'tu> {
        let mut e = self.gcc_folded_condition(l, e);
        while let E::Binary {
            operator: B::Comma,
            left_expression,
            right_expression,
        } = Self::without_parentheses(e).kind
        {
            self.gcc_lower_expression(l, left_expression);
            e = self.gcc_folded_condition(l, right_expression);
        }
        e
    }

    /// The statements before the conditional jump of the condition `e`,
    /// which is neither `&&` nor `||`, and the constant it folds to, if
    /// it does.
    fn gcc_lower_leaf_condition(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
    ) -> Option<bool> {
        if let Some(value) = self.gcc_condition_truth(l, e) {
            return Some(value);
        }
        let kept = self.gcc_kept_truth(l, e);
        if kept.is_some() {
            self.gcc_lower_kept(l, e);
        }
        kept
    }

    /// GCC's `genericize_c_loop`: the body first, then the condition,
    /// which a `while` or `for` loop jumps to on entry; a constant
    /// condition leaves a plain jump back, or none.
    fn gcc_lower_loop(
        &mut self,
        l: &mut Lowering<'s>,
        statement: &'tu Statement<'tu>,
        condition: Option<ExpressionSlot<'tu>>,
        step: Option<ExpressionSlot<'tu>>,
        body: &'tu Statement<'tu>,
        condition_first: bool,
    ) {
        let written = condition.and_then(slot_expression);
        // A condition folded in a way the lowering approximates may leave
        // GCC's loop without the jump it begins with, or with one.
        if written.is_some_and(|e| !self.gcc_condition_certain(l, e)) {
            l.approximate_start();
            l.approximate();
        }
        let condition = written.map(|e| self.gcc_folded_condition(l, e));
        let value = condition.and_then(|e| self.gcc_condition_truth(l, e));
        let never = value == Some(false);
        let always = condition.is_none() || value == Some(true);
        let (top, entry, exit, next) = (l.label(), l.label(), l.label(), l.label());
        let jump = Gimple::Goto {
            to:      NO_LABEL,
            located: true,
        };
        if condition_first && never {
            l.sequence.push(Gimple::Goto {
                to:      exit,
                located: true,
            });
        } else if condition_first && !always {
            l.sequence.push(Gimple::Goto {
                to:      entry,
                located: true,
            });
        }
        if !never {
            l.push_label(top, false);
        }
        let owner = std::ptr::from_ref(statement).addr();
        l.breaks.push((exit, never && condition_first, owner));
        l.continues.push((next, false, owner));
        // GCC's front end leaves out a body or a step that has no side
        // effect (`append_to_statement_list`).
        if self.gcc_statement_effects(body) {
            self.gcc_lower_substatement(l, body);
        }
        let continued = l.continues.pop().is_some_and(|target| target.1);
        let broken = l.breaks.pop().is_some_and(|target| target.1);
        if continued {
            l.push_label(next, false);
        }
        if let Some(e) = step.and_then(slot_expression)
            && self.computes_more(e, true)
        {
            self.gcc_lower_expression(l, e);
        }
        if never {
            if broken {
                l.push_label(exit, false);
            }
            return;
        }
        if always {
            l.sequence.push(jump);
            if broken {
                l.push_label(exit, false);
            }
            return;
        }
        if condition_first {
            l.push_label(entry, false);
        }
        if let Some(e) = condition {
            self.gcc_lower_operands(l, e);
        }
        // The place is the tree's as written, whatever folding left of it.
        let at = written.map_or_else(
            || GccLocation::point(first_token(statement)),
            |e| self.gcc_condition_place(e),
        );
        l.sequence.push(Gimple::Cond { no: exit, at });
        l.push_label(exit, false);
    }

    /// Whether GCC's front end marks the tree of `statement` as having a
    /// side effect (`TREE_SIDE_EFFECTS`): any statement but a null one, an
    /// expression statement without a side effect, and a block without
    /// declarations or an `if` with a condition without one, of such
    /// statements only.
    fn gcc_statement_effects(&self, statement: &'tu Statement<'tu>) -> bool {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(statement);
        while let Some(statement) = work.pop() {
            match statement.kind {
                | S::Null => {},
                | S::Expression(slot) =>
                    if slot_expression(slot).is_some_and(|e| self.computes_more(e, true)) {
                        return true;
                    },
                | S::Compound { items } =>
                    for item in items {
                        match *item {
                            | BlockItem::Statement(child) => work.push(child),
                            | _ => return true,
                        }
                    },
                | S::If {
                    condition_expression,
                    then_statement,
                    else_statement,
                } => {
                    if slot_expression(condition_expression)
                        .is_none_or(|e| self.computes_more(e, true))
                    {
                        return true;
                    }
                    work.push(then_statement);
                    work.extend(else_statement);
                },
                | _ => return true,
            }
        }
        false
    }

    /// Where GCC places a loop's condition: at its tree, or at its first
    /// token when the tree is a name or a call compared with zero there.
    fn gcc_condition_place(&self, e: &'tu Expression<'tu>) -> GccLocation {
        let inner = Self::without_parentheses(e);
        let truth = matches!(
            inner.kind,
            E::Binary {
                operator: B::Equal
                    | B::NotEqual
                    | B::LessThan
                    | B::GreaterThan
                    | B::LessThanOrEqual
                    | B::GreaterThanOrEqual
                    | B::LogicalAnd
                    | B::LogicalOr,
                ..
            } | E::Unary {
                operator: UnaryOperator::LogicalNot,
                ..
            }
        );
        match self.gcc_location(e) {
            | Some(location) if truth => location,
            | _ => GccLocation::point(first_token(e)),
        }
    }

    /// A nested `switch`: its own check first, as GCC gimplifies it. One
    /// that ends in a label GCC made (its `break` label, or the `default`
    /// label GCC adds to one that has none) is then a scope in the
    /// sequence around it, which GCC makes so as to find its end; any
    /// other is the `switch` statement, which never falls through, and
    /// then its statements there (`gimplify_switch_expr`).
    fn gcc_lower_switch(
        &mut self,
        l: &mut Lowering<'s>,
        statement: &'tu Statement<'tu>,
        body: &'tu Statement<'tu>,
    ) {
        let at = GccLocation::point(first_token(statement));
        let bind = l.open(at, true);
        let exit = l.label();
        l.breaks
            .push((exit, false, std::ptr::from_ref(statement).addr()));
        l.switches.push(Switch { default: false });
        let start = l.sequence.len();
        self.gcc_lower(l, body);
        let switch = l.switches.pop().unwrap_or(Switch { default: false });
        let broken = l.breaks.pop().is_some_and(|target| target.1);
        self.gcc_check_sequence(l, start);
        if !switch.default {
            let id = l.label();
            l.push_label(id, false);
        }
        if broken {
            l.sequence.push(Gimple::BreakLabel);
        }
        if broken || !switch.default {
            l.close(bind);
        } else {
            l.sequence[bind] = Gimple::Statement { at, falls: false };
        }
    }
}

/// Whether `statement` is a declaration under labels, which C23 lets a
/// label stand before.
fn labeled_declaration(statement: &Statement<'_>) -> bool {
    match statement.kind {
        | S::Declaration(_) => true,
        | S::Label(_, child) | S::Case(_, child) | S::Default(child) => labeled_declaration(child),
        | S::CaseRange(range) => labeled_declaration(range.statement),
        | _ => false,
    }
}

/// What a declaration says of the end of its scope.
#[derive(Clone, Copy, Default)]
pub(super) struct Declared {
    /// An object GCC keeps in memory, whose storage it marks dead there,
    /// or a variable length array, after which it restores the stack.
    pub(super) in_memory: bool,
    /// An object with a `cleanup` function, called there: the `finally`
    /// begins after the declaration.
    pub(super) cleanup:   bool,
}

/// One branch of a condition.
#[derive(Clone, Copy)]
pub(super) enum Branch<'a, 'tu> {
    Statement(&'tu Statement<'tu>),
    /// An operand of a conditional expression whose value is not used.
    Expression(&'tu Expression<'tu>),
    /// No branch: the condition jumps past the other one itself.
    Nothing,
    /// A branch that holds nothing, after which GCC still jumps over the
    /// other one.
    Empty,
    /// `if (condition); else otherwise`, which `shortcut_cond_expr` makes
    /// of the right operand of an `||` that has no `then`.
    Else(&'a ElseBranch<'a, 'tu>),
}

/// The `if` of a [`Branch::Else`], apart so that the branch stays as small
/// as its other forms.
pub(super) struct ElseBranch<'a, 'tu> {
    condition: &'tu Expression<'tu>,
    at:        GccLocation,
    otherwise: &'a Branch<'a, 'tu>,
}

/// One step of [`Analyzer::gcc_lower_condition`].
#[derive(Clone, Copy)]
enum ConditionWork<'tu> {
    Condition {
        e:   &'tu Expression<'tu>,
        yes: Option<u32>,
        no:  Option<u32>,
        at:  GccLocation,
    },
    Label(u32),
}
