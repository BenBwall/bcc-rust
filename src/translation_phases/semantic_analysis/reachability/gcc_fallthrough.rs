//! GCC's `-Wimplicit-fallthrough` and its check of where a `fallthrough`
//! statement stands. GCC asks neither question of a control-flow graph: as
//! it gimplifies a `switch`, it reads the flat statement sequence the body
//! became, and at each label looks at the statement left just before it.
//! So the answers follow the shape of GCC's lowering, which this module
//! reproduces as far as the check reads it ([`Gimple`]):
//!
//! ```c
//! case 1: g(1);                 /* call, label: "may fall through"       */
//! case 2: if (c) return;        /* `if (c) goto T; else goto F; T: return;
//!                                  F:`: F is a label the `if` falls to   */
//! case 3: while (c) g(3);       /* `goto C; B: g(3); C: if (c) goto B;
//!                                  else goto E; E:`: E likewise          */
//! case 4: for (;;) g(4);        /* ends in `goto`: quiet                 */
//! case 5: g(5); /* FALLTHRU */  /* the comment marks the next label      */
//! case 6: g(6); break;
//! }
//! ```
//!
//! A label warns when the statement before it may fall through, or is the
//! false label of a condition; never when the label's own statements begin
//! with a jump, or when a comment or a `fallthrough` statement precedes it.
//! Code that cannot run counts like any other. The lowering is GCC 13's at
//! `-O0`, which bcc's GCC identity has no means to tell from GCC 14's.
//! GCC: `warn_implicit_fallthrough_r`, `collect_fallthrough_labels`,
//! `should_warn_for_implicit_fallthrough`, `expand_FALLTHROUGH_r`,
//! `gimplify_cond_expr` and `shortcut_cond_expr` in `gimplify.cc`;
//! `genericize_c_loop` in `c-gimplify.cc`.
//! C99: §6.8.4.2, pp. 134-135; PDF pp. 146-147; §5.1.1.3p1, p. 11; PDF
//! p. 23. C23: §6.7.13.6, pp. 146-147; PDF pp. 159-160.

