//! Iterative traversal of declarations, nested scopes and expression type
//! names. C99: scopes §6.2.1, pp. 29-30; PDF pp. 41-42; statements §6.8,
//! pp. 131-139; PDF pp. 143-151. Expression constraints run after their
//! children.

use super::{
    Analyzer,
    ScopeKind,
    Work,
    functions::{
        FunctionWork,
        extension_marked,
    },
};
use crate::translation_phases::parsing::{
    SpecifierExtension,
    declaration_syntax::DeclarationSpecifiers,
    syntax::{
        BinaryOperator,
        Expression,
        ExpressionSlot,
        ExpressionType,
        ForInitializer,
        Statement,
        StatementType,
        UnaryOperator,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Resolve type names and type children before the enclosing expression.
    /// C99: §6.7.6, p. 122; PDF p. 134.
    pub(super) fn expression(&mut self, e: &'tu Expression<'tu>) {
        use ExpressionType as E;
        if self
            .expression_indices
            .contains_key(&std::ptr::from_ref(e).addr())
        {
            return;
        }
        self.control.expression(e);
        self.discover_implicit_callee(e);
        if !e.recovered
            && let E::LabelAddress(name) = e.kind
        {
            self.label_address(e, name);
        }
        // Reserved builtin designators need their binding even before a
        // compile-time selection becomes a callee, or an address is checked.
        // GNU extension: GCC "Other Builtins"; C99 §7.1.3p1, p. 166;
        // PDF p. 178 (implementation-reserved identifiers).
        if !e.recovered
            && let E::Identifier(name) = e.kind
            && self.builtin_name(name)
        {
            self.implicit_function(e);
        }
        if matches!(e.kind, E::SizeofExpr(_) | E::SizeofType(_)) {
            self.enter_sizeof(e);
        }
        if matches!(
            e.kind,
            E::SizeofExpr(_) | E::SizeofType(_) | E::AlignofExpr(_) | E::AlignofType(_)
        ) || super::builtins::offsetof_call(e)
        {
            self.note_operand_start(std::ptr::from_ref(e).addr());
        }
        if matches!(e.kind, E::AlignofExpr(_) | E::AlignofType(_)) {
            self.enter_reference_context(None);
        }
        self.taint(
            e.recovered
                || matches!(e.kind, E::Builtin(b) if !super::builtins::modeled(b.keyword))
                || matches!(e.kind, E::Countof(_)),
        );
        let branch = self.begin_branch_operand(e);
        self.enter_expression(e);
        if Self::runs_at_run_time(e) {
            self.enter_runtime_nans();
        }
        self.work.push(Work::ExpressionDone(e));
        match e.kind {
            | E::Parenthesized { expression }
            | E::Unary {
                operand_expression: expression,
                ..
            }
            | E::SizeofExpr(expression)
            | E::AlignofExpr(expression) => self.work.push(Work::Expression(expression)),
            | E::Binary {
                left_expression,
                right_expression,
                operator,
            } => {
                if operator == BinaryOperator::Comma {
                    self.discard_expression_result(left_expression);
                    if self.unused.tracking {
                        self.note_discarded(left_expression);
                    }
                }
                let live = match operator {
                    | BinaryOperator::LogicalAnd => Some(true),
                    | BinaryOperator::LogicalOr => Some(false),
                    | _ => None,
                };
                if live.is_some() {
                    if !branch {
                        self.work.push(Work::FunctionWork(FunctionWork::ScalarLogicalEnd(e)));
                    }
                    // The scalar logical visitor emits its nonconstant left
                    // operand through EmitBranchOnBoolExpr too. Its nested
                    // logical operands therefore share the branch policy.
                    self.branch_condition(left_expression);
                    self.work
                        .push(Work::FunctionWork(FunctionWork::RestoreElided(
                            self.functions.elided,
                        )));
                    self.work
                        .push(Work::FunctionWork(FunctionWork::RestoreUnvisited(
                            self.functions.unvisited,
                        )));
                    self.work.push(Work::FunctionWork(FunctionWork::RestoreDead(
                        self.functions.dead,
                    )));
                    self.work
                        .push(Work::FunctionWork(FunctionWork::RestoreSkippedOperand(
                            self.functions.skipped_operand,
                        )));
                }
                if let Some(live) = live {
                    self.work.push(Work::SkippedOperand(left_expression, live, false));
                }
                self.work.push(Work::Expression(right_expression));
                if let Some(live) = live.filter(|_| !branch) {
                    self.dead_arm(left_expression, live, Some(right_expression));
                }
                // Before the dead-arm work runs, as this is a stack: its limit
                // on optional locals applies to the work right after it, the
                // right operand.
                if let Some(live) = live {
                    self.work.push(Work::FunctionWork(FunctionWork::DecidedOperand(
                        left_expression,
                        live,
                    )));
                    self.work.push(Work::SkippedOperand(left_expression, live, true));
                }
                if live.is_some() && !branch {
                    self.begin_condition_references(left_expression);
                }
                self.work.push(Work::Expression(left_expression));
            },
            | E::Conditional(c) | E::OmittedConditional(c) => {
                // The result type is known only after both arms. Clang's
                // complex and aggregate emitters preserve both arms even
                // for a folded condition; scalar emission skips one.
                let outer = self.skipped_state();
                self.work
                    .push(Work::FunctionWork(FunctionWork::ConditionalMark(
                        e, 2, outer, self.functions.elided,
                    )));
                for (arm, live, mark) in [(c.else_expression, false, 1), (c.then_expression, true, 0)] {
                    self.work.push(Work::SkippedOperand(c.condition_expression, live, false));
                    if branch {
                        self.work.push(Work::Expression(arm));
                    } else {
                        self.work.push(Work::FunctionWork(FunctionWork::ConditionalArm {
                            owner: e,
                            arm,
                            live,
                            outer,
                            outer_elided: self.functions.elided,
                        }));
                    }
                    self.work.push(Work::SkippedOperand(c.condition_expression, live, true));
                    self.work.push(Work::FunctionWork(FunctionWork::ConditionalMark(
                        e, mark, outer, self.functions.elided,
                    )));
                }
                // GNU `x ?: y` binds its common operand before folding the
                // condition (Clang `OpaqueValueMapping`), so it is always
                // emitted. GNU extension: GCC manual, "Conditionals".
                if matches!(e.kind, E::Conditional(_)) {
                    self.begin_condition_references(c.condition_expression);
                }
                self.work.push(Work::Expression(c.condition_expression));
            },
            | E::Cast {
                target_type,
                operand_expression,
            } => {
                self.work.push(Work::FunctionWork(FunctionWork::CastOperand(operand_expression)));
                self.work.push(Work::TypeName(target_type, false));
            },
            | E::SizeofType(name) | E::AlignofType(name) => {
                self.work.push(Work::DiscardType);
                self.work.push(Work::TypeName(name, false));
            },
            | E::CompoundLiteral {
                type_name,
                initializer,
            } => {
                _ = self.work.pop();
                if Self::constexpr_storage(type_name.declaration_specifiers.extensions) {
                    self.underspecified += 1;
                    self.work.push(Work::EndUnderspecified);
                }
                self.work.push(Work::CompoundInitializer(e, initializer));
                self.work.push(Work::DiscardType);
                // Clang recovers folded bounds here, where C99 §6.5.2.5p1
                // requires a non-VLA type (p. 75; PDF p. 87).
                if let Some(declarator) = type_name.declarator {
                    _ = self.compound_literal_sites.insert(
                        declarator.kind.as_slice().as_ptr().addr(),
                        crate::translation_phases::Context::first_token_vector(e.source_vectors),
                    );
                }
                self.work.push(Work::TypeName(type_name, true));
            },
            | E::Call {
                function_expression,
                arguments,
            } => {
                self.work.push(Work::FunctionWork(FunctionWork::CallArguments(
                    function_expression,
                    arguments,
                )));
                self.mark_implicit_callee(function_expression);
                self.work.push(Work::Expression(function_expression));
            },
            | E::DirectMember {
                base_expression, ..
            }
            | E::IndirectMember {
                base_expression, ..
            } => self.work.push(Work::Expression(base_expression)),
            | E::StatementExpression(_) if self.statement_expression_outside_function(e) =>
                self.refuse_statement_expression(e),
            | E::StatementExpression(s) => {
                self.work.push(Work::EndStatementExpressionLayouts(
                    self.types.runtime_bounds.len(),
                ));
                self.note_statement_expression();
                // Code generation resumes after the statement expression
                // even when its body jumps away.
                self.begin_statement_expression_selections();
                self.begin_statement_expression(s);
                self.enter_statement_expression(e.source_vectors);
                self.begin_nested_full_expressions(
                    super::reachability::Nested::StatementExpression,
                );
                // Clang checks each full expression inside as its own, an
                // operand that a constant or a selection skips included, and
                // queues its warnings about code that runs for its graph to
                // decide, which does not hold what a selection drops
                // ([`super::reachability`]).
                if self.functions.skipped_operand
                    && self.context.configuration.compiler_identity().rules()
                        == crate::configuration::RuleSet::Clang
                {
                    self.work.push(Work::FunctionWork(
                        FunctionWork::RestoreSkippedOperand(true),
                    ));
                    self.functions.skipped_operand = false;
                }
                self.work.push(Work::Statement(s, true));
            },
            | E::Generic(g) => {
                // Code generation continues after the selection in the
                // block its selected association ends in, which the
                // selection restores (`skip_unselected_generic`).
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreOrphan(
                        self.functions.emission.orphan,
                    )));
                // Only the selected association is evaluated, which is not
                // known until they are all typed; warnings about evaluation
                // err toward silence in any of them.
                self.work
                    .push(Work::FunctionWork(FunctionWork::LeaveGeneric(
                        self.functions.skipped_operand,
                    )));
                self.functions.skipped_operand = true;
                self.functions.generic_selections += 1;
                // Marks around each operand let the selection skip the
                // references code generation does not emit.
                for association in g.associations.iter().rev() {
                    self.work
                        .push(Work::FunctionWork(FunctionWork::GenericMark(g)));
                    if let Some(name) = association.type_name {
                        self.work.push(Work::GenericAssociation(g, name, false));
                    }
                    self.work.push(Work::Expression(association.expression));
                    if let Some(name) = association.type_name {
                        self.work.push(Work::GenericAssociation(g, name, true));
                    }
                    self.work
                        .push(Work::FunctionWork(FunctionWork::GenericMark(g)));
                    if let Some(name) = association.type_name {
                        self.syntax_operand(super::SyntaxOperand::Type(name));
                    }
                }
                self.work
                    .push(Work::FunctionWork(FunctionWork::GenericMark(g)));
                self.work.push(Work::Unevaluated(false));
                self.syntax_operand(g.controlling);
                self.work.push(Work::Unevaluated(true));
                self.work
                    .push(Work::FunctionWork(FunctionWork::GenericMark(g)));
            },
            | E::Countof(operand) => self.syntax_operand(operand),
            | E::Builtin(b)
                if b.keyword == crate::translation_phases::preprocessing::KeywordTokenType::BuiltinChooseExpr =>
            {
                // The condition is analyzed first, so the operand Clang does
                // not select is skipped as it is analyzed (`DeadArm`): only
                // the selected one's calls and joins move the insertion
                // state, and the restore below in the general arm is not
                // needed.
                if let [super::SyntaxOperand::Expression(condition), super::SyntaxOperand::Expression(yes), super::SyntaxOperand::Expression(no)] = &*b.operands {
                    self.work.push(Work::FunctionWork(FunctionWork::RestoreElided(self.functions.elided)));
                    self.work.push(Work::FunctionWork(FunctionWork::RestoreDead(self.functions.dead)));
                    // Each operand starts from the selections around the
                    // builtin; the one not selected adds itself.
                    let selections = self.functions.selections;
                    self.work.push(Work::FunctionWork(FunctionWork::RestoreSelections(selections)));
                    self.work.push(Work::Expression(no));
                    self.dead_arm(condition, false, None);
                    self.work.push(Work::FunctionWork(FunctionWork::RestoreSelections(selections)));
                    self.work.push(Work::Expression(yes));
                    self.dead_arm(condition, true, None);
                    self.begin_condition_references(condition);
                    // The condition is an integer constant expression
                    // (GCC manual, "Other Builtins").
                    self.work.push(Work::TranslationNans(false));
                    self.work.push(Work::Expression(condition));
                    self.work.push(Work::TranslationNans(true));
                }
            },
            | E::Builtin(b) => {
                // Code generation emits only the selected operand of
                // `__builtin_choose_expr`, which is known once both are
                // analyzed; a call in either that does not return leaves
                // the code after it emitted, as without the model, and a
                // join in either is kept.
                if b.keyword
                    == crate::translation_phases::preprocessing::KeywordTokenType::BuiltinChooseExpr
                {
                    self.work
                        .push(Work::FunctionWork(FunctionWork::RestoreUnjoinedOrphan(
                            self.functions.emission.orphan,
                        )));
                }
                for &member in b.members.iter().rev() {
                    if let super::super::parsing::OffsetMember::Index(index) = member {
                        self.work.push(Work::Expression(index));
                    }
                }
                for &operand in b.operands.iter().rev() {
                    self.syntax_operand(operand);
                }
            },
            | _ => {},
        }
    }

    /// C99: §6.8.1-§6.8.6.4, pp. 131-139; PDF pp. 143-151.
    pub(super) fn statement(&mut self, s: &'tu Statement<'tu>, new_scope: bool) {
        use StatementType as S;

        use super::statements::StatementWork as W;
        self.taint(s.recovered);
        // A compound statement's own statements and declarations take the
        // record layouts no evaluation reaches (`bound_sites.rs`).
        // GCC lays out a record in a `for` statement's clauses after its
        // initializer, and one in a `case` label where only a fall through
        // reaches it, which bcc refuses (`bound_sites.rs`).
        if !matches!(s.kind, S::Compound { .. }) {
            let refusal = match s.kind {
                | S::For(_) => Some(super::LayoutRefusal::ForStatement),
                | S::Case(..) | S::CaseRange(_) => Some(super::LayoutRefusal::CaseLabel),
                | _ => None,
            };
            self.begin_layout_target(std::ptr::from_ref(s).addr(), refusal);
        }
        let value_statement = self
            .functions
            .emission
            .value_statements
            .contains_key(&std::ptr::from_ref(s).addr());
        let simple = matches!(
            s.kind,
            S::Null
                | S::Compound { .. }
                | S::Declaration(_)
                | S::Attributed(_)
                | S::Label(..)
                | S::Case(..)
                | S::CaseRange(_)
                | S::Default(_)
                | S::Goto(_)
                | S::Break
                | S::Continue
                | S::NamedBreak(_)
                | S::NamedContinue(_)
                | S::LocalLabels(_)
                | S::SehLeave
        );
        let omitted = if self.functions.dead && !simple && !value_statement {
            if self.statement_contains_label(s, false) {
                // Clang EmitStmt ensures an insertion point for a label.
                self.functions.dead = false;
                false
            } else {
                true
            }
        } else {
            false
        };
        if (omitted || self.folded_statement_elided(s)) && !self.functions.elided {
            // Clang EmitSimpleStmt handles declarations and compounds even
            // without an insertion point; EmitStmt skips other label-free
            // statements, including all declarations nested inside them.
            self.work
                .push(Work::FunctionWork(FunctionWork::RestoreElided(false)));
            self.work.push(Work::FunctionWork(FunctionWork::RestoreDead(
                self.functions.dead,
            )));
            self.work
                .push(Work::FunctionWork(FunctionWork::RestoreOrphan(
                    self.functions.emission.orphan,
                )));
            self.functions.elided = true;
        }
        // Code generation skips such a statement whole, unlike a block or a
        // declaration, whose static objects it still emits. An expression
        // statement decides this once a statement expression's value
        // statement has been resumed ([`Self::begin_expression_statement`]).
        if self.functions.dead
            && !self.functions.unvisited
            && matches!(
                s.kind,
                S::If { .. }
                    | S::Switch { .. }
                    | S::While { .. }
                    | S::DoWhile { .. }
                    | S::For(_)
                    | S::Return(_)
                    | S::ComputedGoto(_)
                    | S::Asm(_)
                    | S::MsAsm(_)
                    | S::Seh(_)
            )
        {
            self.work
                .push(Work::FunctionWork(FunctionWork::RestoreUnvisited(false)));
            self.functions.unvisited = true;
        }
        self.note_fallthrough_positions(s);
        let outside = self.control.current;
        if let Some(id) = self.control.statement(s) {
            self.control.statements[id.0].elided = self.functions.elided;
        }
        self.work.push(Work::StatementWork(W::RetainTail(s)));
        match s.kind {
            | S::Compound { items } => {
                self.enter_fenv_block(s);
                self.check_empty_loop_bodies(items.as_slice());
                self.check_gcc_statement_attributes(items.as_slice());
                if !new_scope {
                    self.work.push(Work::StatementWork(W::FinishStatement(s)));
                }
                if new_scope {
                    self.enter(ScopeKind::Block);
                    self.note_scope_end(s.source_vectors);
                    self.work.push(Work::PopScope);
                    if let Some(outside) = outside {
                        self.work
                            .push(Work::StatementWork(W::NormalExit(s, outside)));
                    }
                }
                for &item in items.iter().rev() {
                    self.work.push(Work::BlockItem(item));
                }
            },
            | S::Declaration(d) => self.work.push(Work::Declaration(d)),
            | S::Attributed(s) => {
                self.attributes.on_statement = Some(s.statement.source_vectors);
                self.check_attribute_list(s.attributes);
                self.attributes.on_statement = None;
                self.check_fallthrough_attribute(s);
                self.check_musttail_attribute(s);
                self.work.push(Work::Statement(s.statement, new_scope));
            },
            | S::Label(name, child) => {
                _ = self.label(s, name, true);
                self.note_loop_name(name, child);
                // A label is a jump target: code generation emits from it,
                // in a block that the code before it can branch to.
                self.functions.dead = false;
                self.functions.emission.orphan = None;
                self.work.push(Work::Statement(child, new_scope));
            },
            | S::Goto(name) => {
                _ = self.label(s, name, false);
                self.functions.dead = true;
            },
            | S::LocalLabels(names) => self.local_labels(names),
            | S::Default(child) => {
                self.functions.dead = self.switch_label_dead(s);
                // The parser already diagnoses duplicate defaults, preserving
                // its established diagnostic and recovery contract.
                self.switch_label(s, s.source_vectors);
                self.work.push(Work::Statement(child, new_scope));
            },
            | S::Case(expression, child) => {
                self.functions.dead = self.switch_label_dead(s);
                self.work.push(Work::Statement(child, new_scope));
                self.case_label(s, expression, None, s.source_vectors);
            },
            | S::CaseRange(c) => {
                self.functions.dead = self.switch_label_dead(s);
                self.work.push(Work::Statement(c.statement, new_scope));
                self.case_label(s, c.lower, Some(c.upper), s.source_vectors);
            },
            | S::If {
                condition_expression,
                then_statement,
                else_statement,
            } => {
                self.check_empty_body(s);
                if self.enter_statement_block(false) {
                    self.work.push(Work::PopScope);
                }
                if let Some(outside) = outside {
                    self.work
                        .push(Work::StatementWork(W::NormalExit(s, outside)));
                }
                // Code after the statement is skipped when both arms end
                // skipped, a missing `else` being an empty arm.
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreUnvisited(
                        self.functions.unvisited,
                    )));
                self.work.push(Work::FunctionWork(FunctionWork::JoinArms(
                    self.functions.elided,
                )));
                if else_statement.is_none() {
                    self.check_dangling_else(s, then_statement);
                }
                let condition = super::statements::slot_expression(condition_expression);
                if let Some(child) = else_statement {
                    self.work.push(Work::StatementWork(W::Substatement(child)));
                }
                if let Some(condition) = condition {
                    self.dead_statement_arm(s, condition, false, else_statement);
                }
                self.work.push(Work::FunctionWork(FunctionWork::ThenEnd));
                self.work
                    .push(Work::StatementWork(W::Substatement(then_statement)));
                if let Some(condition) = condition {
                    self.dead_statement_arm(s, condition, true, Some(then_statement));
                }
                self.work.push(Work::Condition(
                    condition_expression,
                    false,
                    s.source_vectors,
                ));
                if let Some(condition) = condition {
                    self.begin_condition_references(condition);
                    self.branch_condition(condition);
                }
                self.expression_slot(condition_expression);
            },
            | S::Switch {
                condition_expression,
                body_statement,
            } => {
                self.note_switch_statement();
                self.check_empty_body(s);
                if self.enter_statement_block(false) {
                    self.work.push(Work::PopScope);
                }
                if let Some(outside) = outside {
                    self.work
                        .push(Work::StatementWork(W::NormalExit(s, outside)));
                }
                // The body is skipped up to its first case label, which
                // resumes the code around the switch, as does its end
                // unless a folded switch's selected statements end skipped.
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreSwitchDead(
                        self.functions.switch_dead,
                    )));
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreUnvisited(
                        self.functions.unvisited,
                    )));
                self.work.push(Work::FunctionWork(FunctionWork::SwitchEnd(
                    self.functions.dead,
                )));
                self.functions.switch_dead = self.functions.dead;
                self.work.push(Work::StatementWork(W::SwitchReady(
                    s,
                    condition_expression,
                    body_statement,
                )));
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreDead(true)));
                self.work.push(Work::Condition(
                    condition_expression,
                    true,
                    s.source_vectors,
                ));
                if let Some(condition) = super::statements::slot_expression(condition_expression) {
                    self.begin_condition_references(condition);
                }
                self.expression_slot(condition_expression);
            },
            | S::While {
                condition_expression,
                body_statement,
            }
            | S::DoWhile {
                condition_expression,
                body_statement,
            } => {
                self.check_empty_body(s);
                if self.enter_statement_block(false) {
                    self.work.push(Work::PopScope);
                }
                if let Some(outside) = outside {
                    self.work
                        .push(Work::StatementWork(W::NormalExit(s, outside)));
                }
                self.work.push(Work::FunctionWork(FunctionWork::LoopEnd(
                    s,
                    self.functions.dead,
                )));
                if matches!(s.kind, S::DoWhile { .. }) {
                    self.work.push(Work::Condition(
                        condition_expression,
                        false,
                        s.source_vectors,
                    ));
                    self.expression_slot(condition_expression);
                    self.work
                        .push(Work::StatementWork(W::LoopBody(s, body_statement)));
                } else {
                    self.work
                        .push(Work::StatementWork(W::LoopBody(s, body_statement)));
                    self.work.push(Work::Condition(
                        condition_expression,
                        false,
                        s.source_vectors,
                    ));
                    self.expression_slot(condition_expression);
                }
            },
            | S::For(f) => {
                if self.enter_statement_block(false) {
                    self.note_scope_end(s.source_vectors);
                    self.work.push(Work::PopScope);
                }
                if let Some(outside) = outside {
                    self.work
                        .push(Work::StatementWork(W::NormalExit(s, outside)));
                }
                self.work.push(Work::FunctionWork(FunctionWork::LoopEnd(
                    s,
                    self.functions.dead,
                )));
                self.work
                    .push(Work::StatementWork(W::LoopBody(s, f.body_statement)));
                if let Some(e) = f.iteration_expression {
                    if let ExpressionSlot::Parsed(expression) = e {
                        self.discard_expression_result(expression);
                        self.discarded_value(expression);
                    }
                    self.expression_slot(e);
                }
                if let Some(e) = f.condition_expression {
                    self.work.push(Work::Condition(e, false, s.source_vectors));
                    self.expression_slot(e);
                }
                if let Some(initializer) = f.initializer {
                    match initializer {
                        | ForInitializer::Declaration(d) => {
                            _ = self
                                .layouts
                                .for_declarations
                                .insert(std::ptr::from_ref(d).addr(), ());
                            self.report_for_declaration(d.source_vectors);
                            self.for_declaration(d);
                            self.work.push(Work::Declaration(d));
                        },
                        | ForInitializer::Expression(e) => {
                            if let ExpressionSlot::Parsed(expression) = e {
                                self.discard_expression_result(expression);
                                self.discarded_value(expression);
                            }
                            self.expression_slot(e);
                        },
                    }
                }
            },
            | S::Return(slot) => {
                self.check_finally_exit(s, super::statements::FinallyExit::Return);
                self.check_noreturn_return(s.source_vectors);
                if let Some(function) = self.functions.current {
                    let control = self.function_records[function.id].control;
                    _ = self.control.jump(
                        s,
                        super::ControlTarget::FunctionExit(control.id),
                        super::ControlPoint {
                            function: control.id,
                            region:   control.root,
                        },
                    );
                }
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreDead(true)));
                self.work
                    .push(Work::StatementWork(W::ReturnDone(slot, s.source_vectors)));
                if let Some(ExpressionSlot::Parsed(e)) = slot {
                    // Assignment compatibility performs the value conversion.
                    self.return_value = Some(std::ptr::from_ref(e).addr());
                    self.implicit_conversions.returned = Some((
                        std::ptr::from_ref(e).addr(),
                        crate::translation_phases::Context::first_token_vector(s.source_vectors),
                    ));
                    self.work.push(Work::Expression(e));
                } else if let Some(slot) = slot {
                    self.expression_slot(slot);
                }
            },
            | S::Break if self.statements.loops == 0 && self.statements.switch.is_none() => self
                .error(
                    super::SemanticErrorKind::BreakOutsideLoopOrSwitch,
                    s.source_vectors,
                    None,
                    None,
                ),
            | S::Continue if self.statements.loops == 0 => self.error(
                super::SemanticErrorKind::ContinueOutsideLoop,
                s.source_vectors,
                None,
                None,
            ),
            | S::Break => {
                self.check_finally_exit(s, super::statements::FinallyExit::Break);
                self.generated_break();
                self.switch_break(s);
                self.control_jump(s, false);
                self.functions.dead = true;
            },
            | S::Continue => {
                self.check_finally_exit(s, super::statements::FinallyExit::Continue);
                self.control_jump(s, true);
                self.functions.dead = true;
            },
            | S::NamedBreak(name) => self.named_jump(s, name, false),
            | S::NamedContinue(name) => self.named_jump(s, name, true),
            | S::Expression(e) => {
                if let ExpressionSlot::Parsed(expression) = e {
                    if !value_statement {
                        self.discard_expression_result(expression);
                        self.discarded_statement_value(s, expression);
                    }
                    self.begin_expression_statement(s, expression);
                }
                self.expression_slot(e);
            },
            | S::ComputedGoto(e) => {
                self.work
                    .push(Work::FunctionWork(FunctionWork::RestoreDead(true)));
                self.computed_goto(s, e);
            },
            | S::Asm(asm) => {
                if let Some(function) = self.functions.current {
                    self.function_records[function.id].assembly = true;
                }
                self.assembly_statement(s, asm);
            },
            | S::MsAsm(_) =>
                if let Some(function) = self.functions.current {
                    self.function_records[function.id].assembly = true;
                },
            | S::Seh(_) => self.structured_exception_handler(s),
            | S::SehLeave => self.check_leave(s),
            | _ => {},
        }
    }

    /// A label in the skipped arm prevents Clang from eliding that whole
    /// arm, including statements before the label. An enclosing switch's
    /// case labels count, but a nested switch owns and hides its cases.
    /// C99: §6.8.4.1p2, pp. 133-134; PDF pp. 145-146.
    fn dead_statement_arm(
        &mut self,
        owner: &'tu Statement<'tu>,
        condition: &'tu Expression<'tu>,
        live: bool,
        statement: Option<&'tu Statement<'tu>>,
    ) {
        self.work
            .push(Work::FunctionWork(FunctionWork::DeadStatementArm {
                owner,
                condition,
                live,
                outer: self.skipped_state(),
                outer_elided: self.functions.elided,
                statement,
            }));
    }

    pub(super) fn expression_slot(&mut self, slot: ExpressionSlot<'tu>) {
        match slot {
            | ExpressionSlot::Parsed(e) => {
                self.work.push(Work::ValueExpression(e));
                self.work.push(Work::Expression(e));
            },
            | ExpressionSlot::Selection(header) => {
                if let Some(e) = header.expression {
                    self.work.push(Work::Slot(e));
                }
                self.work.push(Work::Declaration(header.declaration));
            },
            | ExpressionSlot::Missing(_) => {},
        }
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Counts `e` in its full expression, and enters the unevaluated
    /// operand it may be: GCC silences the type name of a `sizeof` too,
    /// where Clang evaluates a bound as any other.
    /// C99: §6.5.3.4 paragraph 2, p. 80; PDF p. 92; §6.8 paragraph 4, p. 131;
    /// PDF p. 143 (full expressions).
    fn enter_expression(&mut self, e: &'tu Expression<'tu>) {
        if self.expression_depth == 0 {
            self.full_expression_start = self.pending_overflows.len();
            self.implicit_conversions.start = (self.conversions.len(), false);
        }
        self.expression_depth += 1;
        if self.silences_evaluation_warnings(e) {
            self.inhibited_evaluations += 1;
        }
        if is_extension(e) {
            self.extension_operands += 1;
        }
    }

    /// Enters a declaration or function definition whose specifiers are
    /// marked `__extension__` until its work is done: GCC and Clang silence
    /// `-pedantic` in its initializers and body as in an `__extension__`
    /// operand.
    /// GNU extension: GCC manual, "Alternate Keywords".
    pub(super) fn enter_extension_declaration(&mut self, specifiers: DeclarationSpecifiers<'tu>) {
        self.enter_extension_chain(specifiers.extensions);
    }

    /// [`Self::enter_extension_declaration`] for the specifier extensions
    /// `chain`: a declaration's, or a member declaration's, whose
    /// declarators, bit-field widths and static assertion a mark silences
    /// as well (`c_parser_struct_declaration` in GCC's `c-parser.cc`,
    /// `Parser::ParseStructDeclaration` in Clang).
    /// GNU extension: GCC manual, "Alternate Keywords".
    pub(super) fn enter_extension_chain(&mut self, chain: Option<&'tu SpecifierExtension<'tu>>) {
        if extension_marked(chain) {
            self.extension_declarations += 1;
            self.work.push(Work::LeaveExtension);
        }
    }

    /// Whether an `__extension__` operand or marked declaration encloses the
    /// current work, silencing `-pedantic` there.
    /// GNU extension: GCC manual, "Alternate Keywords".
    pub(super) const fn under_extension(&self) -> bool {
        self.extension_operands != 0 || self.extension_declarations != 0
    }

    /// [`Self::under_extension`] under GCC's rules, for what GCC reports
    /// under `-Wpedantic` and Clang warns of by default: Clang's
    /// `__extension__` silences only the extension diagnostics that are off
    /// by default (`DiagnosticIDs::getDiagnosticSeverity`).
    /// GNU extension: GCC manual, "Alternate Keywords".
    pub(super) fn gcc_under_extension(&self) -> bool {
        self.under_extension()
            && self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Gcc
    }

    /// Undoes [`Self::enter_expression`], and checks a finished full
    /// expression.
    pub(super) fn leave_expression(&mut self, e: &'tu Expression<'tu>) {
        if self.silences_evaluation_warnings(e) {
            self.inhibited_evaluations -= 1;
        }
        if is_extension(e) {
            self.extension_operands -= 1;
        }
        self.expression_depth -= 1;
        if self.expression_depth == 0 {
            // A scalar initializer's value and a returned value convert to
            // their types once their full expressions are done.
            if !self.bool_negations.is_empty() {
                let root = Some(std::ptr::from_ref(e).addr());
                let converted =
                    self.functions.initializer_value == root || self.return_value == root;
                self.flush_negations(converted.then_some(e), 0);
            }
            self.finish_full_expression(e, self.full_expression_start);
            self.note_finished_full_expression(e);
            if self.full_expression_completes() {
                self.finish_completed_checks(super::reachability::Completed::Expression(e));
            }
        }
    }

    fn silences_evaluation_warnings(&self, e: &'tu Expression<'tu>) -> bool {
        match e.kind {
            | ExpressionType::SizeofExpr(_) | ExpressionType::AlignofExpr(_) => true,
            | ExpressionType::SizeofType(_) | ExpressionType::AlignofType(_) =>
                self.context.configuration.compiler_identity().rules()
                    == crate::configuration::RuleSet::Gcc,
            | _ => false,
        }
    }

    /// Whether the statement expression `e` is outside a function body (an
    /// old-style definition's parameter declarations included), which GCC
    /// and Clang refuse (TCC and `cl` keep bcc's reading). One that a
    /// macro of bcc's own resource headers writes stands where the pinned
    /// Clang's header has a builtin or an inline function, and is taken.
    /// GNU extension: GCC manual, "Statement Exprs".
    pub(super) fn statement_expression_outside_function(&self, e: &'tu Expression<'tu>) -> bool {
        use crate::configuration::CompilerIdentity as I;
        (self.functions.current.is_none() || self.old_parameter_mode)
            && matches!(
                self.context.configuration.compiler_identity(),
                I::Clang | I::ClangCl | I::Gcc
            )
            && !self.context.spelled_in_resource_header(e.source_vectors)
    }

    /// Refuses the statement expression `e` outside a function, at its
    /// start, and skips its body, as GCC and Clang do; its type stays
    /// unknown.
    /// GNU extension: GCC manual, "Statement Exprs".
    fn refuse_statement_expression(&mut self, e: &'tu Expression<'tu>) {
        self.error(
            super::SemanticErrorKind::FileScopeStatementExpression,
            crate::translation_phases::Context::first_token_vector(e.source_vectors),
            None,
            None,
        );
    }

    /// Schedules `expression`, which a context requires to be constant.
    /// C99: §6.6 paragraph 2, p. 95; PDF p. 107.
    pub(super) fn constant_expression(
        &mut self,
        expression: &'tu Expression<'tu>,
        site: super::exceptional_constants::ConstantSite,
    ) {
        _ = self
            .constant_roots
            .insert(std::ptr::from_ref(expression).addr());
        self.work.push(Work::ConstantContextEnd(site));
        self.work.push(Work::Expression(expression));
        self.work.push(Work::ConstantContext);
    }

    /// Whether GCC finds the association of type `name` in `generic` no
    /// match for its controlling operand, whose evaluation warnings it then
    /// silences, as it does not for `default`.
    /// C11: §6.5.1.1 paragraph 3, p. 79; PDF p. 97.
    pub(super) fn unmatched_association(
        &mut self,
        generic: &'tu crate::translation_phases::parsing::GenericSelection<'tu>,
        name: &'tu crate::translation_phases::parsing::declaration_syntax::TypeName<'tu>,
    ) -> bool {
        if self.context.configuration.compiler_identity().rules()
            != crate::configuration::RuleSet::Gcc
        {
            return false;
        }
        let controlling = match generic.controlling {
            | super::SyntaxOperand::Expression(operand) => self.expression_info(operand).ty,
            | super::SyntaxOperand::Type(name) => self
                .resolved_type_names
                .get(&super::type_name_identity(name))
                .copied()
                .unwrap_or_else(|| self.types.unknown()),
        };
        let ty = self
            .resolved_type_names
            .get(&super::type_name_identity(name))
            .copied()
            .unwrap_or_else(|| self.types.unknown());
        self.types.composite(controlling, ty).is_none()
    }

    /// Starts the full expressions that `nested` holds inside the current
    /// one, which a pushed continuation ends.
    pub(super) fn begin_nested_full_expressions(
        &mut self,
        nested: super::reachability::Nested<'tu>,
    ) {
        let completion = self.begin_completed_checks(nested);
        self.implicit_conversions
            .nested
            .push(self.implicit_conversions.start);
        self.work.push(Work::RestoreFullExpression(
            self.expression_depth,
            self.full_expression_start,
            self.negations_start,
            completion,
        ));
        self.expression_depth = 0;
        self.negations_start = self.bool_negations.len();
    }
}

/// Whether `e` is `__extension__ operand`.
fn is_extension(e: &Expression<'_>) -> bool {
    matches!(
        e.kind,
        ExpressionType::Unary {
            operator: UnaryOperator::Extension,
            ..
        }
    )
}
