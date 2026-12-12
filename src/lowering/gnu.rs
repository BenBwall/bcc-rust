//! Cheap GNU control flow extensions over the existing explicit task stack.
//! GNU extension: GCC "Conditionals", "Statement Exprs", and "Case Ranges".
//! <https://gcc.gnu.org/onlinedocs/gcc/Conditionals.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Case-Ranges.html>
//! C99: §6.5.15 paragraph 4, p. 90; PDF p. 102 (conditional sequencing).

use super::{
    FunctionLowerer,
    Item,
    LoweringError,
    Operand,
    StatementMode,
    Task,
    ssa::Terminator,
};
use crate::{
    ir::Block,
    translation_phases::{
        parsing::syntax::{
            BlockItem,
            ConditionalExpression,
            Expression,
            StatementType,
        },
        semantic_analysis::ConversionKind,
    },
};

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Tests the saved first value before converting it to the result type.
    /// Thus a float/pointer condition is not narrowed before its truth test.
    /// GNU extension: GCC "Conditionals"; C99: §6.5.15p4, p. 90; PDF p. 102.
    pub(super) fn omitted_conditional(
        &mut self,
        e: &'tu Expression<'tu>,
        c: &'tu ConditionalExpression<'tu>,
        otherwise: Block,
        merge: Block,
    ) -> Result<(), LoweringError> {
        let source = e.source_vectors;
        let mut item = self.pop_truth();
        // Only lvalue conversion and decay precede the truth test. Sema's
        // arithmetic conversions belong to the saved true result afterward.
        for conversion in self.conversions(c.condition_expression) {
            match (conversion.kind, item.operand) {
                // GNU: a hardbool operand is checked once, as any read of it.
                | (ConversionKind::Lvalue, Operand::Place(place))
                    if self.hardbool(item.ty).is_some()
                        && self.hardbool(conversion.ty).is_none() =>
                    item = self.read_hardbool(place, item.ty, conversion.ty, source)?,
                | (ConversionKind::Arithmetic, Operand::Value(_))
                    if self.hardbool(item.ty).is_some()
                        && self.hardbool(conversion.ty).is_none() =>
                    item = self.convert_from_hardbool(item, None, conversion.ty, source)?,
                | (ConversionKind::Lvalue, Operand::Place(place)) =>
                    item = self.read(place, item.ty, conversion.ty, source)?,
                | (
                    ConversionKind::ArrayDecay | ConversionKind::FunctionDecay,
                    Operand::Place(place),
                ) => {
                    let value = match place {
                        | super::Place::Memory(value) => value,
                        | super::Place::Function(func) => self.nested_address(func, source)?,
                        | _ =>
                            return Err(LoweringError::missing(
                                "a decayed condition has no address",
                                source,
                            )),
                    };
                    item = Item {
                        operand: Operand::Value(value),
                        ty:      conversion.ty,
                    };
                },
                | _ => {},
            }
        }
        // The tested value is also the result, so a wide one keeps its
        // object (`truth` would free it).
        let truth = match item.operand {
            | Operand::Aggregate(address) if self.wide_bit_int(item.ty).is_some() =>
                self.wide_truth(address, item.ty, source)?,
            | _ => self.truth(item, source)?,
        };
        let ty = self.info(e)?.ty;
        // A void alternative makes the whole expression void (GNU), so the
        // tested value is discarded rather than passed to the merge.
        let true_edge = if self.repr(ty, source)? == super::types::Repr::Void {
            self.draft.edge(merge, &[])
        } else {
            let result = self.convert_value(item, ty, source)?;
            if self.complex_half(ty) && self.half_in_float() {
                // GCC's `_Complex _Float16` keeps its excess in `f32` parts.
                let result = self.single_operand(result, true, source)?;
                let parts = self.complex_parts(result, source)?;
                self.draft.edge(merge, &parts)
            } else if self.half(ty).is_some() && self.half_in_float() {
                // GCC's `_Float16` result keeps its excess in an `f32`
                // parameter.
                let value = self.excess(result, source)?;
                self.draft.edge(merge, &[value])
            } else {
                let result = self.settle(result);
                match result.operand {
                    // A complex result passes its real and imaginary parts
                    // (C99 §6.2.5p13), as the merge's two parameters.
                    | Operand::Complex(id) => {
                        let parts = self.complex_values[id as usize];
                        self.draft.edge(merge, &parts)
                    },
                    // A structure or a wide `_BitInt` passes its address.
                    | Operand::Aggregate(address) => self.draft.edge(merge, &[address]),
                    | _ => {
                        let value = self.value(result, source)?;
                        self.draft.edge(merge, &[value])
                    },
                }
            }
        };
        let edges = [true_edge, self.draft.edge(otherwise, &[])];
        self.draft.terminate(Terminator::Brif(truth, edges));
        self.draft.seal(otherwise);
        self.draft.switch_to(otherwise);
        self.tasks.push(Task::Merge {
            merge,
            ty,
            truth: false,
        });
        self.tasks.push(Task::JumpWithValue {
            merge,
            truth: false,
        });
        self.tasks.push(Task::Evaluate(c.else_expression));
        Ok(())
    }

    /// Executes a block for its final value or only for observable effects.
    /// Non-expression endings have void type. No recursive syntax walk.
    /// GNU extension: GCC "Statement Exprs".
    /// C99: §6.3.2.1p2-4, p. 46; PDF p. 58 (tail value conversions).
    pub(super) fn statement_expression(
        &mut self,
        expression: &'tu Expression<'tu>,
        mode: StatementMode,
    ) -> Result<(), LoweringError> {
        let resolved = self
            .unit
            .sema
            .statement_expression_facts(expression)
            .ok_or_else(|| {
                LoweringError::missing(
                    "statement-expression facts are not retained",
                    expression.source_vectors,
                )
            })?;
        let statement = resolved.block;
        let ty = resolved.result_type;
        let StatementType::Compound { items } = statement.kind else {
            return Err(LoweringError::missing(
                "a statement expression has no block",
                expression.source_vectors,
            ));
        };
        let facts = self.unit.sema.control.statement(statement).ok_or_else(|| {
            LoweringError::missing(
                "statement-expression control facts are not retained",
                statement.source_vectors,
            )
        })?;
        if items
            .iter()
            .any(|item| matches!(item, BlockItem::Declaration(_)))
        {
            self.enter_debug_block(statement);
        }
        // GNU: a value of variable size is snapshotted on the stack above
        // the block's arrays, which stay until an enclosing scope or the
        // function releases them.
        self.tasks.push(
            if mode == StatementMode::Value
                && super::types::variable_size(&self.unit.sema.types, ty)
            {
                Task::CleanupKeepStack(statement)
            } else {
                Task::CleanupNormal(statement)
            },
        );
        if let (Some(tail), Some(expression)) = (resolved.outer_tail, resolved.value_tail)
            && !self
                .unit
                .sema
                .control
                .statement(tail)
                .is_some_and(|facts| facts.elided)
        {
            if mode == StatementMode::Value && self.transition_has_cleanup(facts.exit) {
                self.tasks.push(Task::SnapshotArgument(expression));
            }
            // GCC and Clang both round a `_Float16` tail to its type.
            if mode == StatementMode::Value && self.excess_type(ty) {
                self.tasks.push(Task::Settle);
            }
            self.tasks.push(if mode == StatementMode::Effects {
                Task::StatementEffects(tail)
            } else {
                Task::StatementValue(tail)
            });
        } else if mode == StatementMode::Value {
            self.operands.push(Item {
                operand: Operand::Void,
                ty,
            });
        }
        let prefix = items.as_slice().get(..resolved.prefix).ok_or_else(|| {
            LoweringError::missing(
                "a statement expression has no retained prefix",
                expression.source_vectors,
            )
        })?;
        for item in prefix.iter().rev() {
            match *item {
                | BlockItem::Statement(s) => self.tasks.push(if mode == StatementMode::Effects {
                    Task::StatementEffects(s)
                } else {
                    Task::Statement(s)
                }),
                | BlockItem::Declaration(d) => self.tasks.push(Task::Declaration(d)),
                // A nested function is lowered as a function of its own
                // (`nested.rs`); its definition runs nothing here.
                // The definer evaluates the bounds of its type.
                | BlockItem::FunctionDefinition(definition) => {
                    let tasks = self.nested_definition(definition)?;
                    self.push_all(&tasks);
                },
            }
        }
        Ok(())
    }
}
