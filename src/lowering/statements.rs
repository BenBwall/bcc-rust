//! Statements, declarations and the function frame: parameters on entry,
//! control flow as blocks, and the return at the closing brace.
//!
//! Each statement pushes its parts as tasks in reverse order of execution.
//! A loop's header is sealed after its back edge, an exit after every
//! `break` is known, a label block at the end of the function, since a
//! `goto` may reach it from anywhere. A jump continues lowering in a block
//! nothing reaches, which emission drops.
//!
//! C99: §6.8, pp. 131-139; PDF pp. 143-151; §6.9.1, pp. 141-142;
//! PDF pp. 153-154.

use super::{
    Construct,
    FunctionLowerer,
    LoweringError,
    module_items::at,
    ssa::{
        Draft,
        Terminator,
    },
    types::{
        self,
        Repr,
        repr,
    },
    work::{
        Item,
        JumpTargets,
        Local,
        Object,
        Operand,
        StatementMode,
        Task,
    },
};
use crate::{
    ir::{
        Block,
        Entity,
        FuncId,
        InstData,
        InstFlags,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::{
                Declaration,
                InitializerType,
            },
            syntax::{
                BlockItem,
                Expression,
                ExpressionSlot,
                ExpressionType,
                ForInitializer,
                Statement,
                StatementType,
            },
        },
        semantic_analysis::{
            BindingKind,
            ControlTarget,
            Duration,
            FunctionRecord,
            LabelId,
            Linkage,
            Transition,
            TypeKind,
        },
    },
    util::bump::{
        ArenaMap,
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Lowers one statement by pushing its parts, after the layouts of the
    /// records it defines where no evaluation reaches them.
    pub(super) fn statement(
        &mut self,
        statement: &'tu Statement<'tu>,
        mode: StatementMode,
    ) -> Result<(), LoweringError> {
        self.statement_parts(statement, mode)?;
        let elided = self
            .unit
            .sema
            .control
            .statement(statement)
            .is_none_or(|control| control.elided);
        if !elided {
            let mut tasks = ArenaVec::new_in(self.scratch);
            self.prepare_hoisted_layouts(
                std::ptr::from_ref(statement).addr(),
                &mut tasks,
                statement.source_vectors,
            )?;
            self.push_all(&tasks);
        }
        Ok(())
    }

    /// Pushes the parts of one statement.
    fn statement_parts(
        &mut self,
        statement: &'tu Statement<'tu>,
        mode: StatementMode,
    ) -> Result<(), LoweringError> {
        use StatementType as S;
        self.free_wide_temporaries();
        let source = statement.source_vectors;
        let control = self
            .unit
            .sema
            .control
            .statement(statement)
            .copied()
            .ok_or_else(|| {
                LoweringError::missing("statement control facts are not retained", source)
            })?;
        // Share semantic traversal's whole-statement decision with static
        // reachability, including references inside the omitted statement.
        // C99 §6.8.4.1p2, pp. 133-134; PDF pp. 145-146.
        if control.elided {
            return Ok(());
        }
        if !matches!(statement.kind, S::For(_)) || !self.transition_has_cleanup(control.exit) {
            self.tasks.push(Task::CleanupNormal(statement));
        }
        debug_assert!(
            std::ptr::eq(control.syntax, statement),
            "statement lookup preserves syntax identity"
        );
        // C99 §6.8.1p4, p. 132; PDF p. 144: labels preserve their statement.
        // GNU statement-expression tails enter the same targets without
        // discarding the final expression's converted value. Overflow type
        // operands carry effect-only evaluation through the same targets.
        // GNU extension: GCC "Integer Overflow Builtins".
        // <https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html>
        let labeled_child = |inner| match mode {
            | StatementMode::Value => Task::StatementValue(inner),
            | StatementMode::Effects => Task::StatementEffects(inner),
            | StatementMode::Discard => Task::Statement(inner),
        };
        let child = |inner| {
            if mode == StatementMode::Effects {
                Task::StatementEffects(inner)
            } else {
                Task::Statement(inner)
            }
        };
        match statement.kind {
            | S::Compound { items } => {
                if items
                    .iter()
                    .any(|item| matches!(item, BlockItem::Declaration(_)))
                {
                    self.enter_debug_block(statement);
                }
                self.enter_static_rounding(statement);
                for item in items.iter().rev() {
                    self.tasks.push(match *item {
                        | BlockItem::Statement(statement) => child(statement),
                        | BlockItem::Declaration(declaration) => Task::Declaration(declaration),
                        // A nested function is lowered as a function of
                        // its own (`nested.rs`); its definition runs
                        // nothing here.
                        // The definer evaluates the bounds of its type.
                        | BlockItem::FunctionDefinition(definition) => {
                            let tasks = self.nested_definition(definition)?;
                            self.push_all(&tasks);
                            continue;
                        },
                    });
                }
            },
            | S::Expression(slot) => {
                let expression = expression(slot, source)?;
                if mode == StatementMode::Effects {
                    self.tasks.push(Task::BuiltinEffects(
                        expression,
                        crate::translation_phases::semantic_analysis::EffectContext::Value,
                    ));
                } else {
                    if mode == StatementMode::Discard {
                        self.tasks.push(Task::Discard);
                    }
                    self.tasks.push(Task::Evaluate(expression));
                }
            },
            | S::If {
                condition_expression,
                then_statement,
                else_statement,
            } => {
                let (declaration, condition) = self.selection(condition_expression, source)?;
                if let crate::translation_phases::semantic_analysis::GeneratedControl::If(taken) =
                    control.generated
                {
                    if let Some(selected) = if taken {
                        Some(then_statement)
                    } else {
                        else_statement
                    } {
                        self.tasks.push(child(selected));
                    }
                    // A condition GCC's rules decide still runs first.
                    if let Condition::Expression(condition) = condition
                        && self.unit.sema.decided_condition(condition)
                    {
                        self.tasks.push(Task::Discard);
                        self.tasks.push(Task::Evaluate(condition));
                    }
                    // A C2y header's declaration runs before the condition.
                    if let Some(declaration) = declaration {
                        self.tasks.push(Task::Declaration(declaration));
                    }
                    return Ok(());
                }
                let then = self.draft.create_block(&[]);
                let join = self.draft.create_block(&[]);
                if let Some(else_statement) = else_statement {
                    let otherwise = self.draft.create_block(&[]);
                    self.push_all(&[
                        Task::Enter {
                            block: then,
                            seal:  true,
                        },
                        child(then_statement),
                        Task::JumpTo {
                            block: join,
                            seal:  false,
                        },
                        Task::Enter {
                            block: otherwise,
                            seal:  true,
                        },
                        child(else_statement),
                        Task::JumpTo {
                            block: join,
                            seal:  true,
                        },
                        Task::Enter {
                            block: join,
                            seal:  false,
                        },
                    ]);
                    self.selection_condition(declaration, condition, then, otherwise, source);
                } else {
                    self.push_all(&[
                        Task::Enter {
                            block: then,
                            seal:  true,
                        },
                        child(then_statement),
                        Task::JumpTo {
                            block: join,
                            seal:  true,
                        },
                        Task::Enter {
                            block: join,
                            seal:  false,
                        },
                    ]);
                    self.selection_condition(declaration, condition, then, join, source);
                }
            },
            | S::While {
                condition_expression,
                body_statement,
            } => {
                let condition = expression(condition_expression, source)?;
                let header = self.draft.create_block(&[]);
                let body = self.draft.create_block(&[]);
                let exit = self.draft.create_block(&[]);
                _ = self.targets.insert(
                    control.id,
                    JumpTargets {
                        break_to:    exit,
                        continue_to: Some(header),
                    },
                );
                self.push_all(&[
                    Task::JumpTo {
                        block: header,
                        seal:  false,
                    },
                    Task::Enter {
                        block: header,
                        seal:  false,
                    },
                    Task::Condition {
                        expression: condition,
                        then:       body,
                        otherwise:  exit,
                    },
                    Task::Enter {
                        block: body,
                        seal:  true,
                    },
                    child(body_statement),
                    Task::JumpTo {
                        block: header,
                        seal:  true,
                    },
                    Task::Enter {
                        block: exit,
                        seal:  true,
                    },
                ]);
            },
            | S::DoWhile {
                condition_expression,
                body_statement,
            } => {
                let condition = expression(condition_expression, source)?;
                let body = self.draft.create_block(&[]);
                let test = self.draft.create_block(&[]);
                let exit = self.draft.create_block(&[]);
                _ = self.targets.insert(
                    control.id,
                    JumpTargets {
                        break_to:    exit,
                        continue_to: Some(test),
                    },
                );
                self.push_all(&[
                    Task::JumpTo {
                        block: body,
                        seal:  false,
                    },
                    Task::Enter {
                        block: body,
                        seal:  false,
                    },
                    child(body_statement),
                    Task::JumpTo {
                        block: test,
                        seal:  true,
                    },
                    Task::Enter {
                        block: test,
                        seal:  false,
                    },
                    Task::Condition {
                        expression: condition,
                        then:       body,
                        otherwise:  exit,
                    },
                    Task::Seal(body),
                    Task::Enter {
                        block: exit,
                        seal:  true,
                    },
                ]);
            },
            | S::For(clauses) => {
                if matches!(clauses.initializer, Some(ForInitializer::Declaration(_))) {
                    self.enter_debug_block(statement);
                }
                let header = self.draft.create_block(&[]);
                let body = self.draft.create_block(&[]);
                let step = self.draft.create_block(&[]);
                let exit = self.draft.create_block(&[]);
                let cleanup_exit = self.transition_has_cleanup(control.exit);
                let break_exit = if cleanup_exit {
                    self.draft.create_block(&[])
                } else {
                    exit
                };
                _ = self.targets.insert(
                    control.id,
                    JumpTargets {
                        break_to:    break_exit,
                        continue_to: Some(step),
                    },
                );
                let mut tasks = ArenaVec::with_capacity_in(16, self.scratch);
                match clauses.initializer {
                    | Some(ForInitializer::Expression(slot)) => {
                        tasks.push(Task::Evaluate(expression(slot, source)?));
                        tasks.push(Task::Discard);
                    },
                    | Some(ForInitializer::Declaration(declaration)) =>
                        tasks.push(Task::Declaration(declaration)),
                    | None => {},
                }
                tasks.push(Task::JumpTo {
                    block: header,
                    seal:  false,
                });
                tasks.push(Task::Enter {
                    block: header,
                    seal:  false,
                });
                // C99 §6.8.5.3p2: an omitted condition is a nonzero constant.
                match clauses.condition_expression {
                    | Some(slot) => tasks.push(Task::Condition {
                        expression: expression(slot, source)?,
                        then:       body,
                        otherwise:  exit,
                    }),
                    | None => tasks.push(Task::JumpTo {
                        block: body,
                        seal:  false,
                    }),
                }
                tasks.extend_from_slice(&[
                    Task::Enter {
                        block: body,
                        seal:  true,
                    },
                    child(clauses.body_statement),
                    Task::JumpTo {
                        block: step,
                        seal:  true,
                    },
                    Task::Enter {
                        block: step,
                        seal:  false,
                    },
                ]);
                if let Some(slot) = clauses.iteration_expression {
                    tasks.push(Task::Evaluate(expression(slot, source)?));
                    tasks.push(Task::Discard);
                }
                tasks.extend_from_slice(&[
                    Task::JumpTo {
                        block: header,
                        seal:  true,
                    },
                    Task::Enter {
                        block: exit,
                        seal:  true,
                    },
                ]);
                if cleanup_exit {
                    tasks.push(Task::CleanupNormal(statement));
                    tasks.push(Task::JumpTo {
                        block: break_exit,
                        seal:  true,
                    });
                    tasks.push(Task::Enter {
                        block: break_exit,
                        seal:  false,
                    });
                }
                self.push_all(&tasks);
            },
            | S::Return(None) => {
                // C89 permits `return;` in a function with a result, whose
                // caller then may not use it.
                let value = match self.repr(self.result, source)?.value_type() {
                    | Some(ty) => Some(self.draft.poison(ty)),
                    | None => None,
                };
                _ = self.cleanup_jump(statement)?;
                self.instrument_exit();
                self.draft
                    .terminate_and_continue_dead(Terminator::Return(value));
            },
            | S::Return(Some(slot)) => {
                let returned = expression(slot, source)?;
                self.returned_call = self.returned_call(returned, source)?;
                self.tasks.push(Task::Return(statement));
                self.tasks.push(Task::Evaluate(returned));
            },
            // GNU: a nested function may jump to a label of a function
            // around it, which unwinds to that frame.
            | S::Goto(_) if let Some(label) = self.nonlocal_label(statement) =>
                self.nonlocal_goto(label, source)?,
            // A C2y named jump is resolved to its statement like any other.
            | S::Break | S::Continue | S::NamedBreak(_) | S::NamedContinue(_) | S::Goto(_) => {
                let target = self.cleanup_jump(statement)?;
                let block = match target {
                    | ControlTarget::Label(label) => self.label_block(label),
                    | ControlTarget::LoopBreak(id) | ControlTarget::SwitchBreak(id) => self
                        .targets
                        .get(&id)
                        .map(|targets| targets.break_to)
                        .ok_or_else(|| {
                            LoweringError::missing("resolved break target has no IR block", source)
                        })?,
                    | ControlTarget::LoopContinue(id) => self
                        .targets
                        .get(&id)
                        .and_then(|targets| targets.continue_to)
                        .ok_or_else(|| {
                            LoweringError::missing(
                                "resolved continue target has no IR block",
                                source,
                            )
                        })?,
                    | ControlTarget::FunctionExit(_) | ControlTarget::IndirectGoto(_) =>
                        return Err(LoweringError::missing(
                            "a direct jump resolves to a function exit or an indirect goto",
                            source,
                        )),
                };
                self.jump_away(block);
            },
            | S::Label(_, statement) => {
                let label = control.label.ok_or_else(|| {
                    LoweringError::missing("label identity is not retained", source)
                })?;
                let block = self.label_block(label);
                self.draft.jump(block, &[]);
                self.draft.switch_to(block);
                self.tasks.push(labeled_child(statement));
            },
            | S::Case(_, inner) | S::Default(inner) => {
                let label = control.label.ok_or_else(|| {
                    LoweringError::missing("case identity is not retained", source)
                })?;
                let block = self.labels.get(&label).copied().ok_or_else(|| {
                    LoweringError::missing("a case label has no dispatch block", source)
                })?;
                self.draft.jump(block, &[]);
                self.draft.switch_to(block);
                self.tasks.push(labeled_child(inner));
            },
            | S::Switch {
                condition_expression,
                body_statement,
            } => {
                let exit = self.draft.create_block(&[]);
                _ = self.targets.insert(
                    control.id,
                    JumpTargets {
                        break_to:    exit,
                        continue_to: None,
                    },
                );
                let (declaration, condition) = self.selection(condition_expression, source)?;
                if matches!(
                    control.generated,
                    crate::translation_phases::semantic_analysis::GeneratedControl::Runtime
                ) {
                    self.tasks.push(Task::EndSwitch { statement, exit });
                    self.tasks.push(child(body_statement));
                    self.tasks.push(Task::Switch { statement, exit });
                    self.tasks.push(match condition {
                        | Condition::Expression(condition) => Task::Evaluate(condition),
                        // The declared object's value, promoted as the
                        // switch's controlling value is (§6.8.4.2p5).
                        | Condition::Declared(binding) => Task::DeclaredValue {
                            binding,
                            to: Some(
                                self.unit
                                    .sema
                                    .control
                                    .statement(statement)
                                    .and_then(|s| s.switch)
                                    .map(|id| self.unit.sema.control.switches[id.0].ty)
                                    .ok_or_else(|| {
                                        LoweringError::missing(
                                            "switch dispatch facts are not retained",
                                            source,
                                        )
                                    })?,
                            ),
                            source,
                        },
                    });
                } else {
                    self.push_all(&[
                        Task::Switch { statement, exit },
                        child(body_statement),
                        Task::EndSwitch { statement, exit },
                    ]);
                }
                if let Some(declaration) = declaration {
                    self.tasks.push(Task::Declaration(declaration));
                }
            },
            | S::Declaration(declaration) => self.tasks.push(Task::Declaration(declaration)),
            | S::Attributed(attributed) => self.tasks.push(labeled_child(attributed.statement)),
            // GNU local labels only scope label names, which semantic
            // analysis already resolved to label identities.
            // GNU extension: GCC "Local Labels".
            | S::Null | S::LocalLabels(_) => {},
            | S::CaseRange(range) => {
                let label = control.label.ok_or_else(|| {
                    LoweringError::missing("case range identity is not retained", source)
                })?;
                let block = self.labels.get(&label).copied().ok_or_else(|| {
                    LoweringError::missing("a case range has no dispatch block", source)
                })?;
                self.draft.jump(block, &[]);
                self.draft.switch_to(block);
                self.tasks.push(labeled_child(range.statement));
            },
            | S::Asm(_) => self.assembly(statement, source)?,
            | S::MsAsm(_) =>
                return Err(LoweringError::unsupported(
                    Construct::InlineAssembly,
                    source,
                )),
            | S::Seh(_) | S::SehLeave =>
                return Err(LoweringError::unsupported(
                    Construct::StructuredExceptionHandling,
                    source,
                )),
            | S::ComputedGoto(slot) => {
                self.tasks.push(Task::IndirectJump(statement));
                self.tasks.push(Task::Evaluate(expression(slot, source)?));
            },
        }
        Ok(())
    }

    /// The declaration a C2y `if` or `switch` header makes, if any, and
    /// what the statement tests. A header nested in another one's
    /// expression is refused by name.
    /// C2y (N3356): the selection-statement header.
    fn selection(
        &self,
        slot: ExpressionSlot<'tu>,
        source: SourceVectors,
    ) -> Result<(Option<&'tu Declaration<'tu>>, Condition<'tu>), LoweringError> {
        let ExpressionSlot::Selection(header) = slot else {
            return Ok((None, Condition::Expression(expression(slot, source)?)));
        };
        let condition = match header.expression {
            | Some(slot) => Condition::Expression(expression(slot, source)?),
            | None => {
                let binding = match header.declaration.init_declarators.as_slice() {
                    | [init] => self
                        .unit
                        .sema
                        .correspondence
                        .declaration(init.declarator)
                        .and_then(|fact| fact.binding),
                    | _ => None,
                };
                Condition::Declared(binding.ok_or_else(|| {
                    LoweringError::missing("a selection header declares no object", source)
                })?)
            },
        };
        Ok((Some(header.declaration), condition))
    }

    /// Branches to `then` or `otherwise` on `condition`, after the
    /// declaration of a C2y selection header.
    /// C2y (N3356): the selection-statement header.
    fn selection_condition(
        &mut self,
        declaration: Option<&'tu Declaration<'tu>>,
        condition: Condition<'tu>,
        then: Block,
        otherwise: Block,
        source: SourceVectors,
    ) {
        match condition {
            | Condition::Expression(expression) => self.tasks.push(Task::Condition {
                expression,
                then,
                otherwise,
            }),
            | Condition::Declared(binding) => {
                self.tasks.push(Task::Branch { then, otherwise });
                self.tasks.push(Task::DeclaredValue {
                    binding,
                    to: None,
                    source,
                });
            },
        }
        if let Some(declaration) = declaration {
            self.tasks.push(Task::Declaration(declaration));
        }
    }

    /// Pops the switch's promoted controlling value and dispatches on it:
    /// each `case` and `default` of this switch, but not of a nested one,
    /// gets a block, and an absent `default` goes to the exit.
    /// C99: §6.8.4.2 paragraphs 4-5, p. 134; PDF p. 146.
    pub(super) fn switch(
        &mut self,
        statement: &'tu Statement<'tu>,
        exit: Block,
    ) -> Result<(), LoweringError> {
        let source = statement.source_vectors;
        let generated = self
            .unit
            .sema
            .control
            .statement(statement)
            .ok_or_else(|| {
                LoweringError::missing("switch emission facts are not retained", source)
            })?
            .generated;
        let folded = if let crate::translation_phases::semantic_analysis::GeneratedControl::Switch(
            selected,
        ) = generated
        {
            Some(selected)
        } else {
            None
        };
        let value = if folded.is_none() {
            let item = self.pop();
            // A wide value is the address of its limbs.
            Some(match item.operand {
                | Operand::Aggregate(address) if self.wide_bit_int(item.ty).is_some() => address,
                | _ => self.value(item, source)?,
            })
        } else {
            None
        };
        let facts = self
            .unit
            .sema
            .control
            .statement(statement)
            .and_then(|s| s.switch)
            .map(|id| self.unit.sema.control.switches[id.0])
            .ok_or_else(|| {
                LoweringError::missing("switch dispatch facts are not retained", source)
            })?;
        let wide = self.wide_bit_int(facts.ty).is_some();
        let ty = match self.repr(facts.ty, source)? {
            | Repr::Int { ty, .. } => ty,
            | _ if wide => Type::I64,
            | _ =>
                return Err(LoweringError::missing(
                    "a switch value is not an integer",
                    source,
                )),
        };
        let start = self.switch_blocks.len();
        let mut default = None;
        let mut cases = ArenaVec::new_in(self.scratch);
        let mut ranges = ArenaVec::new_in(self.scratch);
        let mut wide_cases = ArenaVec::new_in(self.scratch);
        let mut selected_target = None;
        for (ordinal, case) in facts.cases.iter().enumerate() {
            debug_assert_eq!(case.ordinal, ordinal, "case facts retain source order");
            if let Some(label) = facts.default
                && label.0 < case.label.0
                && default.is_none()
            {
                let block = self.case_block(label);
                default = Some(self.dispatch_target(
                    block,
                    facts.default_dispatch.ok_or_else(|| {
                        LoweringError::missing("default transition is not retained", source)
                    })?,
                    source,
                )?);
            }
            let block = self.case_block(case.label);
            let Some(dispatch) = case.dispatch else {
                continue;
            };
            let target = self.dispatch_target(block, dispatch, case.statement.source_vectors)?;
            if let Some(selected) = folded {
                if selected.is_some_and(|label| std::ptr::eq(label, case.statement)) {
                    selected_target = Some(target);
                }
                continue;
            }
            if wide {
                wide_cases.push((case.lower, case.range.then_some(case.upper), target));
            } else if case.range {
                ranges.push((case.lower.value, case.upper.value, target));
            } else {
                cases.push((case.lower.value, self.draft.edge(target, &[])));
            }
        }
        if let Some(label) = facts.default
            && default.is_none()
        {
            let block = self.case_block(label);
            default = Some(self.dispatch_target(
                block,
                facts.default_dispatch.ok_or_else(|| {
                    LoweringError::missing("default transition is not retained", source)
                })?,
                source,
            )?);
        }
        if default.is_none() {
            default = Some(self.dispatch_target(exit, facts.no_match, source)?);
        }
        if let Some(selected) = folded {
            let target = if selected.is_none() {
                exit
            } else {
                selected_target.or(default).ok_or_else(|| {
                    LoweringError::missing("folded switch selected label is not retained", source)
                })?
            };
            let edge = self.draft.edge(target, &[]);
            self.draft
                .terminate_and_continue_dead(Terminator::Jump(edge));
            self.switch_starts.push(start);
            return Ok(());
        }
        let value = value.expect("runtime switch evaluated its condition");
        // GNU inclusive ranges use one unsigned interval comparison each,
        // never an expansion proportional to the number of covered values.
        // GNU extension: <https://gcc.gnu.org/onlinedocs/gcc/Case-Ranges.html>.
        let default = default.expect("default or no-match transition has a block");
        if wide {
            self.wide_dispatch(value, facts.ty, &wide_cases, default, source)?;
        } else if ranges.is_empty() {
            let default = self.draft.edge(default, &[]);
            self.draft.terminate_and_continue_dead(Terminator::Switch {
                value,
                default,
                cases,
            });
        } else {
            let first = self.draft.create_block(&[]);
            let edge = self.draft.edge(first, &[]);
            self.draft.terminate(Terminator::Switch {
                value,
                default: edge,
                cases,
            });
            self.draft.seal(first);
            self.draft.switch_to(first);
            for (lower, upper, target) in ranges {
                let next = self.draft.create_block(&[]);
                let low = self.iconst(ty, lower);
                let span = self.iconst(ty, upper.wrapping_sub(lower));
                let offset = self.binary_inst(Opcode::Isub, InstFlags::empty(), value, low);
                let condition = self.icmp(crate::ir::IntCC::Ule, offset, span);
                self.draft.brif(condition, target, next);
                self.draft.seal(next);
                self.draft.switch_to(next);
            }
            let edge = self.draft.edge(default, &[]);
            self.draft
                .terminate_and_continue_dead(Terminator::Jump(edge));
        }
        self.switch_starts.push(start);
        Ok(())
    }

    /// Ends a switch body: falls into the exit and seals the case blocks,
    /// whose predecessors are now all known.
    pub(super) fn end_switch(&mut self, _statement: &'tu Statement<'tu>, exit: Block) {
        self.draft.jump(exit, &[]);
        let start = self.switch_starts.pop().expect("a switch is open");
        for index in start..self.switch_blocks.len() {
            let block = self.switch_blocks[index];
            self.draft.seal(block);
        }
        self.switch_blocks.truncate(start);
        self.draft.seal(exit);
        self.draft.switch_to(exit);
    }

    fn case_block(&mut self, label: LabelId) -> Block {
        let block = self.label_block(label);
        self.switch_blocks.push(block);
        block
    }

    fn dispatch_target(
        &mut self,
        target: Block,
        transition: Transition,
        source: SourceVectors,
    ) -> Result<Block, LoweringError> {
        if !self.transition_has_cleanup(transition) {
            return Ok(target);
        }
        let current = self.draft.current();
        let trampoline = self.draft.create_block(&[]);
        self.draft.switch_to(trampoline);
        self.cleanup_transition(transition, source)?;
        self.draft.jump(target, &[]);
        self.draft.switch_to(current);
        Ok(trampoline)
    }

    /// The address of the call `returned` is, inside parentheses, when the
    /// function returns a structure or union of fixed size and the call
    /// returns that very type: the call then takes the function's own
    /// result object, which the caller passed as parameter 0, as its own
    /// result object, as Clang and GCC pass it on, rather than a temporary
    /// that `return` copies. The result is the same, since the object is
    /// the caller's alone (every call passes a fresh one) and nothing reads
    /// it before the `return`, and the call is then in tail position, so
    /// the optimizer may make it a sibling call (`optimizer/tail_calls.rs`).
    /// A call of another type, a converted one included, keeps its
    /// temporary.
    /// C99: §6.8.6.4 paragraph 3, p. 139; PDF p. 151.
    fn returned_call(
        &mut self,
        returned: &'tu Expression<'tu>,
        source: SourceVectors,
    ) -> Result<Option<usize>, LoweringError> {
        if !matches!(self.repr(self.result, source)?, Repr::Aggregate)
            || types::variable_size(&self.unit.sema.types, self.result)
        {
            return Ok(None);
        }
        let mut call = returned;
        while let ExpressionType::Parenthesized { expression } = call.kind {
            call = expression;
        }
        if !matches!(call.kind, ExpressionType::Call { .. }) {
            return Ok(None);
        }
        let same_type = self
            .unit
            .sema
            .expression_info(call)
            .is_some_and(|info| info.ty.unqualified().index == self.result.index);
        Ok(same_type.then(|| std::ptr::from_ref(call).addr()))
    }

    /// Pops the returned value, converted to the result type, and returns.
    /// A structure or union result is copied into the object the caller
    /// passed as parameter 0, unless a call already filled that object
    /// ([`Self::returned_call`]).
    /// C99: §6.8.6.4 paragraph 3, p. 139; PDF p. 151.
    pub(super) fn return_value(
        &mut self,
        statement: &'tu Statement<'tu>,
    ) -> Result<(), LoweringError> {
        let item = self.pop();
        if let Some(call) = self.musttail.take() {
            return self.musttail_return(statement, call);
        }
        let source = self.record.syntax.source_vectors;
        let value = match self.repr(self.result, source)? {
            | Repr::Void => None,
            | Repr::Complex { .. } => {
                let to = self.draft.block_params(Draft::entry())[0];
                self.store_complex(to, item, source)?;
                None
            },
            | Repr::Int { .. } if types::limb_argument(&self.unit.sema.types, self.result) => {
                let to = self.draft.block_params(Draft::entry())[0];
                let value = self.value(item, source)?;
                self.store_limbs(value, to, self.result, source)?;
                None
            },
            | Repr::Aggregate => {
                let Operand::Aggregate(from) = item.operand else {
                    return Err(LoweringError::missing(
                        "a returned structure has no address",
                        source,
                    ));
                };
                let to = *self
                    .draft
                    .block_params(Draft::entry())
                    .first()
                    .ok_or_else(|| LoweringError::missing("a result has no object", source))?;
                if from == to {
                    _ = self.cleanup_jump(statement)?;
                    self.instrument_exit();
                    self.draft
                        .terminate_and_continue_dead(Terminator::Return(None));
                    return Ok(());
                }
                let size = if types::variable_size(&self.unit.sema.types, self.result) {
                    self.runtime_size(self.result, source)?
                } else {
                    let layout = types::layout(&self.unit.sema.types, self.result)
                        .map_err(|kind| at(kind, source))?;
                    self.iconst(Type::I64, i128::from(layout.size))
                };
                _ = self.draft.push(
                    self.memory_op(InstData::MemoryRange {
                        opcode: Opcode::Copy,
                        flags:  InstFlags::empty(),
                        align:  self.place_alignment(from, crate::ir::Align::BYTE),
                        args:   [to, from, size],
                    }),
                    None,
                );
                None
            },
            | _ => {
                let value = self.value(item, source)?;
                self.check_nonnull_return(statement, value);
                Some(value)
            },
        };
        _ = self.cleanup_jump(statement)?;
        self.instrument_exit();
        self.draft
            .terminate_and_continue_dead(Terminator::Return(value));
        Ok(())
    }

    /// The `return` of a call a `musttail` attribute marks: the call ends
    /// the function, returning what it returns. Its structure, complex or
    /// wide result went straight to this function's own result object
    /// ([`Self::musttail_result_object`]), so nothing is copied, and no
    /// variable length array's storage is released, since the frame goes
    /// with the call, as in Clang. A `cleanup` attribute's function would
    /// have to run after the call, which Clang refuses.
    /// Clang extension: Clang Attributes Reference, `musttail`.
    fn musttail_return(
        &mut self,
        statement: &'tu Statement<'tu>,
        (block, call, result): (Block, usize, Option<Value>),
    ) -> Result<(), LoweringError> {
        let source = statement.source_vectors;
        let facts = self
            .unit
            .sema
            .control
            .statement(statement)
            .and_then(|s| s.jump)
            .map(|id| self.unit.sema.control.jumps[id.0])
            .ok_or_else(|| LoweringError::missing("jump control facts are not retained", source))?;
        if self.transition_calls_cleanup(facts.transition) {
            return Err(LoweringError {
                kind:   super::LoweringErrorKind::MustTailCleanup,
                source: Some(source),
            });
        }
        if block != self.draft.current() {
            return Err(LoweringError::missing(
                "a musttail call is not in the block of its return",
                source,
            ));
        }
        let value = match self.repr(self.result, source)? {
            | Repr::Void | Repr::Complex { .. } | Repr::Aggregate => None,
            | Repr::Int { .. } if types::limb_argument(&self.unit.sema.types, self.result) => None,
            | _ => result,
        };
        self.draft.end_with_musttail(call, value);
        Ok(())
    }

    /// Pops a computed goto's `const void *` operand and passes it to the
    /// function's one indirect-branch block, as Clang does, so each label
    /// block has one indirect predecessor however many gotos there are. Like
    /// Clang, the jump releases no variable length array storage.
    /// GNU extension: GCC "Labels as Values".
    pub(super) fn indirect_jump(
        &mut self,
        statement: &'tu Statement<'tu>,
    ) -> Result<(), LoweringError> {
        let source = statement.source_vectors;
        let item = self.pop();
        let address = self.value(item, source)?;
        if !matches!(
            self.cleanup_jump(statement)?,
            ControlTarget::IndirectGoto(_)
        ) {
            return Err(LoweringError::missing(
                "a computed goto has no indirect jump facts",
                source,
            ));
        }
        let dispatch = self.indirect_block();
        let edge = self.draft.edge(dispatch, &[address]);
        self.draft
            .terminate_and_continue_dead(Terminator::Jump(edge));
        Ok(())
    }

    /// The block every computed goto passes its address to, ending in an
    /// indirect branch to each address-taken label, made on first use.
    fn indirect_block(&mut self) -> Block {
        if let Some(block) = self.indirect {
            return block;
        }
        let current = self.draft.current();
        let block = self.draft.create_block(&[Type::Ptr]);
        let address = self.draft.block_params(block)[0];
        let mut edges = ArenaVec::with_capacity_in(self.draft.labels.len(), self.scratch);
        for index in 0..self.draft.labels.len() {
            edges.push(self.draft.edge(self.draft.labels[index], &[]));
        }
        self.draft.switch_to(block);
        self.draft.terminate(Terminator::IndirectBr(address, edges));
        self.draft.switch_to(current);
        self.indirect = Some(block);
        block
    }

    /// The address `&&label` gives: a `block_addr` for a label of this
    /// function, and for a label of a function around this nested one the
    /// address that function keeps in its record
    /// ([`Self::outer_label_address`]). GNU extension: GCC "Labels as
    /// Values" and "Nested Functions".
    pub(super) fn label_address(
        &mut self,
        label: LabelId,
        source: SourceVectors,
    ) -> Result<Value, LoweringError> {
        let facts = self.unit.sema.control.labels[label.0];
        if facts.function != self.record.control.id {
            return self.outer_label_address(label, source);
        }
        let index = facts.address.ok_or_else(|| {
            LoweringError::missing("an addressed label has no address index", source)
        })?;
        let label = crate::ir::BlockLabel::new(index as usize);
        Ok(self.inst(InstData::BlockAddr { label }, Type::Ptr))
    }

    /// The label of a function around this one that the `goto`
    /// `statement` jumps to, if it leaves this function.
    fn nonlocal_label(&self, statement: &Statement<'_>) -> Option<LabelId> {
        let control = &self.unit.sema.control;
        let jump = control.statement(statement)?.jump?;
        match control.jumps[jump.0].target {
            | ControlTarget::Label(label)
                if control.labels[label.0].function != self.record.control.id =>
                Some(label),
            | _ => None,
        }
    }

    /// Jumps to `target`; what follows is unreachable until a label.
    fn jump_away(&mut self, target: Block) {
        let edge = self.draft.edge(target, &[]);
        self.draft
            .terminate_and_continue_dead(Terminator::Jump(edge));
    }

    pub(super) fn label_block(&mut self, label: LabelId) -> Block {
        if let Some(&block) = self.labels.get(&label) {
            return block;
        }
        let facts = &self.unit.sema.control.labels[label.0];
        debug_assert_eq!(facts.id, label, "label lookup preserves resolved identity");
        debug_assert_eq!(
            facts.function, self.record.control.id,
            "ordinary labels stay within their function"
        );
        let block = self.draft.create_block(&[]);
        _ = self.labels.insert(label, block);
        block
    }

    /// Pushes `tasks` so that they run in slice order.
    pub(super) fn push_all(&mut self, tasks: &[Task<'tu>]) {
        self.tasks.extend(tasks.iter().rev().copied());
    }
}

// Declarations and initialization

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Allocates the objects a block-scope declaration declares and
    /// schedules their initializers in declaration order. A static local is
    /// a global initialized before the program starts.
    /// C99: §6.7.8 paragraphs 9-10, p. 126; PDF p. 138; §6.8 paragraph 3,
    /// p. 131; PDF p. 143; §6.2.4 paragraph 5, p. 32; PDF p. 44.
    pub(super) fn declaration(
        &mut self,
        declaration: &'tu Declaration<'tu>,
    ) -> Result<(), LoweringError> {
        self.free_wide_temporaries();
        if self.unit.debug_variables {
            self.unit.note_declaration_typedefs(declaration);
        }
        let mut tasks = ArenaVec::new_in(self.scratch);
        let site = self
            .unit
            .sema
            .declaration_site(declaration)
            .ok_or_else(|| {
                LoweringError::missing(
                    "declaration type-site facts are not retained",
                    declaration.source_vectors,
                )
            })?;
        self.prepare_hoisted_layouts(
            std::ptr::from_ref(declaration).addr(),
            &mut tasks,
            declaration.source_vectors,
        )?;
        Self::prepare_site_tasks(site, &mut tasks);
        self.prepare_bound_tasks(site.bounds, &mut tasks, declaration.source_vectors)?;
        for init in declaration.init_declarators {
            let fact = self
                .unit
                .sema
                .correspondence
                .declaration(init.declarator)
                .ok_or_else(|| {
                    LoweringError::missing(
                        "declaration occurrence is not retained",
                        init.source_vectors,
                    )
                })?;
            if init.initializer.is_some() && fact.initializer.is_none() {
                return Err(LoweringError::missing(
                    "declaration initializer association is not retained",
                    init.source_vectors,
                ));
            }
            let binding = fact.binding.ok_or_else(|| {
                LoweringError::missing(
                    "declaration occurrence has no accepted binding",
                    init.source_vectors,
                )
            })?;
            let data = self.unit.sema.bindings[binding];
            // A block-scope static of variably modified type, such as
            // `static int (*p)[n];`, has no linkage; its bounds are evaluated
            // where the declaration is reached, as an automatic object's.
            // C99 §6.7.5.2p2, p. 116; PDF p. 128; §6.8p3, p. 131; PDF p. 143.
            if data.kind == BindingKind::Typedef
                || data.duration == Duration::Automatic
                || data.linkage == Linkage::None
            {
                self.prepare_bound_tasks(fact.site.bounds, &mut tasks, init.source_vectors)?;
            }
            tasks.push(Task::DeclareBinding(
                binding,
                fact.initializer.filter(|_| !fact.initializer_elided),
                init.source_vectors,
            ));
        }
        self.push_all(&tasks);
        Ok(())
    }

    pub(super) fn declare_binding(
        &mut self,
        binding: usize,
        initializer: Option<
            &'tu crate::translation_phases::parsing::declaration_syntax::Initializer<'tu>,
        >,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let data = self.unit.sema.bindings[binding];
        if data.kind != BindingKind::Object {
            return Ok(());
        }
        if data.duration.is_static_or_thread() {
            // The module planner owns which static initializers are emitted;
            // retained locals also keep their initializer's referents alive.
            // C99 §6.2.4p3, p. 32; PDF p. 44; §6.9p3-5, p. 140; PDF p. 152.
            if data.linkage == Linkage::None && self.unit.reachable.contains(&binding) {
                let global = self
                    .unit
                    .define_object(binding, Some(self.name), initializer)?;
                self.unit.describe_global(binding, global, self.debug_scope);
            }
            return Ok(());
        }
        _ = self.local(binding, source)?;
        let Some(initializer) = initializer else {
            return Ok(());
        };
        let object = Object::Local(binding);
        match initializer.kind {
            | InitializerType::AssignmentExpression(expression)
                if self.repr(data.ty, source)?.is_scalar() =>
            {
                // GCC reports a check of the initializer's operation at the
                // declared name, when the object is one of its registers.
                if self.gcc_reports() {
                    let root = if self.gcc_register(binding) {
                        super::sanitizer::Root::Register
                    } else {
                        super::sanitizer::Root::Memory
                    };
                    self.note_statement_site(expression, data.name.source_vectors, root);
                }
                self.tasks.push(Task::Initialize {
                    object,
                    offset: 0,
                    ty: data.ty,
                    bit_field: None,
                    reverse: false,
                });
                self.tasks.push(Task::Evaluate(expression));
            },
            | _ => {
                if let InitializerType::AssignmentExpression(expression) = initializer.kind {
                    // GCC copies a record in one statement.
                    self.note_statement_site(
                        expression,
                        data.name.source_vectors,
                        super::sanitizer::Root::Register,
                    );
                }
                self.tasks.push(Task::InitializeAggregate {
                    object,
                    ty: data.ty,
                    initializer,
                });
            },
        }
        Ok(())
    }
}

