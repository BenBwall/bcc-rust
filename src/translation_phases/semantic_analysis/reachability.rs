//! Whether Clang's control-flow graph reaches an expression, for the warnings
//! that ask: `DiagIfReachable`, which keeps a warning about a discarded value
//! until the end of its function, and `DiagRuntimeBehavior`, which goes through
//! it. C does not ask this question, and neither does GCC, which warns in code
//! that does not run: each warning here is one C99 §5.1.1.3p1 permits.
//!
//! This is not the `dead` flag of [`super::emission`], which answers another
//! question: whether code generation has an insertion point. The two disagree
//! in both directions. A loop that never runs is emitted, and an unreferenced
//! label starts a block that code generation emits, but neither is reachable;
//! `__builtin_trap` leaves an insertion point, but does not return.
//!
//! The answer needs each condition's constant value, so a warning waits until
//! the function has been analyzed, as Clang's waits for its CFG. A function
//! with no such warning costs nothing. Then [`Analyzer::flow_statement`] and
//! [`Analyzer::flow_expression`] follow control through the function in
//! execution order, carrying whether the point they are at is reachable, and
//! `known_conditions` decides which edges Clang prunes
//! (`PruneTriviallyFalseEdges`). A jump backward can reach what the walk has
//! already passed, so it repeats until nothing new is reached, and `revisits`
//! keeps each repetition to what the new facts can change.
//!
//! Under GCC's rules a C2y named `break` or `continue` reaches the statement
//! semantic analysis resolved it to ([`Analyzer::named_jump_target`]), as a
//! `goto` reaches its label: what it reaches stays reached from pass to pass.
//! Clang 23's graph takes it for a plain `break` or `continue`.
//!
//! A warning is reported only if the walk reached its expression, so what the
//! walk does not read stays silent: an unevaluated operand, a type name's
//! bounds in a cast. Clang takes an expression its graph does not hold for
//! reachable, and under its rules so does this walk for one in an operand a
//! `_Generic` or `__builtin_choose_expr` drops, outside any unevaluated
//! operand, unless the warning is a check of a full expression's conversions
//! that Clang's walk of that full expression does not reach either
//! ([`completion`]). It drops the checks of an `asm` operand's conversions,
//! which no full expression finishes. Under Clang's rules the warnings come in
//! the order Clang queues them: as it builds each operator, and as it finishes
//! each full expression. After an error that is no promoted warning, Clang
//! reports each of them without asking, which here is each the walk comes
//! to, reachable or not. Clang's graph has no edge into an
//! `__except` handler, and does not hold the filter, which it then takes as
//! reachable; it builds no graph at all for a function with a `__finally`
//! block, so it reports each of that function's warnings and says nothing of
//! its end.
//! C99: §5.1.1.3p1, p. 11; PDF p. 23; §6.8, pp. 131-139; PDF pp. 143-151.

mod completion;
mod fallthrough;
mod gcc_fallthrough;
mod known_conditions;
mod return_flow;
mod revisits;

pub(super) use completion::{
    Completed,
    CompletionMark,
    Nested,
};
pub(super) use gcc_fallthrough::{
    EmittedFunction,
    HeldFunction,
    LateFallthrough,
};
use rustc_hash::FxBuildHasher;

use super::{
    Analyzer,
    ExpressionType as E,
    ReportOrder,
    SemanticErrorKind,
    types::{
        TagKind,
        TypeKind,
    },
};
use crate::{
    configuration::{
        CompilerIdentity,
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            Builtin,
            GenericSelection,
            OffsetMember,
            SyntaxOperand,
            declaration_syntax::{
                Declaration,
                Declarator,
                DesignatorType,
                DirectDeclarator,
                Initializer,
                InitializerType,
            },
            syntax::{
                BinaryOperator as B,
                ConstantExpressionSlot,
                Expression,
                ExpressionSlot,
                ForInitializer,
                Identifier,
                Statement,
                StatementType as S,
            },
        },
        preprocessing::KeywordTokenType,
    },
    util::{
        bump::{
            ArenaMap,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// A warning waiting for the end of its function.
#[derive(Clone, Copy)]
struct DeferredWarning {
    function:   usize,
    /// The identity of the expression whose reachability decides.
    anchor:     usize,
    group:      DiagnosticGroup,
    kind:       SemanticErrorKind,
    site:       SourceVectors,
    name:       Option<StringCacheId>,
    /// The ranges Clang underlines beside the caret.
    highlights: [SourceVectors; 2],
    /// Whether Clang's graph holds its expression.
    held:       Held,
    /// An error, not a warning of `group`.
    hard:       bool,
    /// A check of a full expression's conversions that Clang's walk of its
    /// full expression does not reach ([`completion`]), as in an operand a
    /// selection drops.
    unchecked:  bool,
    /// A check of the conversions of an initializer that Clang rejects
    /// and makes a recovery expression of, which does not check them
    /// ([`completion`]): it is reported as the walk alone decides, even
    /// when an error keeps Clang from asking its graph.
    rejected:   bool,
}

/// Whether Clang's graph holds a waiting warning's expression; it takes one
/// it does not hold as reachable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// As far as the walk reads it.
    Walked,
    /// It is about an `__except` filter, which the graph does not hold.
    Filter,
    /// It is in an operand a selection drops, which neither the graph nor
    /// the walk holds ([`Analyzer::in_selection_operand`]).
    Dropped,
    /// It stands for code bcc's emission keeps: reported unless the walk
    /// finds it unreachable, even where the walk never comes to it, as in
    /// the bound of a variable-length array in a type name.
    Required,
    /// It is about what GCC expands without optimizing, which the walk
    /// decides by GCC's rule (`ConditionRule::Gcc`): reported unless
    /// the walk finds it unreachable.
    Gcc,
}

/// Whether Clang gives the warning `kind` as it finishes a full expression
/// (`Sema::CheckCompletedExpr`), which it does not do for an `__except`
/// filter, rather than as it builds an operator or a call.
const fn completed_expression_check(kind: SemanticErrorKind) -> bool {
    !matches!(
        kind,
        SemanticErrorKind::ExceptionalConstant(..) | SemanticErrorKind::Nonnull(..)
    )
}

/// What the walk needs that analysis alone knows.
pub(super) struct ReachabilityState<'s> {
    deferred:                     ArenaVec<'s, DeferredWarning>,
    /// Under Clang's rules, the checks of the conversions of unfinished full
    /// expressions, which wait for them ([`completion`]).
    completing:                   ArenaVec<'s, DeferredWarning>,
    completion:                   CompletionMark,
    /// How the walk of the checks waiting in an initializer list takes its
    /// expressions, by the list's address.
    subobject_orders:             ArenaMap<'s, usize, completion::ListOrder<'s>>,
    /// Each enumeration's values, by tag, which tell whether a switch covers
    /// them, with each name and whether an attribute marks it unused.
    pub(super) enumerators:       ArenaMap<'s, usize, ArenaVec<'s, (i128, StringCacheId, bool)>>,
    /// The enumeration each enumerator belongs to, by binding.
    pub(super) enumerator_tags:   ArenaMap<'s, usize, usize>,
    /// The association each generic selection selects, by identity.
    pub(super) selected_generic:  ArenaMap<'s, usize, usize>,
    /// The functions with a `__finally` block, by identity.
    seh_finally:                  ArenaVec<'s, usize>,
    /// The functions being analyzed that hold a `switch` statement or a
    /// `fallthrough` statement, by identity, innermost last
    /// ([`fallthrough`]).
    fallthrough_marks:            ArenaVec<'s, (usize, fallthrough::FunctionMarks)>,
    /// The objects declared with a `cleanup` function, by binding, in
    /// order: GCC ends their scopes in a `finally` (`gcc_fallthrough`).
    pub(super) cleanup_variables: ArenaVec<'s, usize>,
    /// The objects GCC's front end has made addressable, by binding
    /// (`gcc_fallthrough`).
    pub(super) gcc_addressable:   ArenaMap<'s, usize, ()>,
    /// The attributed statements whose `fallthrough` attribute stands
    /// where it is no statement's, by identity ([`fallthrough`]).
    ignored_fallthroughs:         ArenaVec<'s, usize>,
}