use super::{
    super::{
        ExpressionType as E,
        SemanticErrorKind,
        statements::slot_expression,
        unused::GccLocation,
    },
    Analyzer,
    B,
    ForInitializer,
    S,
};
use crate::{
    configuration::DiagnosticGroup as G,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            declaration_syntax::Declaration,
            syntax::{
                BlockItem,
                Expression,
                ExpressionSlot,
                Statement,
                StorageClass,
            },
        },
        semantic_analysis::unused::Late,
    },
    util::bump::ArenaVec,
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Checks each `switch` of the function body `body`, innermost first,
    /// as GCC gimplifies them, and holds what it finds for the end of the
    /// unit, where GCC lowers the functions.
    pub(super) fn gcc_fallthrough(&mut self, body: &'tu Statement<'tu>) {
        // `-fsyntax-only` gimplifies nothing.
        if self.context.configuration.syntax_only() {
            return;
        }
        let mut lowering = Lowering {
            sequence:  ArenaVec::new_in(self.scratch),
            labels:    0,
            breaks:    ArenaVec::new_in(self.scratch),
            continues: ArenaVec::new_in(self.scratch),
            switches:  ArenaVec::new_in(self.scratch),
        };
        self.gcc_lower(&mut lowering, body);
        // What is left outside every `switch` reaches GCC's expansion,
        // which rejects it.
        for index in 0..lowering.sequence.len() {
            if let Gimple::Fallthrough { at } = lowering.sequence[index] {
                self.unused.late_invalid_fallthrough.push(at);
            }
        }
    }

    /// Appends GCC's statements for `statement`.
    fn gcc_lower(&mut self, l: &mut Lowering<'s>, statement: &'tu Statement<'tu>) {
        match statement.kind {
            | S::Compound { items } => {
                let items = items.as_slice();
                // A block with a declaration of its own is a scope.
                let scope = items
                    .iter()
                    .any(|item| matches!(item, BlockItem::Declaration(_)));
                let bind = scope.then(|| l.open(GccLocation::point(first_token(statement)), false));
                for item in items {
                    match *item {
                        | BlockItem::Statement(child) => self.gcc_lower(l, child),
                        | BlockItem::Declaration(declaration) =>
                            Self::gcc_lower_declaration(l, declaration),
                        | BlockItem::FunctionDefinition(_) => {},
                    }
                }
                if let Some(bind) = bind {
                    l.close(bind);
                }
            },
            | S::Declaration(declaration) => Self::gcc_lower_declaration(l, declaration),
            | S::Expression(slot) =>
                if let Some(e) = slot_expression(slot) {
                    self.gcc_lower_expression(l, e);
                },
            | S::Attributed(attributed) =>
                if self.fallthrough_statement(attributed).is_some() {
                    l.sequence.push(Gimple::Fallthrough {
                        at: first_token(statement),
                    });
                } else {
                    self.gcc_lower(l, attributed.statement);
                },
            | S::Label(name, child) => {
                let quiet = self.gcc_fallthrough_comment(name.source_vectors);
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
            } => self.gcc_lower_if(
                l,
                statement,
                condition_expression,
                then_statement,
                else_statement,
            ),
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
                let bind = match for_loop.initializer {
                    | Some(ForInitializer::Declaration(declaration)) => {
                        let bind = l.open(GccLocation::point(first_token(statement)), false);
                        Self::gcc_lower_declaration(l, declaration);
                        Some(bind)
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
                if let Some(bind) = bind {
                    l.close(bind);
                }
            },
            | S::Switch { body_statement, .. } =>
                self.gcc_lower_switch(l, statement, body_statement),
            | S::Return(value) => {
                // A value is first stored in the function's result.
                if let Some(e) = value.and_then(slot_expression) {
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
            | S::Null | S::LocalLabels(_) => {},
            // Anything else is one statement that falls through.
            | _ => l.sequence.push(Gimple::Statement {
                at:    GccLocation::point(first_token(statement)),
                falls: true,
            }),
        }
    }

    fn gcc_lower_case(
        &mut self,
        l: &mut Lowering<'s>,
        statement: &'tu Statement<'tu>,
        child: &'tu Statement<'tu>,
    ) {
        let at = first_token(statement);
        let quiet = self.gcc_fallthrough_comment(at);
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

    /// The initializers of the automatic objects `declaration` declares,
    /// each a statement at its name.
    fn gcc_lower_declaration(l: &mut Lowering<'s>, declaration: &'tu Declaration<'tu>) {
        if matches!(
            declaration.declaration_specifiers.storage_class,
            Some(StorageClass::Static | StorageClass::Extern | StorageClass::Typedef)
        ) {
            return;
        }
        for init in declaration.init_declarators {
            if init.initializer.is_some()
                && let Some(name) = init.declarator.identifier()
            {
                l.sequence.push(Gimple::Statement {
                    at:    GccLocation::point(name.source_vectors),
                    falls: true,
                });
            }
        }
    }

    /// GCC's statements for the expression statement `e`: none if it has
    /// no side effect, and otherwise those of its last evaluated part,
    /// whose place is the tree's.
    fn gcc_lower_expression(&mut self, l: &mut Lowering<'s>, e: &'tu Expression<'tu>) {
        let inner = self.gcc_relocated_operand(e);
        let inner = match inner.kind {
            | E::Cast {
                operand_expression, ..
            } if self.is_void_or_unknown(inner) => self.gcc_relocated_operand(operand_expression),
            | _ => inner,
        };
        match inner.kind {
            | E::Binary {
                operator: B::Comma,
                left_expression,
                right_expression,
            } => {
                self.gcc_lower_expression(l, left_expression);
                self.gcc_lower_expression(l, right_expression);
            },
            | E::StatementExpression(body) => {
                let bind = l.open(GccLocation::point(first_token(body)), false);
                self.gcc_lower(l, body);
                l.close(bind);
            },
            | E::Conditional(conditional) => {
                let at = self.gcc_operator_place(inner);
                let no = l.label();
                l.sequence.push(Gimple::Cond { no, at });
                let yes = l.label();
                l.push_label(yes, false);
                self.gcc_lower_expression(l, conditional.then_expression);
                let end = l.may_fall_through().then(|| {
                    let end = l.label();
                    l.sequence.push(Gimple::Goto {
                        to:      end,
                        located: false,
                    });
                    end
                });
                l.push_label(no, false);
                self.gcc_lower_expression(l, conditional.else_expression);
                if let Some(end) = end {
                    l.push_label(end, false);
                }
            },
            | E::Call {
                function_expression,
                ..
            } => {
                let falls = !(self.call_does_not_return(function_expression)
                    || self.names_builtin(function_expression, "__builtin_trap"));
                l.sequence.push(Gimple::Statement {
                    at: GccLocation {
                        caret:  first_token(inner),
                        extent: inner.source_vectors,
                    },
                    falls,
                });
            },
            | _ if !self.computes_more(inner, true) => {},
            | _ => {
                let at = self
                    .gcc_location(e)
                    .unwrap_or_else(|| GccLocation::point(first_token(inner)));
                l.sequence.push(Gimple::Statement { at, falls: true });
            },
        }
    }

    /// Where GCC places the tree of the operator expression `e`: its
    /// operator, with the expression around it.
    fn gcc_operator_place(&self, e: &'tu Expression<'tu>) -> GccLocation {
        self.gcc_location(e)
            .unwrap_or_else(|| GccLocation::point(Self::operator_site(e)))
    }

    fn names_builtin(&self, callee: &'tu Expression<'tu>, name: &str) -> bool {
        matches!(
            Self::without_parentheses(callee).kind,
            E::Identifier(identifier) if self.context.string_cache.at(identifier.name) == name
        )
    }

    /// GCC's `gimplify_cond_expr`, after `shortcut_cond_expr` has split a
    /// condition that is an `&&` or an `||`.
    fn gcc_lower_if(
        &mut self,
        l: &mut Lowering<'s>,
        statement: &'tu Statement<'tu>,
        condition: ExpressionSlot<'tu>,
        then: &'tu Statement<'tu>,
        otherwise: Option<&'tu Statement<'tu>>,
    ) {
        // The statement's place is its `(`.
        let at = GccLocation::point(first_token(statement));
        let condition = slot_expression(condition);
        let logical = condition.is_some_and(|e| {
            matches!(
                Self::without_parentheses(e).kind,
                E::Binary {
                    operator: B::LogicalAnd | B::LogicalOr,
                    ..
                }
            )
        });
        let at = GccLocation::point(
            self.context
                .following_token_vector(first_token(statement))
                .unwrap_or(at.caret),
        );
        let value = condition.and_then(|e| self.expression_info(e).integer);
        if let (true, None, Some(e)) = (logical, value, condition) {
            self.gcc_lower_shortcut(l, e, at, then, otherwise);
            return;
        }
        let zero = value.is_some_and(|value| value.to_i128() == Some(0));
        let nonzero = value.is_some() && !zero;
        let no = l.label();
        l.sequence.push(Gimple::Cond { no, at });
        let yes = l.label();
        l.push_label(yes, false);
        self.gcc_lower(l, then);
        let end = (otherwise.is_some() && l.may_fall_through()).then(|| {
            let end = l.label();
            l.sequence.push(Gimple::Goto {
                to:      end,
                located: false,
            });
            end
        });
        // A label no branch reaches is one the code before it runs into.
        l.push_label(no, nonzero);
        if let Some(otherwise) = otherwise {
            self.gcc_lower(l, otherwise);
        }
        if let Some(end) = end {
            l.push_label(end, false);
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
        then: &'tu Statement<'tu>,
        otherwise: Option<&'tu Statement<'tu>>,
    ) {
        // Without an `else`, `if (a && b) c` is `if (a) if (b) c`.
        if otherwise.is_none()
            && let E::Binary {
                operator: B::LogicalAnd,
                left_expression,
                right_expression,
            } = Self::without_parentheses(e).kind
        {
            let inner_at = self.gcc_operator_place(Self::without_parentheses(e));
            let no = l.label();
            self.gcc_lower_condition(l, left_expression, None, Some(no), at);
            let inner = l.label();
            self.gcc_lower_condition(l, right_expression, None, Some(inner), inner_at);
            self.gcc_lower(l, then);
            l.push_label(inner, false);
            l.push_label(no, false);
            return;
        }
        // The `else` branch needs a label if it holds code; otherwise a
        // false condition jumps to the end.
        let start = l.sequence.len();
        let no = l.label();
        self.gcc_lower_condition(l, e, None, Some(no), at);
        self.gcc_lower(l, then);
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
        self.gcc_lower(l, otherwise);
        if let Some(end) = end {
            l.push_label(end, false);
        }
    }

    /// GCC's `shortcut_cond_r`: jumps to `yes` if `e` is true and to `no`
    /// if it is false, falling through for the one that is `None`.
    fn gcc_lower_condition(
        &mut self,
        l: &mut Lowering<'s>,
        e: &'tu Expression<'tu>,
        yes: Option<u32>,
        no: Option<u32>,
        at: GccLocation,
    ) {
        let inner = Self::without_parentheses(e);
        match inner.kind {
            | E::Binary {
                operator: B::LogicalAnd,
                left_expression,
                right_expression,
            } => {
                let local = no.is_none().then(|| l.label());
                let no = no.or(local);
                self.gcc_lower_condition(l, left_expression, None, no, at);
                let at = self.gcc_operator_place(inner);
                self.gcc_lower_condition(l, right_expression, yes, no, at);
                if let Some(local) = local {
                    l.push_label(local, false);
                }
            },
            | E::Binary {
                operator: B::LogicalOr,
                left_expression,
                right_expression,
            } => {
                let local = yes.is_none().then(|| l.label());
                let yes = yes.or(local);
                self.gcc_lower_condition(l, left_expression, yes, None, at);
                let at = self.gcc_operator_place(inner);
                self.gcc_lower_condition(l, right_expression, yes, no, at);
                if let Some(local) = local {
                    l.push_label(local, false);
                }
            },
            | _ => {
                // The arm without a target gets a label right after.
                let fresh = l.label();
                l.sequence.push(Gimple::Cond {
                    no: no.unwrap_or(fresh),
                    at,
                });
                if yes.is_none() || no.is_none() {
                    l.push_label(fresh, false);
                }
            },
        }
    }

    /// GCC 13's `genericize_c_loop`: the body first, then the condition,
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
        let condition = condition.and_then(slot_expression);
        let value = condition.and_then(|e| self.expression_info(e).integer);
        let never = value.is_some_and(|value| value.to_i128() == Some(0));
        let always = condition.is_none() || (value.is_some() && !never);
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
        l.breaks.push((exit, never && condition_first));
        l.continues.push((next, false));
        self.gcc_lower(l, body);
        let continued = l.continues.pop().is_some_and(|target| target.1);
        let broken = l.breaks.pop().is_some_and(|target| target.1);
        if continued {
            l.push_label(next, false);
        }
        if let Some(e) = step.and_then(slot_expression) {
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
        let at = condition.map_or_else(
            || GccLocation::point(first_token(statement)),
            |e| self.gcc_condition_place(e),
        );
        l.sequence.push(Gimple::Cond { no: exit, at });
        l.push_label(exit, false);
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
                operator: super::super::UnaryOperator::LogicalNot,
                ..
            }
        );
        match self.gcc_location(e) {
            | Some(location) if truth => location,
            | _ => GccLocation::point(first_token(e)),
        }
    }

    /// A nested `switch`: its own check first, as GCC gimplifies it, and
    /// then one scope in the sequence around it, which ends in its `break`
    /// label, in the `default` label GCC adds, or in its last statement.
    fn gcc_lower_switch(
        &mut self,
        l: &mut Lowering<'s>,
        statement: &'tu Statement<'tu>,
        body: &'tu Statement<'tu>,
    ) {
        let bind = l.open(GccLocation::point(first_token(statement)), true);
        let exit = l.label();
        l.breaks.push((exit, false));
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
        l.close(bind);
    }

    /// GCC's `maybe_warn_implicit_fallthrough` and `expand_FALLTHROUGH`
    /// over a `switch` body, which is the sequence from `start` on
    /// (`gimplify_switch_expr`).
    fn gcc_check_sequence(&mut self, l: &mut Lowering<'s>, start: usize) {
        let end = l.sequence.len();
        self.gcc_warn_range(l, start, end);
        // GCC takes the `fallthrough` statements out once, for the
        // outermost `switch` and the ones in it.
        if l.switches.is_empty() {
            self.gcc_expand_fallthrough(l, start);
        }
    }

    /// `warn_implicit_fallthrough_r` over the statements of one scope,
    /// and of the scopes in it.
    fn gcc_warn_range(&mut self, l: &mut Lowering<'s>, start: usize, end: usize) {
        let mut at = start;
        while at < end {
            match l.sequence[at] {
                | Gimple::Bind {
                    length, checked, ..
                } => {
                    // A `switch` already checked marked its own labels.
                    if !checked {
                        self.gcc_warn_range(l, at + 1, at + 1 + length as usize);
                    }
                    at += 1 + length as usize;
                },
                | Gimple::Label { .. } => at = self.gcc_warn_at_label(l, at, end),
                | _ => at += 1,
            }
        }
    }

    /// One step of `warn_implicit_fallthrough_r` at the label at `at`:
    /// the index to go on from.
    fn gcc_warn_at_label(&mut self, l: &mut Lowering<'s>, at: usize, end: usize) -> usize {
        let mut cursor = at;
        while cursor < end && matches!(l.sequence[cursor], Gimple::Label { .. }) {
            cursor += 1;
        }
        if cursor >= end {
            return end;
        }
        let mut entries: ArenaVec<'s, (u32, GccLocation)> = ArenaVec::new_in(self.scratch);
        let (previous, place) = collect(l, &mut cursor, end, &mut entries);
        if cursor >= end {
            return end;
        }
        let Gimple::Label {
            kind,
            at: here,
            quiet,
            ..
        } = l.sequence[cursor]
        else {
            return cursor + 1;
        };
        let located = kind != LabelKind::Artificial;
        let (Some(previous), true) = (previous, located) else {
            return cursor + 1;
        };
        let warned = if quiet || !should_warn(l, cursor, end) {
            None
        } else {
            match previous {
                | Previous::Entry(place) => Some(place),
                | Previous::Falls => place,
                | Previous::Stops => None,
            }
        };
        if let Some(place) = warned {
            self.unused
                .late_return_flow
                .push(Late::Fallthrough(LateFallthrough::Falls {
                    at: place,
                    here,
                }));
        }
        // The label is done, for a `switch` around this one too.
        if let Gimple::Label { quiet, .. } = &mut l.sequence[cursor] {
            *quiet = true;
        }
        cursor
    }

    /// GCC's `expand_FALLTHROUGH_r`: each `fallthrough` statement must
    /// come right before a `case` or `default` label, through other labels
    /// and the jump over an `else` branch; the one after it is not read.
    /// The statements read are taken out, as GCC takes them out.
    fn gcc_expand_fallthrough(&mut self, l: &mut Lowering<'s>, start: usize) {
        let mut at = start;
        while at < l.sequence.len() {
            let Gimple::Fallthrough { at: site } = l.sequence[at] else {
                at += 1;
                continue;
            };
            l.sequence[at] = Gimple::Removed;
            // The end of the scope it is in.
            let end = l.scope_end(start, at);
            let mut next = at + 1;
            while next < end && matches!(l.sequence[next], Gimple::Removed) {
                next += 1;
            }
            if next >= end {
                // The last statement of a scope inside the `switch` is
                // fine; the last of the `switch` itself is not.
                if end == l.sequence.len() {
                    self.unused
                        .late_return_flow
                        .push(Late::Fallthrough(LateFallthrough::Misplaced(site)));
                }
                at += 1;
                continue;
            }
            let mut cursor = next;
            if let Gimple::Goto { to, located: false } = l.sequence[cursor] {
                while cursor < end
                    && !matches!(l.sequence[cursor], Gimple::Label { id, .. } if id == to)
                {
                    cursor += 1;
                }
                cursor += 1;
            }
            let mut found = false;
            while cursor < end {
                match l.sequence[cursor] {
                    | Gimple::Label {
                        kind: LabelKind::Case,
                        ..
                    } => {
                        found = true;
                        break;
                    },
                    | Gimple::Label { .. } | Gimple::Removed => cursor += 1,
                    | _ => break,
                }
            }
            if !found {
                self.unused
                    .late_return_flow
                    .push(Late::Fallthrough(LateFallthrough::Misplaced(site)));
            }
            // GCC's walk steps over the statement that took this one's
            // place.
            at = next + 1;
        }
    }

    /// Reports one of the warnings [`Self::gcc_fallthrough`] held.
    pub(in crate::translation_phases::semantic_analysis) fn report_late_fallthrough(
        &mut self,
        entry: LateFallthrough,
    ) {
        match entry {
            | LateFallthrough::Falls { at, here } => {
                let name = self
                    .context
                    .string_cache
                    .intern("this statement may fall through");
                if self.context.spelled_in_system_header(at.caret) {
                    return;
                }
                self.with_gcc_extent(at.extent, |analyzer| {
                    analyzer.group_diagnostic(
                        G::ImplicitFallthrough,
                        SemanticErrorKind::Fallthrough(G::ImplicitFallthrough),
                        at.caret,
                        Some(name),
                        Some(here),
                    );
                });
            },
            | LateFallthrough::Misplaced(site) => {
                let name = self
                    .context
                    .string_cache
                    .intern("attribute 'fallthrough' not preceding a case label or default label");
                self.group_diagnostic(
                    G::FallthroughPlacement,
                    SemanticErrorKind::Fallthrough(G::FallthroughPlacement),
                    site,
                    Some(name),
                    None,
                );
            },
        }
    }

    /// Reports the `fallthrough` statements outside every `switch`, which
    /// GCC rejects as it expands the functions, after it has lowered them
    /// all and only if nothing was an error until then.
    pub(in crate::translation_phases::semantic_analysis) fn report_invalid_fallthrough(&mut self) {
        if self.context.error_count() != 0 {
            return;
        }
        for index in 0..self.unused.late_invalid_fallthrough.len() {
            let site = self.unused.late_invalid_fallthrough[index];
            self.fallthrough_error(site, "invalid use of attribute 'fallthrough'");
        }
    }
}

/// GCC's `collect_fallthrough_labels` from `cursor` to the next located
/// label: the statement left before it, with its place, and the labels a
/// condition before it can fall to (`entries`).
fn collect<'s>(
    l: &Lowering<'s>,
    cursor: &mut usize,
    end: usize,
    entries: &mut ArenaVec<'s, (u32, GccLocation)>,
) -> (Option<Previous>, Option<GccLocation>) {
    let mut previous = None;
    let mut place = None;
    let entry = |entries: &ArenaVec<'s, (u32, GccLocation)>, id: u32| {
        entries
            .iter()
            .find(|entry| entry.0 == id)
            .map(|entry| entry.1)
    };
    loop {
        match l.sequence[*cursor] {
            | Gimple::Bind {
                length, at, breaks, ..
            } => {
                let inner_end = *cursor + 1 + length as usize;
                if breaks {
                    // A `switch` that ends in its `break` label is one
                    // statement that falls through.
                    previous = Some(Previous::Falls);
                    place = Some(at);
                } else if let Some((last, last_place)) = l.last_in_scope(*cursor + 1, inner_end) {
                    previous = Some(last);
                    // A label has no place: the scope's stands for it.
                    place = Some(last_place.unwrap_or(at));
                }
                *cursor = inner_end;
                if *cursor >= end {
                    break;
                }
                if matches!(
                    l.sequence[*cursor],
                    Gimple::Label { kind, .. } if kind != LabelKind::Artificial
                ) {
                    break;
                }
                continue;
            },
            | Gimple::Cond { no, at } if *cursor + 1 < end => {
                // Go on to the false label, then one step back.
                let (mut found, mut back, mut before_back) = (*cursor, *cursor, *cursor);
                while found < end
                    && !matches!(l.sequence[found], Gimple::Label { id, .. } if id == no)
                {
                    before_back = back;
                    back = found;
                    found += l.step(found);
                }
                if found >= end {
                    *cursor = end;
                    break;
                }
                let unused = matches!(l.sequence[found], Gimple::Label { unused: true, .. });
                if !unused {
                    entries.push((no, at));
                }
                if let Gimple::Goto { to, located: false } = l.sequence[back] {
                    // The statement before the jump over the `else` branch
                    // may be a `fallthrough` statement.
                    if !matches!(l.sequence[before_back], Gimple::Fallthrough { .. }) {
                        entries.push((to, at));
                    }
                } else if unused {
                    let (kind, at) = l.classify(back);
                    previous = kind;
                    place = at;
                }
                *cursor = found;
            },
            | _ => {},
        }
        match l.sequence[*cursor] {
            | Gimple::Label { id, .. } =>
                if let Some(at) = entry(entries, id) {
                    previous = Some(Previous::Entry(at));
                    place = Some(at);
                },
            | Gimple::Removed => {},
            | _ => {
                let (kind, at) = l.classify(*cursor);
                if kind.is_some() {
                    previous = kind;
                    place = at;
                }
            },
        }
        *cursor += l.step(*cursor);
        if *cursor >= end
            || matches!(
                l.sequence[*cursor],
                Gimple::Label { kind, .. } if kind != LabelKind::Artificial
            )
        {
            break;
        }
    }
    (previous, place)
}

