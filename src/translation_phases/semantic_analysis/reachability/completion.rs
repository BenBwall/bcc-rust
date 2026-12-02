//! The order in which Clang queues the warnings it gives as it finishes a
//! full expression (`Sema::CheckCompletedExpr`): its walk of the expression's
//! implicit conversions (`AnalyzeImplicitConversions` in `SemaChecking.cpp`)
//! reports a comparison's sign mismatch and tautology and a constant's
//! changed value through `DiagRuntimeBehavior`, which queues them for the end
//! of the function after what operators queued as they were built.
//!
//! Analysis meets those checks in its own order, so in a function the
//! warnings wait here until their full expression, or the declaration
//! initializer they belong to, is done; a compound literal's wait for the
//! full expression around it. [`Analyzer::finish_completed_checks`] then
//! hands them on in the order Clang's walk reaches them. That walk keeps a
//! stack: it steps through parentheses and the selection a `_Generic` or
//! `__builtin_choose_expr` makes, goes no further into a statement
//! expression or an unevaluated operand, and otherwise pushes an
//! expression's operands in order, so it reaches them last first, a call's
//! arguments included. An initializer list's expressions are pushed in the
//! order of the subobjects they initialize, as Clang's structured list holds
//! them: one a later designator overrides, or an excess one, is not checked,
//! and one a range designator wrote is checked once per element. A
//! conditional checks its condition and then each operand it may yield, an
//! assignment its left operand and then its right, and a comparison is
//! checked for a tautology before its operands, which it checks left first,
//! and for a sign mismatch after them.
//! C99: §6.8 paragraph 4, p. 131; PDF p. 143 (full expressions);
//! §5.1.1.3p1, p. 11; PDF p. 23.

use rustc_hash::FxBuildHasher;

use super::{
    super::{
        Analyzer,
        ExpressionType as E,
        SemanticErrorKind,
    },
    DeferredWarning,
};
use crate::{
    configuration::RuleSet,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            SyntaxOperand,
            declaration_syntax::{
                Initializer,
                InitializerType,
            },
            syntax::{
                BinaryOperator as B,
                Expression,
                UnaryOperator as U,
            },
        },
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
    },
};

/// Where the warnings of the current full expression begin among those
/// waiting, and whether something else than the full expression finishes
/// them: a declaration's initializer, or the full expression around a
/// compound literal. Statement expressions and compound literals save and
/// restore it around the full expressions they hold.
#[derive(Clone, Copy, Default)]
pub(in crate::translation_phases::semantic_analysis) struct CompletionMark {
    pub(super) start:    u32,
    /// The full expressions finish no waiting checks.
    initializer:         bool,
    /// The end of the initializer of the object declared outside a function
    /// that the code being analyzed is in: Clang queues a warning about code
    /// that runs there until the declaration is complete
    /// (`Sema::CheckCompleteVariableDeclaration`), after what it reports at
    /// once, and asks the initializer's own graph, which the `dead` flag
    /// stands for.
    pub(super) file_end: Option<SourceVectors>,
}

/// What holds the full expressions that [`Analyzer::begin_completed_checks`]
/// starts.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum Nested<'tu> {
    /// A statement expression: each full expression in it finishes its own
    /// checks.
    StatementExpression,
    /// A compound literal, whose initializer is part of the full
    /// expression around it (C99 §6.8p4), which Clang checks the
    /// literal's conversions with: they wait for that one.
    CompoundLiteral,
    /// A declaration's initializer, which finishes them once it is done.
    Initializer(&'tu Initializer<'tu>),
}

/// What finishes the waiting warnings.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum Completed<'tu> {
    Expression(&'tu Expression<'tu>),
    Initializer(&'tu Initializer<'tu>),
}

/// One step of Clang's walk, which keeps the checks it makes unless it is
/// in an initializer Clang's structured list does not hold: one a later
/// designator overrides, or an excess one, whose conversions Clang never
/// checks.
#[derive(Clone, Copy)]
enum Step<'tu> {
    Expression(&'tu Expression<'tu>, bool),
    Initializer(&'tu Initializer<'tu>, bool),
    /// A comparison whose operands are checked.
    AfterOperands(&'tu Expression<'tu>, bool),
}