impl<'s> ReachabilityState<'s> {
    pub(super) fn new(scratch: &'s Bump) -> Self {
        Self {
            deferred:             ArenaVec::new_in(scratch),
            completing:           ArenaVec::new_in(scratch),
            completion:           CompletionMark::default(),
            subobject_orders:     ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            enumerators:          ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            enumerator_tags:      ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            selected_generic:     ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            seh_finally:          ArenaVec::new_in(scratch),
            fallthrough_marks:    ArenaVec::new_in(scratch),
            cleanup_variables:    ArenaVec::new_in(scratch),
            gcc_addressable:      ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            ignored_fallthroughs: ArenaVec::new_in(scratch),
        }
    }
}

/// How a function can leave, which the warnings about reaching its end ask.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact about how the function can leave."
)]
struct Exits {
    /// Any `return` statement, reached or not, for what GCC's front end asks.
    any_return:   bool,
    /// The first `return` statement the walk reached.
    live_return:  Option<SourceVectors>,
    /// The first call of GNU `__builtin_return` the walk reached: a return
    /// from the function that is no `return` statement.
    live_apply:   Option<SourceVectors>,
    /// Any `return` with a value, reached or not, which `cl` asks: its
    /// C4716 is for a function without one.
    any_value:    bool,
    /// A `return` without one the walk reached.
    live_void:    bool,
    /// A call the walk reached does not return.
    abnormal:     bool,
    /// Any call, reached or not, to a function that does not return: GCC's
    /// front end sets `current_function_returns_abnormally` as it builds
    /// the call, so a statically dead one counts too.
    any_abnormal: bool,
}

/// One walk's knowledge, which only grows from pass to pass.
struct Flow<'s> {
    /// Each waiting warning's expression, and whether it is reached, once
    /// the walk comes to it.
    anchors:       ArenaMap<'s, usize, Option<bool>>,
    /// Labels a reachable jump names: the local label's declaration, or 0 for
    /// a function's own label, and the name.
    jumped_to:     ArenaMap<'s, (usize, StringCacheId), ()>,
    /// Labels whose address is taken, anywhere.
    address_taken: ArenaMap<'s, (usize, StringCacheId), ()>,
    /// A computed goto is reachable, so each of those labels is.
    computed_goto: bool,
    /// Loops whose head a back edge reaches, by identity.
    repeating:     ArenaMap<'s, usize, ()>,
    /// Conditions already decided, by identity.
    known:         ArenaMap<'s, usize, Option<bool>>,
    /// The loops and switches around the current point, innermost last.
    targets:       ArenaVec<'s, Target>,
    /// The loops and switches a reachable named `break` or `continue`
    /// leaves or continues, by identity, and how.
    named_exits:   ArenaMap<'s, usize, revisits::JumpsOut>,
    /// The switches around the current point, innermost last.
    switches:      ArenaVec<'s, SwitchFlow>,
    /// The local labels in scope, innermost last.
    local_labels:  ArenaVec<'s, (StringCacheId, usize)>,
    /// How the function can leave.
    exits:         Exits,
    /// What each switch's labels decide, by identity.
    switch_facts:  ArenaMap<'s, usize, SwitchFacts>,
    /// The last visits, which a repetition reads instead of what they hold.
    revisits:      revisits::Revisits<'s>,
    /// This pass reached something it may already have passed.
    changed:       bool,
    /// A `__leave` the walk reached in the innermost `__try` block.
    leaves:        bool,
    /// What Clang's check of the `case` labels asks, when the walk is for
    /// it ([`fallthrough`]).
    fallthrough:   Option<fallthrough::Facts<'s>>,
    /// The rule the walk decides conditions by.
    rule:          ConditionRule,
}

/// Whose rule decides the conditions of a walk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConditionRule {
    /// Clang's graph (`known_conditions`).
    Clang,
    /// GCC's, which decides a condition only when it is an integer
    /// constant expression ([`Analyzer::gcc_value_of`]); when the function
    /// is optimized (`optimizes`), GCC answers `__builtin_constant_p` only
    /// late, after it has expanded the builtins it checks.
    Gcc { optimizes: bool },
}

/// A statement `break` or `continue` jumps out of.
#[derive(Clone, Copy)]
struct Target {
    is_loop:   bool,
    breaks:    bool,
    continues: bool,
}

/// Which of a switch's labels its condition reaches.
#[derive(Clone, Copy)]
struct SwitchFlow {
    /// The condition's end is reachable.
    entered: bool,
    /// The constant condition's value.
    value:   Option<super::Integer>,
    /// Nothing reaches `default` or the statement's end directly: a case
    /// matches the constant condition, or the labels cover its enumeration.
    covered: bool,
}

/// What a switch's condition and labels decide, which no repetition changes.
#[derive(Clone, Copy)]
pub(super) struct SwitchFacts {
    pub(super) value:   Option<super::Integer>,
    pub(super) covered: bool,
    has_default:        bool,
}

impl<'s> Flow<'s> {
    fn new(scratch: &'s Bump) -> Self {
        Self {
            anchors:       ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            jumped_to:     ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            address_taken: ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            computed_goto: false,
            repeating:     ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            known:         ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            targets:       ArenaVec::new_in(scratch),
            named_exits:   ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            switches:      ArenaVec::new_in(scratch),
            local_labels:  ArenaVec::new_in(scratch),
            exits:         Exits::default(),
            switch_facts:  ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            revisits:      revisits::Revisits::new(scratch),
            changed:       false,
            leaves:        false,
            fallthrough:   None,
            rule:          ConditionRule::Clang,
        }
    }

    /// A reachable jump to `label`.
    fn jump(&mut self, label: (usize, StringCacheId)) {
        if self.jumped_to.insert(label, ()).is_none() {
            self.changed = true;
            self.revisits.reach_label(label);
        }
    }

    /// A reachable named jump leaves (`continues` false) or continues the
    /// loop or switch `target`.
    fn named_exit(&mut self, target: usize, continues: bool) {
        let exits = self.named_exits.entry(target).or_default();
        let reached = if continues {
            &mut exits.continues
        } else {
            &mut exits.breaks
        };
        if !*reached {
            *reached = true;
            self.changed = true;
            self.revisits.touch(target);
        }
    }