/// GCC's `should_warn_for_implicit_fallthrough` for the label at `at`: a
/// user's label counts only right before a `case` label, and a label
/// whose statements begin with a jump is left alone.
fn should_warn(l: &Lowering<'_>, at: usize, end: usize) -> bool {
    let mut cursor = at;
    if matches!(
        l.sequence[at],
        Gimple::Label {
            kind: LabelKind::User,
            ..
        }
    ) {
        while cursor < end
            && matches!(
                l.sequence[cursor],
                Gimple::Label { kind, .. } if kind != LabelKind::Case
            )
        {
            cursor += 1;
        }
        if cursor >= end || !matches!(l.sequence[cursor], Gimple::Label { .. }) {
            return false;
        }
    }
    while cursor < end && matches!(l.sequence[cursor], Gimple::Label { .. } | Gimple::Removed) {
        cursor += 1;
    }
    cursor >= end || !matches!(l.sequence[cursor], Gimple::Goto { .. } | Gimple::Return)
}

/// No label: the target of a jump out of the sequence.
const NO_LABEL: u32 = u32::MAX;

fn first_token<T: HasSource>(node: &T) -> SourceVectors {
    Context::first_token_vector(node.source())
}

trait HasSource {
    fn source(&self) -> SourceVectors;
}

impl HasSource for Statement<'_> {
    fn source(&self) -> SourceVectors {
        self.source_vectors
    }
}