/// Whether Clang gives the warning `kind` from its walk of a finished full
/// expression's conversions, rather than as it builds an operator or a call.
const fn analyzed_conversion(kind: SemanticErrorKind) -> bool {
    matches!(
        kind,
        SemanticErrorKind::SignCompare
            | SemanticErrorKind::TypeLimits(_)
            | SemanticErrorKind::ValueWarning(_)
    )
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Queues `warning` for the end of its function, or under Clang's rules
    /// keeps a check of a full expression's conversions until that full
    /// expression is done ([`Self::finish_completed_checks`]).
    pub(super) fn defer_warning(&mut self, warning: DeferredWarning) {
        let mark = self.reachability.completion;
        if analyzed_conversion(warning.kind)
            && (self.expression_depth != 0 || mark.initializer)
            && self.context.configuration.compiler_identity().rules() == RuleSet::Clang
        {
            self.reachability.completing.push(warning);
        } else {
            self.reachability.deferred.push(warning);
        }
    }

    /// Starts the full expressions that `nested` holds inside the current
    /// one, or the initializer of a declaration: returns the mark to restore
    /// after them. A compound literal's checks stay waiting when it is
    /// restored, for the full expression around it.
    pub(in crate::translation_phases::semantic_analysis) fn begin_completed_checks(
        &mut self,
        nested: Nested<'tu>,
    ) -> CompletionMark {
        let start = u32::try_from(self.reachability.completing.len()).unwrap_or(u32::MAX);
        let file_end = match nested {
            | Nested::Initializer(initializer) if self.functions.current.is_none() => Some(
                self.context
                    .file_location(Context::last_source_vector(initializer.source_vectors)),
            ),
            | Nested::Initializer(_) => None,
            | Nested::StatementExpression | Nested::CompoundLiteral =>
                self.reachability.completion.file_end,
        };
        std::mem::replace(
            &mut self.reachability.completion,
            CompletionMark {
                start,
                initializer: !matches!(nested, Nested::StatementExpression),
                file_end,
            },
        )
    }

    /// Restores the mark [`Self::begin_completed_checks`] returned.
    pub(in crate::translation_phases::semantic_analysis) const fn restore_completed_checks(
        &mut self,
        mark: CompletionMark,
    ) {
        self.reachability.completion = mark;
    }

    /// Whether checks of conversions wait for their full expression or
    /// initializer.
    pub(in crate::translation_phases::semantic_analysis) fn completion_waiting(&self) -> bool {
        !self.reachability.completing.is_empty()
    }

    /// Keeps `order`, the addresses of the expressions in `initializer`
    /// that stay written, in the order of the subobjects they initialize
    /// (`Writes::values_in_order`), for the walk of the checks waiting in
    /// it; without one the walk takes them in written order.
    pub(in crate::translation_phases::semantic_analysis) fn record_subobject_order(
        &mut self,
        initializer: &'tu Initializer<'tu>,
        order: Option<&'s [usize]>,
    ) {
        if let (InitializerType::InitializerList(_), Some(order)) = (initializer.kind, order) {
            _ = self
                .reachability
                .subobject_orders
                .insert(std::ptr::from_ref(initializer).addr(), order);
        }
    }

    /// Whether a finished full expression finishes its waiting checks too,
    /// which a declaration's initializer finishes instead.
    pub(in crate::translation_phases::semantic_analysis) const fn full_expression_completes(
        &self,
    ) -> bool {
        !self.reachability.completion.initializer
    }

    /// Queues the checks waiting since the current mark in the order
    /// Clang's walk of `root` reaches their expressions, and those it does
    /// not reach after them, in the order they came, for the reachability
    /// walk, which does not reach them either, to drop.
    pub(in crate::translation_phases::semantic_analysis) fn finish_completed_checks(
        &mut self,
        root: Completed<'tu>,
    ) {
        let start = self.reachability.completion.start as usize;
        if self.reachability.completing.len() <= start {
            return;
        }
        let scratch = self.scratch;
        let waiting = scratch.alloc_slice_copy(&self.reachability.completing[start..]);
        self.reachability.completing.truncate(start);
        // Each warning by its expression, in the order they came.
        let by_anchor = scratch.alloc_slice_fill_iter(
            waiting
                .iter()
                .enumerate()
                .map(|(index, warning)| (warning.anchor, index)),
        );
        by_anchor.sort_unstable();
        let taken = scratch.alloc_slice_fill_iter(waiting.iter().map(|_| false));
        let mut take =
            |analyzer: &mut Self, e: &'tu Expression<'tu>, after_operands: bool, keep: bool| {
                let anchor = std::ptr::from_ref(e).addr();
                let first = by_anchor.partition_point(|&(other, _)| other < anchor);
                for &(other, index) in &by_anchor[first..] {
                    if other != anchor {
                        break;
                    }
                    let warning = waiting[index];
                    // An expression a range designator wrote is checked once
                    // for each element it initializes.
                    if (warning.kind == SemanticErrorKind::SignCompare) == after_operands {
                        taken[index] = true;
                        if keep {
                            analyzer.reachability.deferred.push(warning);
                        }
                    }
                }
            };
        let mut steps = ArenaVec::new_in(scratch);
        steps.push(match root {
            | Completed::Expression(e) => Step::Expression(e, true),
            | Completed::Initializer(initializer) => Step::Initializer(initializer, true),
        });
        while let Some(step) = steps.pop() {
            match step {
                | Step::Expression(e, keep) => {
                    let e = self.conversion_walk_operand(e, &mut |analyzer, e| {
                        take(analyzer, e, false, keep);
                    });
                    Self::conversion_walk_step(e, keep, &mut steps);
                },
                | Step::Initializer(initializer, keep) => match initializer.kind {
                    | InitializerType::AssignmentExpression(e) =>
                        steps.push(Step::Expression(e, keep)),
                    | InitializerType::InitializerList(list) => {
                        let address = std::ptr::from_ref(initializer).addr();
                        match self.reachability.subobject_orders.get(&address).copied() {
                            | Some(order) =>
                                self.push_in_subobject_order(initializer, order, keep, &mut steps),
                            | None =>
                                for element in list.elements {
                                    steps.push(Step::Initializer(element.initializer, keep));
                                },
                        }
                    },
                },
                | Step::AfterOperands(e, keep) => take(self, e, true, keep),
            }
        }
        for (index, &warning) in waiting.iter().enumerate() {
            if !taken[index] {
                self.reachability.deferred.push(DeferredWarning {
                    unchecked: true,
                    ..warning
                });
            }
        }
    }

    /// Pushes the expressions of the list `initializer` in `order`, the
    /// order of the subobjects they initialize, as Clang's walk takes the
    /// children of the structured initializer list it made
    /// (`InitListChecker`), last first; an expression `order` does not hold,
    /// which a later designator overrode or which was in excess, is in no
    /// structured list, and its checks are dropped.
    /// C99: §6.7.8 paragraphs 17-20, pp. 126-127; PDF pp. 138-139.
    fn push_in_subobject_order(
        &self,
        initializer: &'tu Initializer<'tu>,
        order: &[usize],
        keep: bool,
        steps: &mut ArenaVec<'_, Step<'tu>>,
    ) {
        let scratch = self.scratch;
        let mut written = ArenaMap::with_hasher_in(FxBuildHasher, scratch);
        let mut lists = ArenaVec::new_in(scratch);
        lists.push(initializer);
        while let Some(list) = lists.pop() {
            match list.kind {
                | InitializerType::AssignmentExpression(e) => {
                    _ = written.insert(std::ptr::from_ref(e).addr(), (e, false));
                },
                | InitializerType::InitializerList(list) =>
                    lists.extend(list.elements.iter().map(|element| element.initializer)),
            }
        }
        for address in order {
            if let Some((_, held)) = written.get_mut(address) {
                *held = true;
            }
        }
        for &(e, held) in written.values() {
            if !held {
                steps.push(Step::Expression(e, false));
            }
        }
        for address in order {
            if let Some(&(e, _)) = written.get(address) {
                steps.push(Step::Expression(e, keep));
            }
        }
    }

    /// The expression Clang's walk checks for `e` (`IgnoreParenImpCasts`),
    /// through parentheses, `__extension__` and the operand a selection
    /// takes, calling `visit` with `e` and each layer on the way.
    /// GNU extension: GCC manual, "Other Builtins", "Alternate Keywords".
    /// C11: §6.5.1.1p3, p. 79; PDF p. 97.
    fn conversion_walk_operand(
        &mut self,
        mut e: &'tu Expression<'tu>,
        visit: &mut impl FnMut(&mut Self, &'tu Expression<'tu>),
    ) -> &'tu Expression<'tu> {
        loop {
            visit(self, e);
            e = match e.kind {
                | E::Parenthesized { expression }
                | E::Unary {
                    operator: U::Extension,
                    operand_expression: expression,
                } => expression,
                | E::Generic(_) | E::Builtin(_) =>
                    match self.expression_info(e).selected_expression {
                        | Some(selected) if !std::ptr::eq(selected, e) => selected,
                        | _ => return e,
                    },
                | _ => return e,
            };
        }
    }

    /// Pushes what Clang's walk checks after `e`, last first.
    /// C99: §6.5.8-§6.5.9, pp. 85-87; PDF pp. 97-99; §6.5.15-§6.5.16,
    /// pp. 90-93; PDF pp. 102-105.
    fn conversion_walk_step(
        e: &'tu Expression<'tu>,
        keep: bool,
        steps: &mut ArenaVec<'_, Step<'tu>>,
    ) {
        match e.kind {
            // `CheckConditionalOperator`: the condition, then each operand.
            | E::Conditional(c) => {
                steps.push(Step::Expression(c.else_expression, keep));
                steps.push(Step::Expression(c.then_expression, keep));
                steps.push(Step::Expression(c.condition_expression, keep));
            },
            | E::OmittedConditional(c) => {
                steps.push(Step::Expression(c.else_expression, keep));
                steps.push(Step::Expression(c.condition_expression, keep));
            },
            // `AnalyzeComparison`, `AnalyzeAssignment` and
            // `AnalyzeCompoundAssignment` check the left operand first.
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } if is_comparison(operator) => {
                steps.push(Step::AfterOperands(e, keep));
                steps.push(Step::Expression(right_expression, keep));
                steps.push(Step::Expression(left_expression, keep));
            },
            | E::Binary {
                operator,
                left_expression,
                right_expression,
            } if is_assignment(operator) => {
                steps.push(Step::Expression(right_expression, keep));
                steps.push(Step::Expression(left_expression, keep));
            },
            | E::Binary {
                left_expression,
                right_expression,
                ..
            } => {
                steps.push(Step::Expression(left_expression, keep));
                steps.push(Step::Expression(right_expression, keep));
            },
            | E::Cast {
                operand_expression, ..
            }
            | E::Unary {
                operand_expression, ..
            }
            | E::DirectMember {
                base_expression: operand_expression,
                ..
            }
            | E::IndirectMember {
                base_expression: operand_expression,
                ..
            } => steps.push(Step::Expression(operand_expression, keep)),
            | E::Call {
                function_expression,
                arguments,
            } => {
                steps.push(Step::Expression(function_expression, keep));
                for &argument in arguments {
                    steps.push(Step::Expression(argument, keep));
                }
            },
            | E::CompoundLiteral { initializer, .. } =>
                steps.push(Step::Initializer(initializer, keep)),
            | E::Builtin(builtin) =>
                for operand in builtin.operands {
                    if let SyntaxOperand::Expression(operand) = *operand {
                        steps.push(Step::Expression(operand, keep));
                    }
                },
            // Not a statement expression, whose full expressions are done,
            // nor an unevaluated operand.
            | _ => {},
        }
    }
}

const fn is_assignment(operator: B) -> bool {
    matches!(
        operator,
        B::Assignment
            | B::MultiplicationAssignment
            | B::DivisionAssignment
            | B::ModuloAssignment
            | B::AdditionAssignment
            | B::SubtractionAssignment
            | B::LeftShiftAssignment
            | B::RightShiftAssignment
            | B::BitwiseAndAssignment
            | B::BitwiseXorAssignment
            | B::BitwiseOrAssignment
    )
}

const fn is_comparison(operator: B) -> bool {
    matches!(
        operator,
        B::LessThan
            | B::GreaterThan
            | B::LessThanOrEqual
            | B::GreaterThanOrEqual
            | B::Equal
            | B::NotEqual
    )
}