// The function frame

impl<'u, 'a, 'tu, 'ir, 's> FunctionLowerer<'u, 'a, 'tu, 'ir, 's> {
    /// Starts lowering `record`: the entry block's parameters are the
    /// arguments, converted on entry to the declared parameter types, which
    /// differ for an old-style definition (§6.9.1p10).
    pub(super) fn new(
        unit: &'u mut super::Unit<'a, 'tu, 'ir>,
        record: &'tu FunctionRecord<'tu>,
        func: FuncId,
        copy: Option<super::argument_pack::PackCopy<'a, 'tu>>,
        scratch: &'s Bump,
    ) -> Result<Self, LoweringError> {
        let source = record.syntax.source_vectors;
        let binding = record.binding.ok_or_else(|| {
            LoweringError::missing("a function definition has no binding", source)
        })?;
        let data = unit.sema.bindings[binding];
        let name = unit.context.string_cache.at(data.name.name);
        let TypeKind::Function { parameters, .. } = unit.sema.types.kind(data.ty) else {
            return Err(LoweringError::missing(
                "a function has no function type",
                source,
            ));
        };
        let signature = unit.module.function_signature(func);
        let mut draft = Draft::new(scratch, signature.params);
        if unit.stack_locals {
            draft.record_scopes();
        }
        let copy_is_none = copy.is_none();
        // A structure or union result comes first, before the C parameters,
        // as does GNU's result of variable size, which has no ABI layout.
        let first = usize::from(
            signature.result_param().is_some()
                || types::variable_size(&unit.sema.types, record.result),
        );
        if record.parameter_facts.len() != parameters.len() {
            return Err(LoweringError::missing(
                "parameter correspondence is not retained",
                source,
            ));
        }
        let mut lowerer = Self {
            static_rounding: super::static_rounding::function_rounding(
                unit.context,
                std::ptr::from_ref(record.syntax).addr(),
            ),
            unit,
            record,
            name,
            debug_scope: None,
            draft,
            scratch,
            #[cfg(feature = "recursive-lowering-study")]
            recursion: super::recursive::State::new(false, false),
            tasks: ArenaVec::new_in(scratch),
            operands: ArenaVec::new_in(scratch),
            complex_values: ArenaVec::new_in(scratch),
            decimal_carriers: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            dropped_casts: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            dropped_conversions: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            widened: ArenaVec::new_in(scratch),
            widened_constants: ArenaVec::new_in(scratch),
            runtime_constants: ArenaVec::new_in(scratch),
            query_starts: ArenaVec::new_in(scratch),
            conditional_arms: ArenaVec::new_in(scratch),
            hardbool_selects: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            plain_arm: false,
            floating_conversion: None,
            distributions: ArenaVec::new_in(scratch),
            initializer_values: ArenaVec::new_in(scratch),
            alignments: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            locals: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            incoming_sizes: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            labels: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            targets: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            switch_blocks: ArenaVec::new_in(scratch),
            switch_starts: ArenaVec::new_in(scratch),
            wide_temporaries: ArenaVec::new_in(scratch),
            wide_holds: 0,
            atomic_snapshot: None,
            result: record.result.unqualified(),
            bounds: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            vla_tokens: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            landings: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            landing_blocks: ArenaVec::new_in(scratch),
            terminate: None,
            indirect: None,
            musttail: None,
            instrumentation: None,
            returned_call: None,
            pack: None,
            chain_in: None,
            chain_record: None,
            static_chains: ArenaVec::new_in(scratch),
            trampolines: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            receiver: None,
            ub: super::sanitizer::FunctionSanitizer::new(scratch),
            borrowed: crate::target::LentFeatures::NONE,
            inlined_calls: ArenaVec::new_in(scratch),
        };
        lowerer.ub.disabled = lowerer
            .unit
            .sema
            .entity_attributes(binding)
            .map_or_else(Default::default, |attributes| {
                attributes.no_sanitize_undefined
            });
        lowerer.begin_subprogram(record, func);
        if copy_is_none {
            lowerer.flush_denormals_in_main(func, source)?;
        }
        lowerer.instrument_entry(func, !copy_is_none, source)?;
        if let Some(index) = signature.chain_param() {
            lowerer.chain_in = lowerer
                .draft
                .block_params(Draft::entry())
                .get(index)
                .copied();
        }
        // Address-taken labels become IR labels in their semantic address
        // order, so a label's address index is its IR label number, also in
        // static initializers lowered before this body.
        // GNU extension: GCC "Labels as Values".
        for &label in lowerer.unit.sema.control.address_taken(record.control.id) {
            let block = lowerer.label_block(label);
            lowerer.draft.labels.push(block);
        }
        let entry = Draft::entry();
        for (index, &value) in lowerer.draft.block_params(entry).iter().enumerate() {
            if let Some(layout) = signature
                .param_abi(index)
                .and_then(crate::ir::ParamAbi::layout)
            {
                _ = lowerer.alignments.insert(value, layout.align);
            }
        }
        let extension = lowerer.unit.sema.function_extensions.function(binding);
        let mut ir_index = first;
        for (index, facts) in record.parameter_facts.iter().enumerate() {
            let argument_index = ir_index;
            ir_index += 1;
            if extension.is_some_and(|extension| {
                extension
                    .sizes
                    .iter()
                    .any(|size| size.index as usize == index)
            }) {
                let size = *lowerer
                    .draft
                    .block_params(entry)
                    .get(ir_index)
                    .ok_or_else(|| {
                        LoweringError::missing("hidden size argument is not retained", source)
                    })?;
                ir_index += 1;
                if let Some(body) = facts.body_binding {
                    _ = lowerer.incoming_sizes.insert(body, size);
                }
                if let Some(prototype) = facts.prototype_binding {
                    _ = lowerer.incoming_sizes.insert(prototype, size);
                }
            }
            let Some(parameter) = facts.body_binding else {
                continue;
            };
            let Some(&value) = lowerer.draft.block_params(entry).get(argument_index) else {
                return Err(LoweringError::missing(
                    "a parameter has no argument",
                    source,
                ));
            };
            let declared = facts.declared;
            let incoming = facts.promoted;
            let parameter_source = lowerer.unit.sema.bindings[parameter].name.source_vectors;
            // GNU: a record of variable size arrives as the address of the
            // caller's copy, which is the parameter object.
            if types::variable_size(&lowerer.unit.sema.types, declared) {
                _ = lowerer.locals.insert(parameter, Local::Address(value));
                lowerer.describe_local(parameter, Local::Address(value));
                continue;
            }
            if matches!(
                lowerer.repr(declared, parameter_source)?,
                Repr::Aggregate | Repr::Complex { .. }
            ) {
                // C99 §6.9.1p10: the parameter object has its declared
                // storage alignment, independently of its ABI representation.
                let required =
                    super::alignment::storage_alignment(&lowerer.unit.sema.types, declared)
                        .map_err(|kind| at(kind, parameter_source))?;
                let provided = lowerer.place_alignment(value, crate::ir::Align::BYTE);
                let home = if provided.bytes() < required.bytes() {
                    let layout = types::layout(&lowerer.unit.sema.types, declared)
                        .map_err(|kind| at(kind, parameter_source))?;
                    let home = lowerer.fresh_object(layout.size, required, parameter_source)?;
                    let size = lowerer.iconst(Type::I64, i128::from(layout.size));
                    _ = lowerer.draft.push(
                        lowerer.memory_op(InstData::MemoryRange {
                            opcode: Opcode::Copy,
                            flags:  InstFlags::empty(),
                            align:  provided,
                            args:   [home, value, size],
                        }),
                        None,
                    );
                    home
                } else {
                    value
                };
                if lowerer.locals_survive_setjmp() {
                    lowerer.escape_for_setjmp(home, declared);
                }
                _ = lowerer.locals.insert(parameter, Local::Address(home));
                lowerer.describe_local(parameter, Local::Address(home));
                continue;
            }
            // GNU: a definition written with a member's type after a
            // declaration that took a transparent union. The composite type
            // keeps the union, so the argument arrives as the union's address
            // and the parameter takes the member. GCC manual, "Common Type
            // Attributes", `transparent_union`.
            if matches!(
                lowerer.repr(parameters[index], parameter_source)?,
                Repr::Aggregate
            ) {
                let unqualified = declared.unqualified();
                let member = lowerer.read(
                    super::work::Place::Memory(value),
                    unqualified,
                    unqualified,
                    parameter_source,
                )?;
                lowerer.operands.push(member);
                lowerer.initialize(Object::Local(parameter), 0, declared, None, false)?;
                continue;
            }
            // A bit-precise argument's padding bits are unspecified, and
            // one the convention passes in memory arrives as its address.
            let value = if types::limb_argument(&lowerer.unit.sema.types, incoming) {
                lowerer.load_limbs(value, incoming, parameter_source)?
            } else {
                let representation = lowerer.repr(incoming, parameter_source)?;
                lowerer.normalize(value, representation)
            };
            let argument = Item {
                operand: Operand::Value(value),
                ty:      incoming,
            };
            let converted =
                lowerer.convert_value(argument, declared.unqualified(), parameter_source)?;
            lowerer.operands.push(converted);
            lowerer.initialize(Object::Local(parameter), 0, declared, None, false)?;
        }
        if let Some(copy) = copy {
            lowerer.pack_items(copy.pack, ir_index, source)?;
        }
        lowerer.build_chain_record(lowerer.chain_in)?;
        // Bound expressions refer to prototype bindings. Semantic analysis
        // retains their body correspondence; no translation-unit scan or
        // source-position matching belongs in a per-function constructor.
        // C99: §6.9.1p10, p. 142; PDF p. 154.
        for facts in record.parameter_facts {
            let (Some(prototype), Some(body)) = (facts.prototype_binding, facts.body_binding)
            else {
                continue;
            };
            #[cfg(test)]
            {
                lowerer.unit.parameter_alias_visits += 1;
            }
            if let Some(&local) = lowerer.locals.get(&body) {
                _ = lowerer.locals.insert(prototype, local);
            }
        }
        lowerer.tasks.push(Task::Statement(record.syntax.body));
        let mut bound_tasks = ArenaVec::new_in(scratch);
        if record.old_style {
            for &site in record.parameter_sites {
                Self::prepare_site_tasks(site, &mut bound_tasks);
                lowerer.prepare_bound_tasks(site.bounds, &mut bound_tasks, source)?;
            }
        } else {
            for facts in record.parameter_facts {
                let site = facts.site.ok_or_else(|| {
                    LoweringError::missing("parameter entry site is not retained", source)
                })?;
                if site.ty != facts.original {
                    return Err(LoweringError::missing(
                        "parameter entry type does not match its original type",
                        source,
                    ));
                }
                Self::prepare_site_tasks(site, &mut bound_tasks);
                lowerer.prepare_bound_tasks(site.bounds, &mut bound_tasks, source)?;
            }
        }
        lowerer.push_all(&bound_tasks);
        Ok(lowerer)
    }