impl HasSource for Expression<'_> {
    fn source(&self) -> SourceVectors {
        self.source_vectors
    }
}

/// What GCC holds for the end of the unit.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum LateFallthrough {
    /// The statement at `at` may fall through to the label `here`.
    Falls {
        at:   GccLocation,
        here: SourceVectors,
    },
    /// A `fallthrough` statement that precedes no `case` label.
    Misplaced(SourceVectors),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LabelKind {
    /// A `case` or `default` label.
    Case,
    User,
    /// One GCC made, which has no place.
    Artificial,
}

/// One statement of GCC's sequence, as far as the checks tell them apart.
#[derive(Clone, Copy)]
enum Gimple {
    Label {
        id:     u32,
        kind:   LabelKind,
        at:     SourceVectors,
        /// `FALLTHROUGH_LABEL_P`: a comment marks it, or it is done.
        quiet:  bool,
        /// `UNUSED_LABEL_P`: no branch reaches it.
        unused: bool,
    },
    /// A conditional jump whose false edge goes to the label `no`.
    Cond {
        no: u32,
        at: GccLocation,
    },
    /// A jump; GCC gives the one over an `else` branch no place.
    Goto {
        to:      u32,
        located: bool,
    },
    Return,
    /// Any other statement, which falls through unless it is a call that
    /// does not return.
    Statement {
        at:    GccLocation,
        falls: bool,
    },
    /// A `fallthrough` statement.
    Fallthrough {
        at: SourceVectors,
    },
    /// A scope of the next `length` statements: a block with declarations,
    /// a statement expression, or a `switch`, which is `checked` and ends
    /// in its `break` label if `breaks`.
    Bind {
        length:  u32,
        at:      GccLocation,
        checked: bool,
        breaks:  bool,
    },
    /// A `switch` statement's `break` label.
    BreakLabel,
    /// A `fallthrough` statement GCC took out.
    Removed,
}