    /// The named jumps that leave or continue `statement`, added to what
    /// its own `break` and `continue` statements do.
    fn with_named_exits(&self, statement: &Statement<'_>, mut target: Target) -> Target {
        if let Some(exits) = self.named_exits.get(&std::ptr::from_ref(statement).addr()) {
            target.breaks |= exits.breaks;
            target.continues |= exits.continues;
        }
        target
    }
}

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Reports the warning at the end of the function if its expression
    /// `anchor` is reachable then, or outside a function at once, or after
    /// the initializer it is in ([`CompletionMark`]).
    /// C99: §6.7.8, pp. 125-130; PDF pp. 137-142.
    /// C99: §5.1.1.3p1, p. 11; PDF p. 23.
    pub(super) fn warn_if_reachable(
        &mut self,
        anchor: &'tu Expression<'tu>,
        group: DiagnosticGroup,
        kind: SemanticErrorKind,
        site: SourceVectors,
        name: Option<StringCacheId>,
    ) {
        if self.tainted {
            return;
        }
        let Some(function) = self.functions.current else {
            let order = self.file_initializer_order();
            self.with_report_order(order, |analyzer| {
                analyzer.group_diagnostic(group, kind, site, name, None);
            });
            return;
        };
        self.defer_warning(DeferredWarning {
            function: function.id,
            anchor: std::ptr::from_ref(anchor).addr(),
            group,
            kind,
            site,
            name,
            highlights: self.highlights,
            held: if self.in_seh_filter() {
                Held::Filter
            } else if self.context.configuration.compiler_identity().rules() == RuleSet::Clang
                && self.in_selection_operand()
            {
                Held::Dropped
            } else {
                Held::Walked
            },
            hard: false,
            unchecked: false,
            rejected: false,
        });
    }

    /// [`Self::warn_if_reachable`] for the warning about code bcc's emission
    /// keeps whether or not Clang's graph holds it ([`Held::Required`]):
    /// an immediate whose out-of-range value bcc's header does not use as
    /// Clang's instruction does.
    pub(super) fn warn_unless_unreachable(
        &mut self,
        anchor: &'tu Expression<'tu>,
        group: DiagnosticGroup,
        kind: SemanticErrorKind,
        site: SourceVectors,
    ) {
        let Some(function) = self.functions.current else {
            self.group_diagnostic(group, kind, site, None, None);
            return;
        };
        self.reachability.deferred.push(DeferredWarning {
            function: function.id,
            anchor: std::ptr::from_ref(anchor).addr(),
            group,
            kind,
            site,
            name: None,
            highlights: self.highlights,
            held: Held::Required,
            hard: false,
            unchecked: false,
            rejected: false,
        });
    }

    /// Reports error `kind` at the end of the function unless GCC, without
    /// optimizing, drops the code around `anchor` before it expands a
    /// builtin there ([`Held::Gcc`]).
    pub(super) fn error_where_gcc_expands(
        &mut self,
        anchor: &'tu Expression<'tu>,
        kind: SemanticErrorKind,
        site: SourceVectors,
    ) {
        let Some(function) = self.functions.current else {
            self.error(kind, site, None, None);
            return;
        };
        self.reachability.deferred.push(DeferredWarning {
            function: function.id,
            anchor: std::ptr::from_ref(anchor).addr(),
            group: DiagnosticGroup::ArgumentOutsideRange,
            kind,
            site,
            name: None,
            highlights: self.highlights,
            held: Held::Gcc,
            hard: true,
            unchecked: false,
            rejected: false,
        });
    }

    /// Where Clang's warnings about the function whose body is `body` go,
    /// which it gives as it finishes the function, after what it reported in
    /// the body and once it has read past the closing brace
    /// (`AnalysisBasedWarnings::IssueWarnings`).
    pub(super) fn analysis_end_order(&mut self, body: SourceVectors) -> ReportOrder {
        let closing = Context::last_source_vector(body);
        ReportOrder::FunctionEnd {
            place: self.context.file_location(closing),
            closing,
        }
    }

    /// Where a warning about code that runs outside a function goes among
    /// the others ([`CompletionMark`]).
    fn file_initializer_order(&self) -> ReportOrder {
        self.reachability
            .completion
            .file_end
            .map_or(self.report_order, ReportOrder::After)
    }

    /// Whether the code being analyzed outside a function is code that does
    /// not run, which Clang's `DiagRuntimeBehavior` leaves out there. In a
    /// function the warning waits for the reachability walk instead.
    pub(super) const fn dead_outside_function(&self) -> bool {
        self.functions.dead && self.functions.current.is_none()
    }

    /// [`Self::warn_if_reachable`] for a warning Clang's walk of a full
    /// expression gives (`AnalyzeImplicitConversions`), which steps through
    /// `_Generic` and `__builtin_choose_expr` into the operand they select
    /// (`IgnoreParenImpCasts`) and so checks no other. In a function the
    /// reachability walk follows the same selections. Outside one, the
    /// operand `__builtin_choose_expr` does not select is `dead`, as code
    /// generation skips it, and a warning in a `_Generic` waits for its
    /// selection ([`Self::hold_warning`]).
    /// C11: §6.5.1.1p3, p. 79; PDF p. 97. GNU extension: GCC manual, "Other
    /// Builtins".
    pub(super) fn warn_if_selected(
        &mut self,
        anchor: &'tu Expression<'tu>,
        group: DiagnosticGroup,
        kind: SemanticErrorKind,
        site: SourceVectors,
        name: Option<StringCacheId>,
    ) {
        if self.functions.current.is_some() {
            self.warn_if_reachable(anchor, group, kind, site, name);
        } else if !self.tainted && !self.functions.dead {
            let order = self.file_initializer_order();
            self.with_report_order(order, |analyzer| {
                analyzer.hold_warning(super::functions::HeldWarning {
                    group,
                    kind,
                    site,
                    name,
                    highlights: analyzer.highlights,
                });
            });
        }
    }

    /// Records that the current function has a `__finally` block.
    pub(super) fn note_seh_finally(&mut self) {
        if let Some(function) = self.functions.current
            && !self.reachability.seh_finally.contains(&function.id)
        {
            self.reachability.seh_finally.push(function.id);
        }
    }

    /// Whether an error that is not a promoted warning has been reported
    /// before the current function's end, which keeps Clang from asking its
    /// graph which warnings are reachable.
    pub(super) fn uncompilable_error(&mut self) -> bool {
        // An error by default, a warning group's included, as GCC counts
        // them.
        self.hard_errors != 0 || self.unused.gcc_errors != 0 || self.prior_error_read()
    }

    /// Clang builds no control-flow graph for the function `function`: its
    /// `CFGBuilder` does not support `__finally` (`VisitSEHTryStmt` in
    /// `CFG.cpp`), so `AnalysisBasedWarnings::IssueWarnings` reports every
    /// waiting warning and checks nothing that needs the graph.
    pub(super) fn without_clang_cfg(&self, function: usize) -> bool {
        self.context.configuration.compiler_identity().rules() == RuleSet::Clang
            && self.reachability.seh_finally.contains(&function)
    }

    /// Reports the current function's waiting warnings that are reachable,
    /// when its analysis is done.
    pub(super) fn report_reachable_warnings(&mut self) {
        let Some(function) = self.functions.current else {
            return;
        };
        let scratch = self.scratch;
        // Every full expression is done, so nothing should still wait for
        // one; what does goes on as it came.
        let start = self.reachability.completion.start as usize;
        if self.reachability.completing.len() > start {
            let waiting = scratch.alloc_slice_copy(&self.reachability.completing[start..]);
            self.reachability.completing.truncate(start);
            self.reachability.deferred.extend_from_slice(waiting);
        }
        let deferred =
            std::mem::replace(&mut self.reachability.deferred, ArenaVec::new_in(scratch));
        if !deferred.iter().any(|w| w.function == function.id) {
            self.reachability.deferred = deferred;
            return;
        }
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        let mut flow = Flow::new(scratch);
        // After an error that is no promoted warning, Clang reports every
        // waiting warning without building the graph
        // (`hasUncompilableErrorOccurred` in `IssueWarnings`). The walk
        // still runs: Clang queued no warning in what it does not come to,
        // and it decides about a rejected initializer's.
        let uncompilable = clang && self.uncompilable_error();
        let unwalked = self.without_clang_cfg(function.id);
        for warning in deferred.iter().filter(|w| w.function == function.id) {
            _ = flow
                .anchors
                .insert(warning.anchor, unwalked.then_some(true));
        }
        if !unwalked {
            loop {
                flow.changed = false;
                _ = self.flow_statement(&mut flow, function.syntax.body, true);
                if !flow.changed {
                    break;
                }
            }
        }
        // GCC's checks, walked again by GCC's rule.
        let mut gcc_flow = Flow::new(scratch);
        gcc_flow.rule = ConditionRule::Gcc {
            optimizes: self.gcc_optimizes(),
        };
        let mut gcc = false;
        for warning in deferred
            .iter()
            .filter(|w| w.function == function.id && w.held == Held::Gcc)
        {
            gcc = true;
            _ = gcc_flow.anchors.insert(warning.anchor, None);
        }
        while gcc {
            gcc_flow.changed = false;
            _ = self.flow_statement(&mut gcc_flow, function.syntax.body, true);
            gcc = gcc_flow.changed;
        }
        // Each warning was taken only where nothing recovered around it.
        let tainted = std::mem::replace(&mut self.tainted, false);
        // Clang reports them as it finishes the function, after what it
        // reported in the body (`AnalysisBasedWarnings::IssueWarnings`).
        let order = if clang {
            self.analysis_end_order(function.syntax.body.source_vectors)
        } else {
            self.report_order
        };
        self.with_report_order(order, |analyzer| {
            for warning in &deferred {
                if warning.function != function.id {
                    analyzer.reachability.deferred.push(*warning);
                } else if if warning.held == Held::Gcc {
                    gcc_flow.anchors.get(&warning.anchor).copied().flatten() != Some(false)
                } else if warning.held == Held::Filter {
                    // Clang's graph holds no filter, and it takes what it
                    // cannot find as reachable.
                    !completed_expression_check(warning.kind)
                } else if unwalked {
                    warning.rejected || !warning.unchecked
                } else {
                    match flow.anchors.get(&warning.anchor).copied().flatten() {
                        | Some(_) if uncompilable && !warning.rejected => !warning.unchecked,
                        | Some(reached) => reached,
                        // Clang's graph does not hold what a selection drops
                        // either, but takes it for reachable; a check of
                        // conversions is about it only from a full
                        // expression of its own, in a statement expression.
                        | None =>
                            warning.held == Held::Required
                                || (warning.held == Held::Dropped
                                    && !warning.unchecked
                                    && !warning.rejected),
                    }
                } {
                    analyzer.with_highlights(warning.highlights, |analyzer| {
                        if warning.hard {
                            analyzer.error(warning.kind, warning.site, warning.name, None);
                        } else {
                            analyzer.group_diagnostic(
                                warning.group,
                                warning.kind,
                                warning.site,
                                warning.name,
                                None,
                            );
                        }
                    });
                }
            }
        });
        self.tainted = tainted;
    }

    /// Records an enumerator, for Clang's reading of a switch over its type
    /// and for what each compiler says a `switch` handles.
    /// C99: §6.7.2.2 paragraph 3, p. 105; PDF p. 117.
    pub(super) fn note_enumerator(
        &mut self,
        tag: usize,
        name: Identifier,
        value: Option<super::Integer>,
        unused: bool,
    ) {
        let Some(value) = value.and_then(super::Integer::to_i128) else {
            return;
        };
        let scratch = self.scratch;
        self.reachability
            .enumerators
            .entry(tag)
            .or_insert_with(|| ArenaVec::new_in(scratch))
            .push((value, name.name, unused));
        if let Some(entry) = self.lookup(super::scopes::Namespace::Ordinary, name.name) {
            _ = self.reachability.enumerator_tags.insert(entry.binding, tag);
        }
    }

    /// Records which association a generic selection selects.
    /// C11: §6.5.1.1 paragraphs 2-3, p. 79; PDF p. 97.
    pub(super) fn note_selected_association(
        &mut self,
        generic: &'tu GenericSelection<'tu>,
        selected: Option<&'tu Expression<'tu>>,
    ) {
        if let Some(selected) = selected {
            _ = self.reachability.selected_generic.insert(
                std::ptr::from_ref(generic).addr(),
                std::ptr::from_ref(selected).addr(),
            );
        }
    }

    /// Whether the end of `statement` is reachable, when its start is if
    /// `live`, reading it again; [`Self::flow_statement`] decides when, and
    /// reads a compound statement.
    /// C99: §6.8, pp. 131-139; PDF pp. 143-151.
    fn walk_statement(
        &mut self,
        flow: &mut Flow<'s>,
        statement: &'tu Statement<'tu>,
        live: bool,
    ) -> bool {
        match statement.kind {
            | S::Declaration(declaration) => self.flow_declaration(flow, declaration, live),
            | S::Attributed(attributed) => self.flow_statement(flow, attributed.statement, live),
            | S::LocalLabels(names) => {
                for name in names {
                    flow.local_labels
                        .push((name.name, std::ptr::from_ref(statement).addr()));
                }
                live
            },
            | S::Label(name, child) => {
                let label = Self::label_key(flow, name.name);
                flow.revisits.note_label(label, statement);
                let jumped = flow.jumped_to.contains_key(&label)
                    || (flow.computed_goto && flow.address_taken.contains_key(&label));
                if jumped && let Some(facts) = &mut flow.fallthrough {
                    facts.note_jumped(statement);
                }
                self.flow_statement(flow, child, live || jumped)
            },
            | S::Goto(name) => {
                if live {
                    let label = Self::label_key(flow, name.name);
                    flow.jump(label);
                }
                false
            },
            | S::ComputedGoto(slot) => {
                if self.flow_slot(flow, slot, live) && !flow.computed_goto {
                    flow.changed = true;
                    flow.computed_goto = true;
                    for &label in flow.address_taken.keys() {
                        flow.revisits.reach_label(label);
                    }
                }
                false
            },
            | S::Default(child) => {
                let reached = live
                    || flow.fallthrough.is_some()
                    || flow
                        .switches
                        .last()
                        .is_some_and(|switch| switch.entered && !switch.covered);
                self.flow_statement(flow, child, reached)
            },
            | S::Case(bound, child) => {
                let reached =
                    live || flow.fallthrough.is_some() || self.case_reached(flow, bound, bound);
                self.flow_statement(flow, child, reached)
            },
            | S::CaseRange(range) => {
                let reached = live
                    || flow.fallthrough.is_some()
                    || self.case_reached(flow, range.lower, range.upper);
                self.flow_statement(flow, range.statement, reached)
            },
            | S::If {
                condition_expression,
                then_statement,
                else_statement,
            } => {
                let (yes, no) = self.flow_condition(flow, condition_expression, live);
                Self::note_exits(flow, statement, no, false);
                let then_end = self.flow_statement(flow, then_statement, yes);
                let else_end =
                    else_statement.map_or(no, |child| self.flow_statement(flow, child, no));
                then_end || else_end
            },
            | S::Switch {
                condition_expression,
                body_statement,
            } => self.flow_switch(flow, statement, condition_expression, body_statement, live),
            | S::While {
                condition_expression,
                body_statement,
            } => {
                let head = live || Self::repeats(flow, statement);
                let (yes, no) = self.flow_condition(flow, condition_expression, head);
                let (end, target) = self.flow_loop_body(flow, statement, body_statement, yes);
                if end || target.continues {
                    Self::repeat(flow, statement);
                }
                Self::note_exits(flow, statement, no, target.breaks);
                no || target.breaks
            },
            | S::DoWhile {
                condition_expression,
                body_statement,
            } => {
                let entry = live || Self::repeats(flow, statement);
                let (end, target) = self.flow_loop_body(flow, statement, body_statement, entry);
                let (yes, no) =
                    self.flow_condition(flow, condition_expression, end || target.continues);
                if yes {
                    Self::repeat(flow, statement);
                }
                Self::note_exits(flow, statement, no, target.breaks);
                no || target.breaks
            },
            | S::For(for_loop) => {
                let entry = match for_loop.initializer {
                    | Some(ForInitializer::Declaration(declaration)) =>
                        self.flow_declaration(flow, declaration, live),
                    | Some(ForInitializer::Expression(slot)) => self.flow_slot(flow, slot, live),
                    | None => live,
                };
                let head = entry || Self::repeats(flow, statement);
                let (yes, no) = for_loop
                    .condition_expression
                    .map_or((head, false), |slot| self.flow_condition(flow, slot, head));
                let (end, target) =
                    self.flow_loop_body(flow, statement, for_loop.body_statement, yes);
                let step = end || target.continues;
                let again = for_loop
                    .iteration_expression
                    .map_or(step, |slot| self.flow_slot(flow, slot, step));
                if again {
                    Self::repeat(flow, statement);
                }
                Self::note_exits(flow, statement, no, target.breaks);
                no || target.breaks
            },
            | S::Return(slot) => {
                let live = if let Some(slot) = slot {
                    self.flow_slot(flow, slot, live)
                } else {
                    live
                };
                flow.exits.any_return = true;
                flow.exits.any_value |= slot.is_some();
                if live && flow.exits.live_return.is_none() {
                    flow.exits.live_return = Some(statement.source_vectors);
                }
                flow.exits.live_void |= live && slot.is_none();
                false
            },
            | S::Break => {
                if live && let Some(target) = flow.targets.last_mut() {
                    target.breaks = true;
                }
                false
            },
            | S::Continue => {
                if live && let Some(target) = flow.targets.iter_mut().rev().find(|t| t.is_loop) {
                    target.continues = true;
                }
                false
            },
            // Clang 23's graph takes a named jump for a plain one of the
            // innermost loop or switch (`CFGBuilder::VisitBreakStmt` and
            // `VisitContinueStmt` read no label); GCC's goes to the
            // statement the name names.
            | S::NamedBreak(_) | S::NamedContinue(_) => {
                let continues = matches!(statement.kind, S::NamedContinue(_));
                let named = (self.context.configuration.compiler_identity().rules()
                    == RuleSet::Gcc)
                    .then(|| self.named_jump_target(statement))
                    .flatten();
                if live {
                    if let Some(target) = named {
                        flow.named_exit(std::ptr::from_ref(target).addr(), continues);
                    } else if continues {
                        if let Some(target) = flow.targets.iter_mut().rev().find(|t| t.is_loop) {
                            target.continues = true;
                        }
                    } else if let Some(target) = flow.targets.last_mut() {
                        target.breaks = true;
                    }
                }
                false
            },
            // An exception may leave the guarded block anywhere, so for `cl`
            // its filter and handler are reached where it begins. Clang's
            // graph adds no exception edges, so nothing reaches them there
            // (`CFGBuilder::VisitSEHTryStmt`, without `AddEHEdges`).
            // `__finally` runs however the block ends, and the code after it
            // only if both ends are reached. `__leave` ends the guarded
            // block. Microsoft Learn: "try-except statement", "try-finally
            // statement".
            | S::Seh(seh) => {
                let outer = std::mem::replace(&mut flow.leaves, false);
                let end = self.flow_statement(flow, seh.body, live);
                let end = std::mem::replace(&mut flow.leaves, outer) || end;
                match seh.filter {
                    | Some(filter) => {
                        let thrown = live
                            && self.context.configuration.compiler_identity()
                                == CompilerIdentity::Msvc;
                        let handler = self.flow_expression(flow, filter, thrown);
                        self.flow_statement(flow, seh.handler, handler) || end
                    },
                    | None => self.flow_statement(flow, seh.handler, live) && end,
                }
            },
            | S::SehLeave => {
                flow.leaves |= live;
                false
            },
            | S::Expression(slot) => self.flow_slot(flow, slot, live),
            | S::Asm(asm) => {
                // `CFGBuilder::VisitGCCAsmStmt` holds the operands. GCC's
                // return-flow analysis, which shares this walk, does not
                // read them here.
                let mut live = live;
                if self.context.configuration.compiler_identity().rules() == RuleSet::Clang {
                    for operand in asm.operands {
                        live = self.flow_expression(flow, operand.expression, live);
                    }
                }
                if live && asm.qualifiers.goto {
                    for name in asm.labels {
                        let label = Self::label_key(flow, name.name);
                        flow.jump(label);
                    }
                }
                live
            },
            | _ => live,
        }
    }

    /// The body of a loop, whose start is reachable if `live`: whether its
    /// end is, and what jumps out of it.
    fn flow_loop_body(
        &mut self,
        flow: &mut Flow<'s>,
        owner: &'tu Statement<'tu>,
        body: &'tu Statement<'tu>,
        live: bool,
    ) -> (bool, Target) {
        flow.targets.push(Target {
            is_loop:   true,
            breaks:    false,
            continues: false,
        });
        let end = self.flow_statement(flow, body, live);
        let target = flow.targets.pop().expect("this loop's target");
        (end, flow.with_named_exits(owner, target))
    }

    /// Records how control leaves `statement` other than at its end, for
    /// the check of the `case` labels: its condition is false (`no`), or a
    /// `break` leaves it (`breaks`).
    fn note_exits(flow: &mut Flow<'s>, statement: &'tu Statement<'tu>, no: bool, breaks: bool) {
        if let Some(facts) = &mut flow.fallthrough {
            facts.note_exits(statement, no, breaks);
        }
    }

    fn repeats(flow: &Flow<'s>, statement: &'tu Statement<'tu>) -> bool {
        flow.repeating
            .contains_key(&std::ptr::from_ref(statement).addr())
    }

    fn repeat(flow: &mut Flow<'s>, statement: &'tu Statement<'tu>) {
        let id = std::ptr::from_ref(statement).addr();
        if flow.repeating.insert(id, ()).is_none() {
            flow.changed = true;
            flow.revisits.touch(id);
        }
    }

    /// A label's name in the scope of the local labels around it.
    /// GNU extension: GCC manual, "Local Labels".
    fn label_key(flow: &Flow<'s>, name: StringCacheId) -> (usize, StringCacheId) {
        let scope = flow
            .local_labels
            .iter()
            .rev()
            .find(|&&(local, _)| local == name)
            .map_or(0, |&(_, scope)| scope);
        (scope, name)
    }

    /// A switch statement: its condition decides which labels are reached,
    /// with Clang's `shouldAddCase` for a constant, and its body starts
    /// unreachable.
    /// C99: §6.8.4.2 paragraph 4, p. 134; PDF p. 146.
    fn flow_switch(
        &mut self,
        flow: &mut Flow<'s>,
        statement: &'tu Statement<'tu>,
        condition: ExpressionSlot<'tu>,
        body: &'tu Statement<'tu>,
        live: bool,
    ) -> bool {
        let entered = self.flow_slot(flow, condition, live);
        let id = std::ptr::from_ref(statement).addr();
        let facts = if let Some(&facts) = flow.switch_facts.get(&id) {
            facts
        } else {
            let facts = if let ConditionRule::Gcc { optimizes } = flow.rule {
                self.gcc_switch_facts(statement, condition, optimizes)
            } else {
                self.switch_facts(statement, condition)
            };
            _ = flow.switch_facts.insert(id, facts);
            facts
        };
        flow.switches.push(SwitchFlow {
            entered,
            value: facts.value,
            covered: facts.covered,
        });
        flow.targets.push(Target {
            is_loop:   false,
            breaks:    false,
            continues: false,
        });
        let end = self.flow_statement(flow, body, false);
        let target = flow.targets.pop().expect("this switch's target");
        let target = flow.with_named_exits(statement, target);
        _ = flow.switches.pop();
        Self::note_exits(flow, statement, false, target.breaks);
        end || target.breaks || (entered && !facts.has_default && !facts.covered)
    }

    /// Whether a switch's condition is a constant, whether a label matches
    /// it or its labels cover its enumeration, and whether it has `default`.
    pub(super) fn switch_facts(
        &mut self,
        statement: &'tu Statement<'tu>,
        condition: ExpressionSlot<'tu>,
    ) -> SwitchFacts {
        let parsed = super::statements::slot_expression(condition);
        let value = parsed.and_then(|e| match self.evaluate_ignoring_side_effects(e) {
            | Some(super::emission::Value::Integer(value)) => Some(value),
            | _ => None,
        });
        let labels = self.switch_labels(statement);
        let bounds = |analyzer: &Self, label: &'tu Statement<'tu>| match label.kind {
            | S::Case(bound, _) => analyzer.case_value_range(bound, bound),
            | S::CaseRange(range) => analyzer.case_value_range(range.lower, range.upper),
            | _ => None,
        };
        let mut has_default = false;
        let mut covered = false;
        if let Some(labels) = labels {
            let mut ranges: ArenaVec<'_, (super::Integer, super::Integer)> =
                ArenaVec::new_in(self.scratch);
            for &label in labels.labels {
                has_default |= matches!(label.kind, S::Default(_));
                ranges.extend(bounds(self, label));
            }
            covered = value.map_or_else(
                || self.covers_enumeration(parsed, &ranges),
                |value| {
                    ranges
                        .iter()
                        .any(|&(low, high)| Self::in_case_range(value, low, high))
                        || self.covers_enumeration(parsed, &ranges)
                },
            );
        }
        SwitchFacts {
            value,
            covered,
            has_default,
        }
    }

    /// [`Self::switch_facts`] by GCC's rule ([`Self::gcc_value_of`]): only
    /// an integer constant expression condition has a value, and an
    /// enumeration the labels cover still reaches `default` and the end.
    fn gcc_switch_facts(
        &mut self,
        statement: &'tu Statement<'tu>,
        condition: ExpressionSlot<'tu>,
        optimizes: bool,
    ) -> SwitchFacts {
        let value = super::statements::slot_expression(condition)
            .and_then(|e| Self::gcc_value_of(self.expression_info(e), optimizes));
        let mut has_default = false;
        let mut covered = false;
        if let Some(labels) = self.switch_labels(statement) {
            for &label in labels.labels {
                has_default |= matches!(label.kind, S::Default(_));
                let bounds = match label.kind {
                    | S::Case(bound, _) => self.case_value_range(bound, bound),
                    | S::CaseRange(range) => self.case_value_range(range.lower, range.upper),
                    | _ => None,
                };
                covered |= value
                    .zip(bounds)
                    .is_some_and(|(value, (low, high))| Self::in_case_range(value, low, high));
            }
        }
        SwitchFacts {
            value,
            covered,
            has_default,
        }
    }

    /// Whether the innermost switch's condition reaches a case label.
    fn case_reached(
        &self,
        flow: &Flow<'s>,
        low: ConstantExpressionSlot<'tu>,
        high: ConstantExpressionSlot<'tu>,
    ) -> bool {
        let Some(switch) = flow.switches.last() else {
            return false;
        };
        if !switch.entered {
            return false;
        }
        let Some(value) = switch.value else {
            return true;
        };
        self.case_value_range(low, high)
            .is_none_or(|(low, high)| Self::in_case_range(value, low, high))
    }

    pub(super) fn case_value_range(
        &self,
        low: ConstantExpressionSlot<'tu>,
        high: ConstantExpressionSlot<'tu>,
    ) -> Option<(super::Integer, super::Integer)> {
        let value = |slot| match slot {
            | ConstantExpressionSlot::Parsed(bound) =>
                self.expression_info(bound.expression()).integer,
            | ConstantExpressionSlot::Missing(_) => None,
        };
        Some((value(low)?, value(high)?))
    }

    /// Whether a condition's `value` is in a case's range, the bounds being
    /// converted to its type. C99: §6.8.4.2 paragraph 5, p. 134; PDF p. 146.
    pub(super) fn in_case_range(
        value: super::Integer,
        low: super::Integer,
        high: super::Integer,
    ) -> bool {
        let converted = |bound: super::Integer| bound.cast(value.bits, value.signed).to_i128();
        match (value.to_i128(), converted(low), converted(high)) {
            | (Some(value), Some(low), Some(high)) => low <= value && value <= high,
            | _ => true,
        }
    }

    /// Clang's `isAllEnumCasesCovered`: `condition` has an enumeration type,
    /// through parentheses and a comma, and the labels hold each of its
    /// values, which leaves `default` and the end of the statement no edge.
    fn covers_enumeration(
        &self,
        condition: Option<&'tu Expression<'tu>>,
        ranges: &[(super::Integer, super::Integer)],
    ) -> bool {
        // GCC never takes the enumeration as complete; it records the
        // enumerators only for its `-Wswitch` checks.
        let Some(condition) = condition
            .filter(|_| self.context.configuration.compiler_identity().rules() == RuleSet::Clang)
        else {
            return false;
        };
        // The usual arithmetic conversions leave a conditional's result an
        // integer, and bcc keeps the enumeration.
        if matches!(
            Self::without_parentheses(condition).kind,
            E::Conditional(_) | E::OmittedConditional(_)
        ) {
            return false;
        }
        let ty = self.types.non_atomic(self.expression_info(condition).ty);
        let TypeKind::Tag(tag) = self.types.nodes[ty.index] else {
            return false;
        };
        if self.types.tags[tag].kind != TagKind::Enum {
            return false;
        }
        self.reachability
            .enumerators
            .get(&tag)
            .is_some_and(|values| {
                values.iter().all(|&(value, ..)| {
                    ranges.iter().any(|&(low, high)| {
                        low.to_i128()
                            .zip(high.to_i128())
                            .is_some_and(|(low, high)| low <= value && value <= high)
                    })
                })
            })
    }

    /// Whether the end of a declaration is reachable: its bounds and
    /// initializers run in order, those of a `static` object included, which
    /// can only hold unevaluated operands.
    /// C99: §6.7.5.2 paragraph 5, p. 117; PDF p. 129; §6.7.8, pp. 125-130;
    /// PDF pp. 137-142.
    fn flow_declaration(
        &mut self,
        flow: &mut Flow<'s>,
        declaration: &'tu Declaration<'tu>,
        live: bool,
    ) -> bool {
        let mut live = live;
        for init in declaration.init_declarators {
            live = self.flow_declarator(flow, init.declarator, live);
            if let Some(initializer) = init.initializer {
                live = self.flow_initializer(flow, initializer, live);
            }
        }
        live
    }

    fn flow_declarator(
        &mut self,
        flow: &mut Flow<'s>,
        declarator: Declarator<'tu>,
        live: bool,
    ) -> bool {
        let mut live = live;
        for direct in declarator.kind {
            match *direct {
                | DirectDeclarator::Array {
                    assignment_expression: Some(bound),
                    ..
                } => live = self.flow_expression(flow, bound, live),
                | DirectDeclarator::Parenthesized(inner) =>
                    live = self.flow_declarator(flow, inner.declarator, live),
                | _ => {},
            }
        }
        live
    }

    fn flow_initializer(
        &mut self,
        flow: &mut Flow<'s>,
        initializer: &'tu Initializer<'tu>,
        live: bool,
    ) -> bool {
        match initializer.kind {
            | InitializerType::AssignmentExpression(e) => self.flow_expression(flow, e, live),
            | InitializerType::InitializerList(list) => {
                let mut live = live;
                for element in list.elements {
                    for designator in element.designation.iter().flat_map(|d| d.designators) {
                        match designator.kind {
                            | DesignatorType::Array(index) =>
                                live = self.flow_expression(flow, index.expression(), live),
                            | DesignatorType::Range(range) => {
                                live = self.flow_expression(flow, range.lower.expression(), live);
                                live = self.flow_expression(flow, range.upper.expression(), live);
                            },
                            | _ => {},
                        }
                    }
                    live = self.flow_initializer(flow, element.initializer, live);
                }
                live
            },
        }
    }

    fn flow_slot(&mut self, flow: &mut Flow<'s>, slot: ExpressionSlot<'tu>, live: bool) -> bool {
        match slot {
            | ExpressionSlot::Parsed(e) => self.flow_expression(flow, e, live),
            | ExpressionSlot::Selection(header) => {
                let live = self.flow_declaration(flow, header.declaration, live);
                header
                    .expression
                    .map_or(live, |slot| self.flow_slot(flow, slot, live))
            },
            | ExpressionSlot::Missing(_) => live,
        }
    }

    /// A condition in a slot: whether its true and its false edge are
    /// reachable.
    fn flow_condition(
        &mut self,
        flow: &mut Flow<'s>,
        slot: ExpressionSlot<'tu>,
        live: bool,
    ) -> (bool, bool) {
        match slot {
            | ExpressionSlot::Parsed(e) => self.flow_branch(flow, e, live),
            | ExpressionSlot::Selection(header) => {
                let live = self.flow_declaration(flow, header.declaration, live);
                header
                    .expression
                    .map_or((live, live), |slot| self.flow_condition(flow, slot, live))
            },
            | ExpressionSlot::Missing(_) => (live, live),
        }
    }

    /// Whether `e`'s true and false edges are reachable, as Clang's
    /// `VisitLogicalOperator` links `&&` and `||` to the branch they decide.
    /// C99: §6.5.13p4, p. 89; PDF p. 101; §6.5.14p4, p. 89; PDF p. 101.
    fn flow_branch(
        &mut self,
        flow: &mut Flow<'s>,
        e: &'tu Expression<'tu>,
        live: bool,
    ) -> (bool, bool) {
        let known = self.known_condition(flow, e);
        let (yes, no) = match Self::without_parentheses(e).kind {
            | E::Binary {
                operator: B::LogicalAnd,
                left_expression,
                right_expression,
            } => {
                let (left_yes, left_no) =
                    self.flow_branch(flow, Self::without_parentheses(left_expression), live);
                let (right_yes, right_no) =
                    self.flow_branch(flow, Self::without_parentheses(right_expression), left_yes);
                (right_yes, left_no || right_no)
            },
            | E::Binary {
                operator: B::LogicalOr,
                left_expression,
                right_expression,
            } => {
                let (left_yes, left_no) =
                    self.flow_branch(flow, Self::without_parentheses(left_expression), live);
                let (right_yes, right_no) =
                    self.flow_branch(flow, Self::without_parentheses(right_expression), left_no);
                (left_yes || right_yes, right_no)
            },
            | _ => {
                let end = self.flow_expression(flow, e, live);
                (end, end)
            },
        };
        (yes && known != Some(false), no && known != Some(true))
    }

    /// Whether the end of `e` is reachable, when its start is if `live`.
    /// A waiting warning's expression counts as reached at its end, where the
    /// CFG holds it: after a call in it that does not return.
    /// C99: §5.1.2.3p2, p. 13; PDF p. 25; §6.5, pp. 67-94; PDF pp. 79-106.
    fn flow_expression(
        &mut self,
        flow: &mut Flow<'s>,
        e: &'tu Expression<'tu>,
        live: bool,
    ) -> bool {
        let end = match e.kind {
            | E::Parenthesized { expression }
            | E::Unary {
                operand_expression: expression,
                ..
            }
            | E::Cast {
                operand_expression: expression,
                ..
            }
            | E::DirectMember {
                base_expression: expression,
                ..
            }
            | E::IndirectMember {
                base_expression: expression,
                ..
            } => self.flow_expression(flow, expression, live),
            // TCC restores its code generation state after a statement
            // expression, which nothing can enter from outside, so what ends
            // a path inside one, as a `return`, does not end the path past
            // it (`unary` in `tccgen.c`).
            | E::StatementExpression(statement)
                if self.context.configuration.compiler_identity() == CompilerIdentity::Tcc =>
            {
                _ = self.flow_statement(flow, statement, live);
                live
            },
            | E::StatementExpression(statement) => self.flow_statement(flow, statement, live),
            | E::Binary {
                operator: B::LogicalAnd | B::LogicalOr,
                ..
            } => {
                let (yes, no) = self.flow_branch(flow, e, live);
                yes || no
            },
            // `CFGBuilder::VisitBinaryOperator` lays out a simple assignment's
            // right operand first; a compound one is another class of statement
            // and its children go in order. C leaves the order unspecified.
            // C99: §6.5.16p4, p. 91; PDF p. 103.
            | E::Binary {
                operator: B::Assignment,
                left_expression,
                right_expression,
            } => {
                let live = self.flow_expression(flow, right_expression, live);
                self.flow_expression(flow, left_expression, live)
            },
            | E::Binary {
                left_expression,
                right_expression,
                ..
            } => {
                let live = self.flow_expression(flow, left_expression, live);
                self.flow_expression(flow, right_expression, live)
            },
            | E::Conditional(c) => {
                let (yes, no) = self.flow_branch(flow, c.condition_expression, live);
                let then_end = self.flow_expression(flow, c.then_expression, yes);
                let else_end = self.flow_expression(flow, c.else_expression, no);
                then_end || else_end
            },
            | E::OmittedConditional(c) => {
                let (yes, no) = self.flow_branch(flow, c.condition_expression, live);
                let else_end = self.flow_expression(flow, c.else_expression, no);
                yes || else_end
            },
            | E::Call {
                function_expression,
                arguments,
            } => {
                let mut end = self.flow_expression(flow, function_expression, live);
                for &argument in arguments {
                    end = self.flow_expression(flow, argument, end);
                }
                // GNU `__builtin_return` leaves the function as a `return`
                // does: GCC's graph gives its block an edge to the exit, so
                // the function has a return and, where the walk reaches the
                // call, does return.
                if self.calls_builtin_return(function_expression) {
                    flow.exits.any_return = true;
                    if end && flow.exits.live_apply.is_none() {
                        flow.exits.live_apply = Some(e.source_vectors);
                    }
                    false
                } else {
                    if !end && self.call_does_not_return(function_expression) {
                        flow.exits.any_abnormal = true;
                    }
                    end && !self.cfg_call_does_not_return(
                        flow,
                        function_expression,
                        arguments.as_slice(),
                    )
                }
            },
            | E::CompoundLiteral { initializer, .. } =>
                self.flow_initializer(flow, initializer, live),
            | E::LabelAddress(name) => {
                let label = Self::label_key(flow, name.name);
                if flow.address_taken.insert(label, ()).is_none() && flow.computed_goto {
                    flow.changed = true;
                    flow.revisits.reach_label(label);
                }
                live
            },
            | E::Generic(generic) => {
                let selected = self
                    .reachability
                    .selected_generic
                    .get(&std::ptr::from_ref(generic).addr())
                    .copied();
                generic
                    .associations
                    .iter()
                    .find(|association| {
                        Some(std::ptr::from_ref(association.expression).addr()) == selected
                    })
                    .map_or(live, |association| {
                        self.flow_expression(flow, association.expression, live)
                    })
            },
            | E::Builtin(builtin) => self.flow_builtin(flow, builtin, live),
            // A `sizeof` of a variable length type evaluates its bounds; an
            // operand is not evaluated for its own sake.
            // C99: §6.5.3.4p2, p. 80; PDF p. 92.
            | E::SizeofType(name) => name.declarator.map_or(live, |declarator| {
                self.flow_declarator(flow, declarator, live)
            }),
            | _ => live,
        };
        if let Some(reached) = flow.anchors.get_mut(&std::ptr::from_ref(e).addr()) {
            *reached = Some(reached.unwrap_or(false) || end);
        }
        end
    }

    /// A builtin with operands: `__builtin_choose_expr` evaluates the operand
    /// its condition selects, and `offsetof` its indices.
    /// GNU extension: GCC manual, "Other Builtins".
    fn flow_builtin(
        &mut self,
        flow: &mut Flow<'s>,
        builtin: &'tu Builtin<'tu>,
        live: bool,
    ) -> bool {
        if builtin.keyword == KeywordTokenType::BuiltinChooseExpr {
            let [
                SyntaxOperand::Expression(condition),
                SyntaxOperand::Expression(yes),
                SyntaxOperand::Expression(no),
            ] = *builtin.operands.as_slice()
            else {
                return live;
            };
            return match Self::constant_truth(self.expression_info(condition)) {
                | Some(true) => self.flow_expression(flow, yes, live),
                | Some(false) => self.flow_expression(flow, no, live),
                | None => live,
            };
        }
        let mut live = live;
        for operand in builtin.operands {
            if let SyntaxOperand::Expression(operand) = *operand {
                live = self.flow_expression(flow, operand, live);
            }
        }
        for member in builtin.members {
            if let OffsetMember::Index(index) = *member {
                live = self.flow_expression(flow, index, live);
            }
        }
        live
    }

    /// Whether Clang's graph ends the block at a call through `callee`
    /// (`CFGBuilder::VisitCallExpr`), as [`Self::cfg_call_does_not_return`]
    /// decides, deciding conditions with the cache `known`.
    /// C11: §6.7.4 paragraph 8, p. 126; PDF p. 144.
    pub(super) fn cfg_noreturn_call(
        &mut self,
        known: &mut ArenaMap<'_, usize, Option<bool>>,
        callee: &'tu Expression<'tu>,
        arguments: &'tu [&'tu Expression<'tu>],
    ) -> bool {
        if self.call_does_not_return(callee) {
            return true;
        }
        let designator = Self::without_parentheses(callee);
        let E::Identifier(name) = designator.kind else {
            return false;
        };
        let intrinsic = self
            .expression_info(designator)
            .binding
            .is_some_and(|binding| {
                !matches!(
                    self.bindings[binding].origin,
                    super::BindingOrigin::User
                        | super::BindingOrigin::ImplicitOrdinary
                        | super::BindingOrigin::ImplicitLibrary
                )
            });
        if !intrinsic {
            return false;
        }
        match self.context.string_cache.at(name.name) {
            | "__builtin_trap" | "__builtin_verbose_trap" | "__builtin_eh_return" => true,
            | "__builtin_assume" | "__assume" => arguments
                .first()
                .is_some_and(|&condition| self.known_condition_in(known, condition) == Some(false)),
            | _ => false,
        }
    }

    /// Clang's `FunctionDecl::isNoReturn` and the CFG's `__builtin_assume` or
    /// Microsoft `__assume` of a false condition. A call through a function
    /// that is `noreturn` differs from [`Self::call_does_not_return`] in the
    /// builtins whose call Clang emits without ending the block, as
    /// `__builtin_trap`. C11: §6.7.4 paragraph 8, p. 126; PDF p. 144.
    fn cfg_call_does_not_return(
        &mut self,
        flow: &mut Flow<'s>,
        callee: &'tu Expression<'tu>,
        arguments: &'tu [&'tu Expression<'tu>],
    ) -> bool {
        if self.call_does_not_return(callee) {
            flow.exits.abnormal = true;
            return true;
        }
        let designator = Self::without_parentheses(callee);
        let E::Identifier(name) = designator.kind else {
            return false;
        };
        // `cl`'s intrinsic `__assume(0)` says the path never gets there,
        // whatever bcc made of the name, which it declares only with
        // Microsoft extensions.
        // Microsoft Learn: "__assume".
        if self.unused.cl && self.context.string_cache.at(name.name) == "__assume" {
            return arguments
                .first()
                .is_some_and(|&condition| self.known_condition(flow, condition) == Some(false));
        }
        let intrinsic = self
            .expression_info(designator)
            .binding
            .is_some_and(|binding| {
                !matches!(
                    self.bindings[binding].origin,
                    super::BindingOrigin::User
                        | super::BindingOrigin::ImplicitOrdinary
                        | super::BindingOrigin::ImplicitLibrary
                )
            });
        if !intrinsic {
            return false;
        }
        match self.context.string_cache.at(name.name) {
            | "__builtin_trap" | "__builtin_verbose_trap" | "__builtin_eh_return" => {
                flow.exits.abnormal = true;
                true
            },
            | "__builtin_assume" | "__assume" => arguments
                .first()
                .is_some_and(|&condition| self.known_condition(flow, condition) == Some(false)),
            | _ => false,
        }
    }
}