    /// Begins an external `main` by setting MXCSR's flush-to-zero (bit 15)
    /// and denormals-are-zero (bit 6) bits, when the options ask for it as
    /// Intel's icx does: its back end writes these three instructions at
    /// the top of `main` when it optimizes under a `fast` model, so the
    /// process flushes subnormal results and operands from there on, while
    /// constructors and other units' code before it do not. Subnormal
    /// numbers are otherwise kept as IEC 60559 has them, so lowering adds
    /// nothing to any other function.
    /// C99: §5.2.4.2.2 paragraph 3, p. 23; PDF p. 35 (subnormal numbers);
    /// §F.1 paragraph 1, p. 444; PDF p. 456 (IEC 60559 arithmetic).
    fn flush_denormals_in_main(
        &mut self,
        func: FuncId,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let function = self.unit.module.function(func);
        if !self.unit.context.configuration.flushes_denormals_in_main()
            || self.unit.target.is_wasm()
            || function.name != "main"
            || function.linkage != crate::ir::Linkage::External
        {
            return Ok(());
        }
        let control = self.fresh_object(
            4,
            crate::ir::Align::from_bytes(4).unwrap_or(crate::ir::Align::BYTE),
            source,
        )?;
        let asm = self.scratch.alloc(crate::ir::InlineAsm {
            template:     "stmxcsr $0\n\t$(orl $$32832, $0$|or dword ptr $0, 32832$)\n\tldmxcsr $0",
            operands:     self.scratch.alloc_slice_copy(&[crate::ir::AsmOperand {
                output:        true,
                early_clobber: false,
                constraint:    crate::ir::AsmConstraint::Memory,
                ty:            Type::I32,
                bytes:         4,
            }]),
            clobbers:     crate::ir::AsmClobbers::default(),
            side_effects: true,
            jumps:        false,
        });
        let args = self.scratch.alloc_slice_copy(&[control]);
        _ = self.draft.push(super::ssa::Op::InlineAsm(asm, args), None);
        Ok(())
    }