/// The statement left before a label.
#[derive(Clone, Copy)]
enum Previous {
    /// A label a condition at this place falls to.
    Entry(GccLocation),
    /// A statement that may fall through.
    Falls,
    /// One that does not: a jump, a `return`, a call that does not return,
    /// or a `fallthrough` statement.
    Stops,
}

struct Switch {
    /// It has a `default` label.
    default: bool,
}

/// The sequence being built.
struct Lowering<'s> {
    sequence:  ArenaVec<'s, Gimple>,
    labels:    u32,
    /// The label a `break` jumps to, innermost last, and whether one does.
    breaks:    ArenaVec<'s, (u32, bool)>,
    continues: ArenaVec<'s, (u32, bool)>,
    switches:  ArenaVec<'s, Switch>,
}

impl Lowering<'_> {
    const fn label(&mut self) -> u32 {
        self.labels += 1;
        self.labels
    }

    fn push_label(&mut self, id: u32, unused: bool) {
        self.sequence.push(Gimple::Label {
            id,
            kind: LabelKind::Artificial,
            at: SourceVectors::default(),
            quiet: false,
            unused,
        });
    }

    /// Opens a scope at `at`, a `switch` statement's if `checked`,
    /// returning its index for [`Self::close`].
    fn open(&mut self, at: GccLocation, checked: bool) -> usize {
        self.sequence.push(Gimple::Bind {
            length: 0,
            at,
            checked,
            breaks: false,
        });
        self.sequence.len() - 1
    }

    fn close(&mut self, bind: usize) {
        let inner = self.sequence.len() - bind - 1;
        let ends_in_break = matches!(self.sequence.last(), Some(Gimple::BreakLabel));
        if let Gimple::Bind { length, breaks, .. } = &mut self.sequence[bind] {
            *length = u32::try_from(inner).unwrap_or(u32::MAX);
            *breaks = ends_in_break;
        }
    }

    /// The statements a step from `at` passes: a scope's count with it.
    fn step(&self, at: usize) -> usize {
        match self.sequence[at] {
            | Gimple::Bind { length, .. } => 1 + length as usize,
            | _ => 1,
        }
    }

    /// `gimple_seq_may_fallthru` of the sequence so far.
    fn may_fall_through(&self) -> bool {
        self.may_fall_through_since(0)
    }

    fn may_fall_through_since(&self, start: usize) -> bool {
        let mut at = self.sequence.len();
        while at > start {
            at -= 1;
            match self.sequence[at] {
                | Gimple::Removed => {},
                | Gimple::Goto { .. } | Gimple::Return | Gimple::Statement { falls: false, .. } =>
                    return false,
                | _ => return true,
            }
        }
        true
    }

    /// What the statement at `at` is to the label after it, and its place.
    fn classify(&self, at: usize) -> (Option<Previous>, Option<GccLocation>) {
        match self.sequence[at] {
            | Gimple::Statement { at, falls } => (
                Some(if falls {
                    Previous::Falls
                } else {
                    Previous::Stops
                }),
                Some(at),
            ),
            | Gimple::Goto { .. } | Gimple::Return | Gimple::Fallthrough { .. } =>
                (Some(Previous::Stops), None),
            | Gimple::Cond { at, .. } => (Some(Previous::Falls), Some(at)),
            | Gimple::BreakLabel => (Some(Previous::Falls), None),
            // A scope falls through if its last statement does, and its
            // place is its own.
            | Gimple::Bind {
                length, at: place, ..
            } => {
                let last = self.last_in_scope(at + 1, at + 1 + length as usize);
                (
                    Some(last.map_or(Previous::Falls, |(kind, _)| match kind {
                        | Previous::Entry(_) => Previous::Falls,
                        | kind => kind,
                    })),
                    Some(place),
                )
            },
            | Gimple::Label { .. } | Gimple::Removed => (None, None),
        }
    }

    /// GCC's `last_stmt_in_scope` for the scope from `start` to `end`: what
    /// its last statement is to the label after it, and that statement's
    /// place if it has one.
    fn last_in_scope(&self, start: usize, end: usize) -> Option<(Previous, Option<GccLocation>)> {
        // Find the last statement at this scope's own depth.
        let mut at = start;
        let mut last = None;
        while at < end {
            last = Some(at);
            at += self.step(at);
        }
        let last = last?;
        match self.sequence[last] {
            | Gimple::Bind { length, .. } =>
                self.last_in_scope(last + 1, last + 1 + length as usize),
            | Gimple::Label { .. } | Gimple::BreakLabel => Some((Previous::Falls, None)),
            | Gimple::Removed => Some((Previous::Stops, None)),
            | _ => {
                let (kind, at) = self.classify(last);
                kind.map(|kind| (kind, at))
            },
        }
    }

    /// The end of the innermost scope from `start` on that holds `at`.
    fn scope_end(&self, start: usize, at: usize) -> usize {
        let mut end = self.sequence.len();
        let mut cursor = start;
        while cursor < at {
            match self.sequence[cursor] {
                | Gimple::Bind { length, .. } if cursor + length as usize >= at => {
                    end = cursor + 1 + length as usize;
                    cursor += 1;
                },
                | Gimple::Bind { length, .. } => cursor += 1 + length as usize,
                | _ => cursor += 1,
            }
        }
        end.min(self.sequence.len())
    }
}