    /// Ends the body at its closing brace: `main` returns 0, any other
    /// function returns nothing or an indeterminate value, which its caller
    /// may not use (§6.9.1p12). Label blocks are sealed now that every
    /// `goto` is known.
    /// C99: §5.1.2.2.3 paragraph 1, p. 13; PDF p. 25.
    pub(super) fn finish_body(&mut self) -> Result<(), LoweringError> {
        let source = self.record.syntax.source_vectors;
        let value = match repr(&self.unit.sema.types, self.result)
            .map_err(|kind| at(kind, source))?
        {
            | Repr::Void | Repr::Aggregate | Repr::Complex { .. } => None,
            | representation => {
                let ty = representation
                    .value_type()
                    .ok_or_else(|| LoweringError::missing("a result has no value type", source))?;
                // A `main` whose result is not compatible with `int` returns
                // an unspecified status, so it gets no implicit zero.
                // C99 §5.1.2.2.3p1, p. 13; PDF p. 25.
                let main_zero = matches!(representation, Repr::Int { .. })
                    && self
                        .record
                        .binding
                        .and_then(|binding| self.unit.sema.function_policy(binding))
                        .ok_or_else(|| {
                            LoweringError::missing("function end policy is not retained", source)
                        })?
                        .end
                        == crate::translation_phases::semantic_analysis::FunctionEnd::MainZero;
                Some(if main_zero {
                    self.iconst(ty, 0)
                } else {
                    self.draft.poison(ty)
                })
            },
        };
        // The implicit return is the closing brace's, as in Clang's and
        // GCC's line tables.
        if self.unit.source_lines
            && let Some(line) = self
                .unit
                .context
                .user_source_end(source)
                .and_then(|brace| self.home_line(&brace))
        {
            self.draft.line = line;
        }
        if self.draft.locating
            && let Some(brace) = self.unit.context.user_source_end(source)
        {
            self.draft.location = self.debug_location(&brace);
        }
        self.instrument_exit();
        self.draft
            .terminate_and_continue_dead(Terminator::Return(value));
        self.dispatch_receiver();
        for index in 0..self.draft.blocks.len() {
            self.draft.seal(Block::new(index));
        }
        Ok(())
    }
}

/// What a selection statement tests: an expression, or the object a C2y
/// header declares without one.
#[derive(Clone, Copy)]
enum Condition<'tu> {
    Expression(&'tu Expression<'tu>),
    Declared(usize),
}

/// The expression a statement holds.
fn expression(
    slot: ExpressionSlot<'_>,
    source: SourceVectors,
) -> Result<&Expression<'_>, LoweringError> {
    match slot {
        | ExpressionSlot::Parsed(expression) => Ok(expression),
        // A C2y header nested in another one's expression.
        | ExpressionSlot::Selection(_) => Err(LoweringError::unsupported(
            Construct::SelectionDeclaration,
            source,
        )),
        | ExpressionSlot::Missing(_) => Err(LoweringError::missing(
            "a statement has no expression",
            source,
        )),
    }
}
