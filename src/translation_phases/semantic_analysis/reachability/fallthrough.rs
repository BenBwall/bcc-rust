//! `-Wimplicit-fallthrough`: a `case` or `default` label that the code
//! before it can fall through into, and the `fallthrough` statement that
//! says the fall is meant. C lets control run from one label's statements
//! into the next's, so each is a warning §5.1.1.3p1 permits; C23 gives the
//! attribute and says where it may stand.
//!
//! The two compilers ask different questions. Clang asks its control-flow
//! graph which blocks lead into a label's block ([`Analyzer::clang_scan`],
//! below); GCC matches the statements its gimplifier leaves before the label
//! (`gcc_fallthrough`), and takes a comment for the attribute
//! (the lexer's `scanning/fallthrough.rs`). So they disagree about code that
//! cannot run, about a loop or a `switch` before the label, and about a
//! `fallthrough` statement inside a block.
//!
//! Clang's check (`DiagnoseSwitchLabelsFallthrough`) takes the function's
//! entry and every `case` block as reachable, and reads each block that
//! leads into a label's block other than by the `switch` itself:
//!
//! ```c
//! case 1: g();                 /* reachable, ends in `g()`: warns        */
//! case 2: g(); [[fallthrough]];/* ends in the statement: annotated       */
//! case 3: return;              /* nothing leads on: quiet                */
//! case 4: if (c) return;       /* the condition's false edge: warns      */
//! case 5: switch (c) {}        /* only the inner `switch` leads on: quiet*/
//! case 6: ;
//! }
//! ```
//!
//! A label warns if any such block is not annotated, and carries Clang's
//! two notes only if none is. A `fallthrough` statement no label's check
//! read is an error once the labels are done. The walk of `reachability`
//! supplies what is reachable ([`Facts`]), and [`Before`] says what leads
//! to a statement's start without building the graph.
//! Clang: `FallthroughMapper` and `DiagnoseSwitchLabelsFallthrough` in
//! `AnalysisBasedWarnings.cpp`; `handleFallThroughAttr` in
//! `SemaStmtAttr.cpp`.
//! C99: §6.8.4.2, pp. 134-135; PDF pp. 146-147; §5.1.1.3p1, p. 11; PDF
//! p. 23. C23: §6.7.13.6, pp. 146-147; PDF pp. 159-160.

use rustc_hash::FxBuildHasher;

use super::{
    super::{
        EditText,
        ExpressionType as E,
        NoteEdit,
        RelatedNotes,
        SemanticErrorKind,
        attributes::FallthroughForm,
        statements::slot_expression,
    },
    Analyzer,
    B,
    Flow,
    ForInitializer,
    ReachabilityState,
    ReportOrder,
    S,
};
use crate::{
    configuration::{
        CStandard,
        CompilerIdentity,
        DiagnosticGroup as G,
        RuleSet,
    },
    diagnostics::FixItPlace,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            declaration_syntax::{
                Declaration,
                InitializerType,
            },
            syntax::{
                AttributedStatement,
                BlockItem,
                Expression,
                ExpressionSlot,
                Statement,
            },
        },
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

impl<'tu, 's> Analyzer<'_, 'tu, 's> {
    /// Checks the `case` labels of the current function, when its analysis
    /// is done: Clang's reports follow the function, and GCC's wait for the
    /// end of the unit, where its middle end gives them.
    /// C99: §6.8.4.2, pp. 134-135; PDF pp. 146-147.
    pub(in crate::translation_phases::semantic_analysis) fn check_fallthrough(
        &mut self,
        lowering: bool,
    ) {
        let Some(function) = self.functions.current else {
            return;
        };
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        // The second call is the function's last: it forgets the marks.
        let marks = self.reachability.function_marks(function.id, !lowering);
        if gcc && !lowering {
            self.gcc_note_emitted_function();
        }
        if self.tainted || !(marks.annotated() || marks.switch()) {
            return;
        }
        // GCC's check comes before what it says of the function's end,
        // and Clang's after its other analyses.
        match self.context.configuration.compiler_identity() {
            | CompilerIdentity::Gcc if lowering => {
                // Without the option, only a `fallthrough` statement has
                // anything to be said about.
                let begin = Context::first_token_vector(function.syntax.source_vectors);
                let wanted = marks.annotated()
                    || self.context.pragmas_named(G::ImplicitFallthrough)
                    || self
                        .context
                        .group_severity_read_at(G::ImplicitFallthrough, begin, begin)
                        .is_some()
                    || (self.context.configuration.system_header_warnings()
                        && self
                            .context
                            .configuration
                            .diagnostic_severity(G::ImplicitFallthrough)
                            .is_some());
                if wanted {
                    self.gcc_fallthrough(function.binding, function.syntax.body, marks);
                }
            },
            | CompilerIdentity::Gcc => {},
            | identity if !lowering && identity.rules() == RuleSet::Clang && !self.unused.cl =>
                self.clang_fallthrough(marks),
            | _ => {},
        }
    }

    /// Clang's `DiagnoseSwitchLabelsFallthrough`, which runs if either
    /// warning is on where the function begins or the function has a
    /// `fallthrough` statement, and not after an error.
    fn clang_fallthrough(&mut self, marks: FunctionMarks) {
        let annotated = marks.annotated();
        let Some(function) = self.functions.current else {
            return;
        };
        let begin = Context::first_token_vector(function.syntax.source_vectors);
        let enabled = |analyzer: &mut Self, group| {
            analyzer
                .context
                .group_severity_read_at(group, begin, begin)
                .is_some()
        };
        let full = enabled(self, G::ImplicitFallthrough);
        if !(full || annotated || enabled(self, G::ImplicitFallthroughPerFunction))
            || !marks.switch()
            || self.without_clang_cfg(function.id)
            || self.uncompilable_error()
        {
            return;
        }
        // The partly annotated form is about a function with a
        // `fallthrough` statement.
        if !full && !annotated {
            return;
        }
        let scratch = self.scratch;
        let body = function.syntax.body;
        let mut flow = Flow::new(scratch);
        flow.fallthrough = Some(Facts::new(scratch));
        loop {
            flow.changed = false;
            _ = self.flow_statement(&mut flow, body, true);
            if !flow.changed {
                break;
            }
        }
        let mut scan = Scan {
            flow:                  &flow,
            reports:               ArenaVec::new_in(scratch),
            held:                  ArenaVec::new_in(scratch),
            statements:            ArenaVec::new_in(scratch),
            statement_expressions: marks.statement_expression(),
            switch_exits:          ArenaVec::new_in(scratch),
        };
        self.clang_scan(&mut scan, body, &Before::Nothing);
        let Scan {
            reports,
            statements,
            ..
        } = scan;
        let order = ReportOrder::After(
            self.context
                .file_location(Context::last_source_vector(body.source_vectors)),
        );
        self.with_report_order(order, |analyzer| {
            for report in &reports {
                analyzer.report_clang_fallthrough(report, full);
            }
            for &(_, site, _) in statements.iter().filter(|(.., read)| !read) {
                analyzer.fallthrough_error(
                    site,
                    "fallthrough annotation does not directly precede switch label",
                );
            }
        });
    }

    /// Reads each `case` label of `statement` in source order, with what
    /// leads to its start.
    fn clang_scan(
        &mut self,
        scan: &mut Scan<'_, 's>,
        statement: &'tu Statement<'tu>,
        before: &Before<'_, 'tu>,
    ) {
        match statement.kind {
            | S::Compound { items } => {
                let items = items.as_slice();
                for (index, item) in items.iter().enumerate() {
                    match *item {
                        | BlockItem::Statement(child) => {
                            let before = Before::Items {
                                items,
                                index,
                                outer: before,
                            };
                            self.clang_scan(scan, child, &before);
                        },
                        | BlockItem::Declaration(declaration) =>
                            self.clang_scan_declaration(scan, declaration),
                        | BlockItem::FunctionDefinition(_) => {},
                    }
                }
            },
            | S::Case(_, child) | S::Default(child) => {
                self.clang_label(scan, statement, child, before);
                self.clang_scan(scan, child, &Before::Case);
            },
            | S::CaseRange(range) => {
                self.clang_label(scan, statement, range.statement, before);
                self.clang_scan(scan, range.statement, &Before::Case);
            },
            | S::Label(_, child) => {
                let before = Before::Label {
                    statement,
                    outer: before,
                };
                self.clang_scan(scan, child, &before);
            },
            | S::Attributed(attributed) =>
                if self.fallthrough_statement(attributed).is_some() {
                    scan.statements.push((
                        std::ptr::from_ref(statement).addr(),
                        Context::first_token_vector(statement.source_vectors),
                        false,
                    ));
                } else {
                    self.clang_scan(scan, attributed.statement, before);
                },
            | S::If {
                condition_expression,
                then_statement,
                else_statement,
            } => {
                self.clang_scan_slot(scan, Some(condition_expression));
                let (then_from, else_from) =
                    self.clang_condition_edges(condition_expression, before);
                let then = Before::Edge {
                    arm:       then_statement,
                    statement: Some((statement, then_from)),
                };
                self.clang_scan(scan, then_statement, &then);
                if let Some(otherwise) = else_statement {
                    let edge = Before::Edge {
                        arm:       otherwise,
                        statement: Some((statement, else_from)),
                    };
                    self.clang_scan(scan, otherwise, &edge);
                }
            },
            | S::While {
                condition_expression,
                body_statement,
            } => {
                self.clang_scan_slot(scan, Some(condition_expression));
                let edge = Before::Edge {
                    arm:       body_statement,
                    statement: None,
                };
                self.clang_scan(scan, body_statement, &edge);
            },
            | S::For(for_loop) => {
                match for_loop.initializer {
                    | Some(ForInitializer::Expression(slot)) =>
                        self.clang_scan_slot(scan, Some(slot)),
                    | Some(ForInitializer::Declaration(declaration)) =>
                        self.clang_scan_declaration(scan, declaration),
                    | None => {},
                }
                self.clang_scan_slot(scan, for_loop.condition_expression);
                self.clang_scan_slot(scan, for_loop.iteration_expression);
                let edge = Before::Edge {
                    arm:       for_loop.body_statement,
                    statement: None,
                };
                self.clang_scan(scan, for_loop.body_statement, &edge);
            },
            | S::DoWhile {
                condition_expression,
                body_statement,
            } => {
                let before = Before::DoBody {
                    statement,
                    outer: before,
                };
                self.clang_scan(scan, body_statement, &before);
                self.clang_scan_slot(scan, Some(condition_expression));
            },
            | S::Expression(slot) => self.clang_scan_slot(scan, Some(slot)),
            | S::Return(value) => self.clang_scan_slot(scan, value),
            | S::Declaration(declaration) => self.clang_scan_declaration(scan, declaration),
            | S::Switch {
                condition_expression,
                body_statement,
            } => {
                self.clang_scan_slot(scan, Some(condition_expression));
                let after = clang_after(before, scan.switch_exits.last().copied().flatten());
                scan.switch_exits.push(after);
                self.clang_scan(scan, body_statement, &Before::Nothing);
                _ = scan.switch_exits.pop();
                // The label whose block holds the condition was made before
                // the body's blocks, so Clang reports it after them.
                let id = std::ptr::from_ref(statement).addr();
                while let Some(&(switch, report)) = scan.held.last()
                    && switch == id
                {
                    _ = scan.held.pop();
                    scan.reports.push(report);
                }
            },
            | S::Seh(seh) => {
                self.clang_scan(scan, seh.body, before);
                self.clang_scan(scan, seh.handler, &Before::Nothing);
            },
            | _ => {},
        }
    }

    /// Reads the labels and `fallthrough` statements of the statement
    /// expressions in the expression of `slot`: Clang's graph holds their
    /// statements where the expression is, and nothing but the walk's own
    /// edges leads to their start.
    fn clang_scan_slot(&mut self, scan: &mut Scan<'_, 's>, slot: Option<ExpressionSlot<'tu>>) {
        if scan.statement_expressions
            && let Some(e) = slot.and_then(slot_expression)
        {
            self.clang_scan_expression(scan, e);
        }
    }

    fn clang_scan_expression(&mut self, scan: &mut Scan<'_, 's>, e: &'tu Expression<'tu>) {
        let mut bodies = ArenaVec::new_in(self.scratch);
        self.statement_expressions(e, &mut bodies);
        for body in bodies {
            self.clang_scan(scan, body, &Before::Nothing);
        }
    }

    fn clang_scan_declaration(
        &mut self,
        scan: &mut Scan<'_, 's>,
        declaration: &'tu Declaration<'tu>,
    ) {
        if !scan.statement_expressions {
            return;
        }
        for init in declaration.init_declarators {
            if let Some(initializer) = init.initializer
                && let InitializerType::AssignmentExpression(e) = initializer.kind
            {
                self.clang_scan_expression(scan, e);
            }
        }
    }

    /// Clang's `checkFallThroughIntoBlock` for the label `label` of the
    /// statement `child`.
    fn clang_label(
        &mut self,
        scan: &mut Scan<'_, 's>,
        label: &'tu Statement<'tu>,
        child: &'tu Statement<'tu>,
        before: &Before<'_, 'tu>,
    ) {
        // The block before it is the empty one of a label right on it,
        // which Clang takes for good without reading further.
        if matches!(before, Before::Case | Before::Label { .. }) {
            return;
        }
        let mut arrivals = Arrivals::default();
        self.clang_arrivals(scan, before, &mut arrivals);
        if !arrivals.unannotated {
            return;
        }
        let rest = match *before {
            | Before::Items { items, index, .. } => &items[index + 1..],
            | _ => &[],
        };
        // Clang follows empty blocks from the label's, past the end of the
        // `switch` body too.
        let to_break = match first_executed(child, rest) {
            | Some(kind) => matches!(kind, S::Break | S::NamedBreak(_)),
            | None => match *before {
                | Before::Items { outer, .. } =>
                    clang_after(outer, scan.switch_exits.last().copied().flatten()),
                | _ => None,
            }
            .unwrap_or(false),
        };
        let report = Report {
            site: Context::first_token_vector(label.source_vectors),
            notes: !arrivals.annotated,
            to_break,
        };
        match led_switch(child, rest) {
            | Some(switch) => scan.held.push((std::ptr::from_ref(switch).addr(), report)),
            | None => scan.reports.push(report),
        }
    }

    /// What leads to the place `before` describes.
    fn clang_arrivals(
        &mut self,
        scan: &mut Scan<'_, 's>,
        before: &Before<'_, 'tu>,
        arrivals: &mut Arrivals,
    ) {
        match *before {
            | Before::Nothing => {},
            | Before::Items {
                items,
                index,
                outer,
            } =>
                if self.clang_items_end(scan, items, index, outer, arrivals) {
                    self.clang_arrivals(scan, outer, arrivals);
                },
            | Before::Edge { arm, statement } => {
                arrivals.unannotated |= scan.facts().started(arm);
                // The block that ends in an `if` statement's condition leads
                // into the branch by the condition's edge.
                if let Some((statement, Some(from))) = statement
                    && !scan.facts().started(statement)
                {
                    self.clang_unreached_annotation(scan, from, arrivals);
                }
            },
            | Before::DoBody { statement, outer } => {
                arrivals.unannotated |= scan
                    .flow
                    .repeating
                    .contains_key(&std::ptr::from_ref(statement).addr());
                self.clang_arrivals(scan, outer, arrivals);
            },
            | Before::Label { statement, outer } => {
                arrivals.unannotated |= scan.facts().jumped(statement);
                self.clang_arrivals(scan, outer, arrivals);
            },
            // `getLastStmt` takes the label's own statement for the last
            // one of its empty block.
            | Before::Case => arrivals.unannotated = true,
        }
    }

    /// What leaves the end of the items before `index`; whether they hold
    /// nothing Clang's graph does, so that what leads to them leads on.
    fn clang_items_end(
        &mut self,
        scan: &mut Scan<'_, 's>,
        items: &'tu [BlockItem<'tu>],
        index: usize,
        outer: &Before<'_, 'tu>,
        arrivals: &mut Arrivals,
    ) -> bool {
        for at in (0..index).rev() {
            match items[at] {
                | BlockItem::Statement(statement) => {
                    let before = Before::Items {
                        items,
                        index: at,
                        outer,
                    };
                    if !self.clang_end(scan, statement, &before, arrivals) {
                        return false;
                    }
                },
                | BlockItem::Declaration(declaration) => {
                    let id = std::ptr::from_ref(declaration).addr();
                    if scan.facts().ends.contains_key(&id) {
                        arrivals.unannotated = true;
                    } else if !scan.facts().starts.contains_key(&id) {
                        let before = Before::Items {
                            items,
                            index: at,
                            outer,
                        };
                        self.clang_unreached_annotation(scan, &before, arrivals);
                    }
                    return false;
                },
                | BlockItem::FunctionDefinition(_) => {},
            }
        }
        true
    }

    /// What leaves the end of `statement`, whose start `before` describes;
    /// whether it is nothing Clang's graph holds.
    fn clang_end(
        &mut self,
        scan: &mut Scan<'_, 's>,
        statement: &'tu Statement<'tu>,
        before: &Before<'_, 'tu>,
        arrivals: &mut Arrivals,
    ) -> bool {
        match statement.kind {
            | S::Null => return true,
            | S::Compound { items } => {
                let items = items.as_slice();
                return self.clang_items_end(scan, items, items.len(), before, arrivals);
            },
            | S::Attributed(attributed) => {
                if self.fallthrough_statement(attributed).is_some() {
                    // Reached or not, it annotates the fall.
                    arrivals.annotated = true;
                    scan.read(statement);
                    return false;
                }
                return self.clang_end(scan, attributed.statement, before, arrivals);
            },
            | S::If {
                condition_expression,
                then_statement,
                else_statement,
            } => {
                // The block before the condition leads into the branches
                // its edges reach directly.
                let (then_from, else_from) =
                    self.clang_condition_edges(condition_expression, before);
                let then_before = then_from.unwrap_or(&Before::Nothing);
                let else_before = else_from.unwrap_or(&Before::Nothing);
                self.clang_arm_end(scan, statement, then_statement, then_before, arrivals);
                match else_statement {
                    | Some(otherwise) =>
                        self.clang_arm_end(scan, statement, otherwise, else_before, arrivals),
                    | None => {
                        arrivals.unannotated |= scan.facts().leaves_false(statement);
                        // The block leads on by the condition's false edge.
                        if !scan.facts().started(statement) {
                            self.clang_unreached_annotation(scan, else_before, arrivals);
                        }
                    },
                }
            },
            | S::While { .. } | S::For(_) | S::DoWhile { .. } => {
                let facts = scan.facts();
                arrivals.unannotated |= facts.leaves_false(statement) || facts.broken(statement);
            },
            // The `switch` itself leads on only by its own edge, which
            // Clang takes for good.
            | S::Switch { body_statement, .. } => {
                _ = self.clang_end(scan, body_statement, &Before::Nothing, arrivals);
                arrivals.unannotated |= scan.facts().broken(statement);
            },
            | S::Label(_, child) => {
                let inner = Before::Label {
                    statement,
                    outer: before,
                };
                if self.clang_end(scan, child, &inner, arrivals) {
                    // Its empty block passes on what jumps to it and what
                    // comes before it.
                    arrivals.unannotated |= scan.facts().jumped(statement);
                    return true;
                }
            },
            | S::Case(_, child) | S::Default(child) =>
                if self.clang_end(scan, child, &Before::Case, arrivals) {
                    arrivals.unannotated = true;
                },
            | S::CaseRange(range) =>
                if self.clang_end(scan, range.statement, &Before::Case, arrivals) {
                    arrivals.unannotated = true;
                },
            | _ =>
                if scan.facts().ended(statement) {
                    arrivals.unannotated = true;
                } else if !scan.facts().started(statement) && self.clang_passes(statement) {
                    self.clang_unreached_annotation(scan, before, arrivals);
                },
        }
        false
    }

    /// What leaves the end of the branch `arm` of the `if` statement
    /// `statement`, whose start `before` describes: its own end, or the
    /// condition's edge when it holds nothing.
    fn clang_arm_end(
        &mut self,
        scan: &mut Scan<'_, 's>,
        statement: &'tu Statement<'tu>,
        arm: &'tu Statement<'tu>,
        before: &Before<'_, 'tu>,
        arrivals: &mut Arrivals,
    ) {
        if self.clang_end(scan, arm, &Before::Nothing, arrivals) {
            arrivals.unannotated |= scan.facts().started(arm);
            if !scan.facts().started(statement) {
                self.clang_unreached_annotation(scan, before, arrivals);
            }
        }
    }

    /// Whether control runs past `statement` in Clang's graph when it is
    /// reached: an expression statement that calls no function that does
    /// not return. A jump leaves the block for another place.
    fn clang_passes(&mut self, statement: &'tu Statement<'tu>) -> bool {
        match statement.kind {
            // One with an operator that begins blocks of its own ends
            // the block too.
            | S::Expression(slot) => slot_expression(slot)
                .is_none_or(|e| !splits_block(e) && !self.clang_never_returns(e)),
            | S::Null | S::Declaration(_) => true,
            | _ => false,
        }
    }

    /// Whether evaluating `e` always calls a function that does not
    /// return, after which Clang's graph ends the block: in an operand
    /// that is always evaluated.
    fn clang_never_returns(&mut self, e: &'tu Expression<'tu>) -> bool {
        match e.kind {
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
            } => self.clang_never_returns(expression),
            | E::Binary {
                operator: B::LogicalAnd | B::LogicalOr,
                left_expression,
                ..
            } => self.clang_never_returns(left_expression),
            | E::Binary {
                left_expression,
                right_expression,
                ..
            } =>
                self.clang_never_returns(left_expression)
                    || self.clang_never_returns(right_expression),
            | E::Conditional(conditional) =>
                self.clang_never_returns(conditional.condition_expression)
                    || (self.clang_never_returns(conditional.then_expression)
                        && self.clang_never_returns(conditional.else_expression)),
            | E::Call {
                function_expression,
                arguments,
            } =>
                self.call_does_not_return(function_expression)
                    || CLANG_BLOCK_ENDING_BUILTINS.iter().any(|name| {
                        matches!(
                            Self::without_parentheses(function_expression).kind,
                            E::Identifier(identifier)
                                if self.context.string_cache.at(identifier.name) == *name
                        )
                    })
                    || arguments
                        .as_slice()
                        .iter()
                        .any(|argument| self.clang_never_returns(argument)),
            | _ => false,
        }
    }

    /// A `fallthrough` statement in the unreachable block that ends where
    /// `before` describes, which annotates the fall though nothing runs
    /// it: Clang reads such a block's statements last first and takes the
    /// first `fallthrough` statement among them, wherever it stands
    /// (`checkFallThroughIntoBlock`). The block is the straight-line code
    /// before that place, through the blocks around it.
    fn clang_unreached_annotation(
        &mut self,
        scan: &mut Scan<'_, 's>,
        before: &Before<'_, 'tu>,
        arrivals: &mut Arrivals,
    ) {
        let mut before = before;
        while let Before::Items {
            items,
            index,
            outer,
        } = *before
        {
            if self.clang_unreached_in(scan, &items[..index], arrivals) != Unreached::Through {
                return;
            }
            before = outer;
        }
    }

    /// Whether the block that ends in the evaluation of the condition in
    /// `slot`, whose start `before` describes, leads straight into the
    /// `then` branch and into what the false edge reaches: both when
    /// nothing in the condition begins a block, and otherwise where its
    /// first operand's edge leaves the whole condition, true out of a chain
    /// of `||` and false out of a chain of `&&`; never by an edge a known
    /// truth removes (`tryEvaluateBool`). `before` for each that it does.
    fn clang_condition_edges<'a>(
        &mut self,
        slot: ExpressionSlot<'tu>,
        before: &'a Before<'a, 'tu>,
    ) -> (Option<&'a Before<'a, 'tu>>, Option<&'a Before<'a, 'tu>>) {
        let Some(e) = slot_expression(slot) else {
            return (None, None);
        };
        let (mut any_and, mut any_or) = (false, false);
        let mut first = e;
        if splits_block(e) {
            loop {
                match first.kind {
                    | E::Parenthesized { expression } => first = expression,
                    | E::Binary {
                        operator: B::LogicalAnd,
                        left_expression,
                        ..
                    } => (any_and, first) = (true, left_expression),
                    | E::Binary {
                        operator: B::LogicalOr,
                        left_expression,
                        ..
                    } => (any_or, first) = (true, left_expression),
                    | _ => break,
                }
            }
            if splits_block(first) {
                return (None, None);
            }
        }
        let mut known = ArenaMap::with_hasher_in(FxBuildHasher, self.scratch);
        let truth = self.known_condition_in(&mut known, first);
        (
            (!any_and && truth != Some(false)).then_some(before),
            (!any_or && truth != Some(true)).then_some(before),
        )
    }

    /// [`Self::clang_unreached_annotation`] over `items`, last first.
    fn clang_unreached_in(
        &mut self,
        scan: &mut Scan<'_, 's>,
        items: &'tu [BlockItem<'tu>],
        arrivals: &mut Arrivals,
    ) -> Unreached {
        for item in items.iter().rev() {
            let BlockItem::Statement(statement) = *item else {
                continue;
            };
            match self.clang_unreached_statement(scan, statement, arrivals) {
                | Unreached::Through => {},
                | end => return end,
            }
        }
        Unreached::Through
    }

    /// [`Self::clang_unreached_in`] for one statement.
    fn clang_unreached_statement(
        &mut self,
        scan: &mut Scan<'_, 's>,
        statement: &'tu Statement<'tu>,
        arrivals: &mut Arrivals,
    ) -> Unreached {
        match statement.kind {
            | S::Attributed(attributed) if self.fallthrough_statement(attributed).is_some() => {
                if scan.facts().started(statement) {
                    return Unreached::Ended;
                }
                arrivals.annotated = true;
                scan.read(statement);
                Unreached::Found
            },
            | S::Null | S::Attributed(_) => Unreached::Through,
            | S::Expression(_) =>
                if self.clang_passes(statement) {
                    Unreached::Through
                } else {
                    Unreached::Ended
                },
            | S::Compound { items } => self.clang_unreached_in(scan, items.as_slice(), arrivals),
            // A label begins a block: the block is what follows it, as
            // after `case 0: { f(); [[fallthrough]]; }` with `f` one that
            // does not return.
            | S::Case(_, child) | S::Default(child) | S::Label(_, child) =>
                match self.clang_unreached_statement(scan, child, arrivals) {
                    | Unreached::Through => Unreached::Ended,
                    | end => end,
                },
            | S::CaseRange(range) =>
                match self.clang_unreached_statement(scan, range.statement, arrivals) {
                    | Unreached::Through => Unreached::Ended,
                    | end => end,
                },
            | _ => Unreached::Ended,
        }
    }

    fn report_clang_fallthrough(&mut self, report: &Report, full: bool) {
        let (group, text) = if full {
            (
                G::ImplicitFallthrough,
                "unannotated fall-through between switch labels",
            )
        } else {
            (
                G::ImplicitFallthroughPerFunction,
                "unannotated fall-through between switch labels in partly-annotated function",
            )
        };
        let site = report.site;
        let mut related = RelatedNotes::default();
        // Clang suggests nothing inside a macro's expansion.
        if report.notes && !self.context.produced_by_macro_expansion(site) {
            let mut next = 0;
            let mut note = |analyzer: &mut Self, words: &str, text| {
                related.notes[next] = Some((site, analyzer.context.string_cache.intern(words)));
                related.edits[next] = Some(NoteEdit {
                    note: u8::try_from(next).unwrap_or(0),
                    place: FixItPlace::Before(site),
                    text,
                });
                next += 1;
            };
            // A label whose statements only leave the `switch` needs no
            // annotation.
            if !report.to_break {
                if self.context.configuration.standard() as u8 >= CStandard::C23 as u8 {
                    note(
                        self,
                        "insert '[[fallthrough]];' to silence this warning",
                        EditText::FallthroughStandardAttribute,
                    );
                } else {
                    note(
                        self,
                        "insert '__attribute__((fallthrough));' to silence this warning",
                        EditText::FallthroughAttribute,
                    );
                }
            }
            note(
                self,
                "insert 'break;' to avoid fall-through",
                EditText::Break,
            );
        }
        let name = self.context.string_cache.intern(text);
        self.with_related_notes(related, |analyzer| {
            analyzer.group_diagnostic(
                group,
                SemanticErrorKind::Fallthrough(group),
                site,
                Some(name),
                None,
            );
        });
    }

    /// Where the `fallthrough` attribute of an attributed null statement
    /// is, which makes it the statement both compilers know: GNU's
    /// attribute, C23's, and the `gnu::` form of it.
    /// C23: §6.7.13.6p1, p. 146; PDF p. 159.
    pub(in crate::translation_phases::semantic_analysis) fn fallthrough_statement(
        &self,
        attributed: &AttributedStatement<'tu>,
    ) -> Option<SourceVectors> {
        self.fallthrough_statement_form(attributed)
            .map(|form| form.site)
    }

    /// [`Self::fallthrough_statement`] with how the attribute is written.
    pub(in crate::translation_phases::semantic_analysis) fn fallthrough_statement_form(
        &self,
        attributed: &AttributedStatement<'tu>,
    ) -> Option<FallthroughForm> {
        if self.fallthrough_ignored(attributed) {
            return None;
        }
        let mut specifier = attributed;
        loop {
            if let Some(form) =
                super::super::attributes::fallthrough_form(specifier.attributes, self.context)
            {
                return matches!(empty_under_attributes(attributed).kind, S::Null).then_some(form);
            }
            let S::Attributed(inner) = specifier.statement.kind else {
                return None;
            };
            specifier = inner;
        }
    }

    /// Whether the attribute of `attributed` stands where the compiler
    /// does not read it as a statement's
    /// ([`Self::note_fallthrough_positions`]).
    fn fallthrough_ignored(&self, attributed: &AttributedStatement<'tu>) -> bool {
        !self.reachability.ignored_fallthroughs.is_empty()
            && self
                .reachability
                .ignored_fallthroughs
                .contains(&std::ptr::from_ref(attributed).addr())
    }

    /// Notes the places of `statement` where a `fallthrough` attribute is
    /// no statement's. After a user's label, GNU's spelling is the
    /// label's: GCC ignores it there with a warning and Clang rejects it
    /// on what it takes for a declaration. As the body of an `if` or a
    /// loop, GCC's parser ignores `[[fallthrough]];` with a warning: it
    /// reads the standard spelling only before a block item.
    /// GCC: `c_parser_label` and `c_parser_statement_after_labels` in
    /// `c-parser.cc`; Clang: `Parser::ParseLabeledStatement`.
    /// C23: §6.7.13.6p1, p. 146; PDF p. 159.
    pub(in crate::translation_phases::semantic_analysis) fn note_fallthrough_positions(
        &mut self,
        statement: &'tu Statement<'tu>,
    ) {
        match statement.kind {
            | S::Label(_, child) => self.note_fallthrough_at(child, true),
            | S::If {
                then_statement,
                else_statement,
                ..
            } => {
                self.note_fallthrough_at(then_statement, false);
                if let Some(otherwise) = else_statement {
                    self.note_fallthrough_at(otherwise, false);
                }
            },
            | S::While { body_statement, .. } | S::DoWhile { body_statement, .. } =>
                self.note_fallthrough_at(body_statement, false),
            | S::For(for_loop) => self.note_fallthrough_at(for_loop.body_statement, false),
            | _ => {},
        }
    }

    /// [`Self::note_fallthrough_positions`] for `child`, which follows a
    /// user's label if `label` and is a body otherwise.
    fn note_fallthrough_at(&mut self, child: &'tu Statement<'tu>, label: bool) {
        let S::Attributed(attributed) = child.kind else {
            return;
        };
        let Some(form) =
            super::super::attributes::fallthrough_form(attributed.attributes, self.context)
        else {
            return;
        };
        let identity = self.context.configuration.compiler_identity();
        let gcc = identity == CompilerIdentity::Gcc;
        let clang = identity.rules() == RuleSet::Clang && !self.unused.cl;
        if label && !form.standard && (gcc || clang) {
            self.reachability
                .ignored_fallthroughs
                .push(std::ptr::from_ref(attributed).addr());
            if gcc {
                self.gcc_fallthrough_attribute_warning(
                    form.site,
                    true,
                    "'fallthrough' attribute ignored",
                );
            } else {
                self.fallthrough_error(form.site, Self::clang_fallthrough_on_declaration(form));
            }
        } else if !label
            && gcc
            && form.standard
            && matches!(empty_under_attributes(attributed).kind, S::Null)
        {
            self.reachability
                .ignored_fallthroughs
                .push(std::ptr::from_ref(attributed).addr());
            self.gcc_fallthrough_attribute_warning(
                Context::last_source_vector(child.source_vectors),
                false,
                "'fallthrough' attribute ignored",
            );
        }
    }

    /// Clang's words for the `fallthrough` attribute on a declaration,
    /// which name it as it is written.
    const fn clang_fallthrough_on_declaration(form: FallthroughForm) -> &'static str {
        if form.underscored {
            "'__fallthrough__' attribute cannot be applied to a declaration"
        } else {
            "'fallthrough' attribute cannot be applied to a declaration"
        }
    }

    /// Records a `switch` statement of the current function.
    pub(in crate::translation_phases::semantic_analysis) fn note_switch_statement(&mut self) {
        if let Some(function) = self.functions.current {
            self.reachability
                .mark_function(function.id, FunctionMarks::SWITCH);
        }
    }

    /// Records a statement expression of the current function, whose
    /// labels and `fallthrough` statements the checks read where the
    /// expression is.
    pub(in crate::translation_phases::semantic_analysis) fn note_statement_expression(&mut self) {
        if let Some(function) = self.functions.current {
            self.reachability
                .mark_function(function.id, FunctionMarks::STATEMENT_EXPRESSION);
        }
    }

    /// The bodies of the statement expressions in `e` that are no part of
    /// another one's, in the order written: `e` itself, if it is one.
    /// GNU extension: GCC manual, "Statements and Declarations in
    /// Expressions".
    pub(super) fn statement_expressions(
        &self,
        e: &'tu Expression<'tu>,
        bodies: &mut ArenaVec<'s, &'tu Statement<'tu>>,
    ) {
        let mut work = ArenaVec::new_in(self.scratch);
        work.push(e);
        while let Some(e) = work.pop() {
            // The operand written first is taken first.
            match e.kind {
                | E::StatementExpression(body) => bodies.push(body),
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
                } => work.push(expression),
                | E::Binary {
                    left_expression,
                    right_expression,
                    ..
                } => {
                    work.push(right_expression);
                    work.push(left_expression);
                },
                | E::Conditional(conditional) | E::OmittedConditional(conditional) => {
                    work.push(conditional.else_expression);
                    if matches!(e.kind, E::Conditional(_)) {
                        work.push(conditional.then_expression);
                    }
                    work.push(conditional.condition_expression);
                },
                | E::Call {
                    function_expression,
                    arguments,
                } => {
                    for argument in arguments.as_slice().iter().rev() {
                        work.push(argument);
                    }
                    work.push(function_expression);
                },
                | E::CompoundLiteral { initializer, .. } =>
                    if let InitializerType::AssignmentExpression(value) = initializer.kind {
                        work.push(value);
                    },
                | _ => {},
            }
        }
    }

    /// Checks an attributed statement that has the `fallthrough` attribute,
    /// and records the statement it makes. Clang rejects one outside any
    /// `switch`, one on a statement that is not empty, and one with
    /// arguments; GCC's GNU spelling takes arguments with a warning.
    /// Clang: `handleFallThroughAttr` in `SemaStmtAttr.cpp` and
    /// `Sema::checkCommonAttributeFeatures`; GCC:
    /// `c_parser_statement_after_labels` and `attribute_fallthrough_p` in
    /// `c-parser.cc`. C23: §6.7.13.6p1, p. 146; PDF p. 159.
    pub(in crate::translation_phases::semantic_analysis) fn check_fallthrough_attribute(
        &mut self,
        attributed: &AttributedStatement<'tu>,
    ) {
        let Some(form) =
            super::super::attributes::fallthrough_form(attributed.attributes, self.context)
        else {
            return;
        };
        if self.fallthrough_ignored(attributed) {
            return;
        }
        let site = form.site;
        let statement = empty_under_attributes(attributed);
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang
            && !self.unused.cl;
        if clang && form.list && (form.arguments || form.standard) {
            self.fallthrough_error(form.start, Self::clang_fallthrough_arguments(form));
            return;
        }
        if !matches!(statement.kind, S::Null) {
            if clang {
                // Before a label Clang takes the `;` for forgotten.
                let text = if matches!(
                    statement.kind,
                    S::Case(..) | S::CaseRange(_) | S::Default(_)
                ) {
                    "'fallthrough' attribute is only allowed on empty statements"
                } else {
                    "'fallthrough' attribute only applies to empty statements"
                };
                self.fallthrough_error(site, text);
            }
            return;
        }
        if clang && self.statements.switch.is_none() {
            self.fallthrough_error(site, "fallthrough annotation is outside switch statement");
            return;
        }
        if form.arguments
            && !form.standard
            && self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
        {
            self.gcc_fallthrough_attribute_warning(
                site,
                true,
                "'fallthrough' attribute specified with a parameter",
            );
        }
        if let Some(function) = self.functions.current {
            self.reachability
                .mark_function(function.id, FunctionMarks::ANNOTATED);
        }
    }

    /// Clang's words for a `fallthrough` attribute with an argument list.
    const fn clang_fallthrough_arguments(form: FallthroughForm) -> &'static str {
        if !form.standard {
            "'fallthrough' attribute takes no arguments"
        } else if form.scoped {
            "'gnu::fallthrough' attribute takes no arguments"
        } else {
            "attribute 'fallthrough' cannot have an argument list"
        }
    }

    /// Checks the `fallthrough` attribute `form` on a declaration, which
    /// Clang rejects and GCC ignores with a warning.
    /// Clang: `Sema::ProcessDeclAttribute`; GCC:
    /// `c_parser_declaration_or_fndef`. C23: §6.7.13.6p1, p. 146; PDF p. 159.
    pub(in crate::translation_phases::semantic_analysis) fn check_fallthrough_on_declaration(
        &mut self,
        form: FallthroughForm,
    ) {
        match self.context.configuration.compiler_identity() {
            | CompilerIdentity::Gcc => self.gcc_fallthrough_attribute_warning(
                form.site,
                true,
                "'fallthrough' attribute ignored",
            ),
            | identity if identity.rules() == RuleSet::Clang && !self.unused.cl =>
                if form.list && (form.arguments || form.standard) {
                    self.fallthrough_error(form.start, Self::clang_fallthrough_arguments(form));
                } else {
                    self.fallthrough_error(form.site, Self::clang_fallthrough_on_declaration(form));
                },
            | _ => {},
        }
    }

    /// GCC's `-Wattributes` warning `text` about the `fallthrough`
    /// attribute at `site`, which GCC places at the start of the line if
    /// `line`: its parser warns there with no location of its own.
    fn gcc_fallthrough_attribute_warning(&mut self, site: SourceVectors, line: bool, text: &str) {
        let name = self.context.string_cache.intern(text);
        let at = if line {
            self.context.first_token_on_line(site)
        } else {
            site
        };
        self.group_diagnostic_read_at(
            G::GccAttributes,
            SemanticErrorKind::Fallthrough(G::GccAttributes),
            at,
            Some(name),
            None,
            site,
        );
    }

    pub(super) fn fallthrough_error(&mut self, site: SourceVectors, text: &str) {
        let name = self.context.string_cache.intern(text);
        self.error(
            SemanticErrorKind::FallthroughPlacement,
            site,
            Some(name),
            None,
        );
    }
}

impl ReachabilityState<'_> {
    /// Notes `mark` of the function `id`. Only the functions being
    /// analyzed are kept, innermost last, so the usual case reads one
    /// entry.
    fn mark_function(&mut self, id: usize, mark: u8) {
        let marks = match self.fallthrough_marks.last_mut() {
            | Some(last) if last.0 == id => &mut last.1,
            | _ => match self.fallthrough_marks.iter().rposition(|mark| mark.0 == id) {
                | Some(at) => &mut self.fallthrough_marks[at].1,
                | None => {
                    self.fallthrough_marks.push((id, FunctionMarks(0)));
                    let last = self.fallthrough_marks.len() - 1;
                    &mut self.fallthrough_marks[last].1
                },
            },
        };
        marks.0 |= mark;
    }

    /// What was noted of the function `id`, which is forgotten if `take`.
    fn function_marks(&mut self, id: usize, take: bool) -> FunctionMarks {
        match self.fallthrough_marks.iter().rposition(|mark| mark.0 == id) {
            | Some(at) if take => self.fallthrough_marks.remove(at).1,
            | Some(at) => self.fallthrough_marks[at].1,
            | None => FunctionMarks(0),
        }
    }
}

/// What a function being analyzed holds that the checks ask about.
#[derive(Clone, Copy)]
pub(super) struct FunctionMarks(u8);

impl FunctionMarks {
    /// A `fallthrough` statement.
    const ANNOTATED: u8 = 2;
    /// A statement expression, whose statements an expression holds.
    const STATEMENT_EXPRESSION: u8 = 4;
    /// A `switch` statement, which a `case` label can be fallen into in.
    const SWITCH: u8 = 1;

    const fn switch(self) -> bool {
        self.0 & Self::SWITCH != 0
    }

    const fn annotated(self) -> bool {
        self.0 & Self::ANNOTATED != 0
    }

    pub(super) const fn statement_expression(self) -> bool {
        self.0 & Self::STATEMENT_EXPRESSION != 0
    }
}

/// Whether evaluating `e` takes more than one block of Clang's graph:
/// `&&`, `||` and `?:` begin blocks of their own, and so does a statement
/// expression whose statements do; one of straight-line code adds them to
/// the block it is in (`CFGBuilder::VisitStmtExpr`).
fn splits_block(e: &Expression<'_>) -> bool {
    match e.kind {
        | E::Binary {
            operator: B::LogicalAnd | B::LogicalOr,
            ..
        }
        | E::Conditional(_)
        | E::OmittedConditional(_) => true,
        | E::StatementExpression(body) => statement_splits_block(body),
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
        } => splits_block(expression),
        | E::Binary {
            left_expression,
            right_expression,
            ..
        } => splits_block(left_expression) || splits_block(right_expression),
        | E::Call {
            function_expression,
            arguments,
        } =>
            splits_block(function_expression)
                || arguments.iter().any(|argument| splits_block(argument)),
        | _ => false,
    }
}

/// [`splits_block`] of the statements of a statement expression: any but
/// expression statements, declarations and blocks of those begins a block.
fn statement_splits_block(statement: &Statement<'_>) -> bool {
    match statement.kind {
        | S::Null => false,
        | S::Expression(slot) => slot_expression(slot).is_some_and(splits_block),
        | S::Compound { items } => items.iter().any(|item| match *item {
            | BlockItem::Statement(child) => statement_splits_block(child),
            | BlockItem::Declaration(declaration) =>
                declaration.init_declarators.iter().any(|init| {
                    init.initializer.is_some_and(|initializer| {
                        matches!(initializer.kind, InitializerType::AssignmentExpression(e) if splits_block(e))
                    })
                }),
            | BlockItem::FunctionDefinition(_) => false,
        }),
        | _ => true,
    }
}

/// The builtins whose call ends a block in Clang's graph though no
/// declaration says they do not return.
const CLANG_BLOCK_ENDING_BUILTINS: [&str; 2] = ["__builtin_trap", "__builtin_verbose_trap"];

/// The statement the attribute lists of `attributed` are on: each list
/// is an attributed statement around the next.
fn empty_under_attributes<'tu>(attributed: &AttributedStatement<'tu>) -> &'tu Statement<'tu> {
    let mut statement = attributed.statement;
    while let S::Attributed(inner) = statement.kind {
        statement = inner.statement;
    }
    statement
}

/// The statement Clang's graph meets first after a label on `child`, whose
/// compound holds `rest` after it: through labels, null statements, the
/// blocks around them and the start of a `do` statement.
fn first_executed<'tu>(child: &'tu Statement<'tu>, rest: &'tu [BlockItem<'tu>]) -> Option<S<'tu>> {
    fn within<'tu>(statement: &'tu Statement<'tu>) -> Option<S<'tu>> {
        match statement.kind {
            | S::Null => None,
            | S::Case(_, child) | S::Default(child) | S::Label(_, child) => within(child),
            | S::CaseRange(range) => within(range.statement),
            // A `do` statement's body begins in the label's own block; one
            // that holds nothing leaves the condition, which is the
            // statement's.
            | S::DoWhile { body_statement, .. } => within(body_statement).or(Some(statement.kind)),
            | S::Compound { items } => items.iter().find_map(|item| match *item {
                | BlockItem::Statement(statement) => within(statement),
                | BlockItem::Declaration(declaration) => Some(S::Declaration(declaration)),
                | BlockItem::FunctionDefinition(_) => None,
            }),
            | kind => Some(kind),
        }
    }
    within(child).or_else(|| first_executed_in(rest))
}

/// [`first_executed`] of the items `items`.
fn first_executed_in<'tu>(items: &'tu [BlockItem<'tu>]) -> Option<S<'tu>> {
    items.iter().find_map(|item| match *item {
        | BlockItem::Statement(statement) => first_executed(statement, &[]),
        | BlockItem::Declaration(declaration) => Some(S::Declaration(declaration)),
        | BlockItem::FunctionDefinition(_) => None,
    })
}

/// Whether the first statement Clang's graph runs after the statement whose
/// start `before` describes, through blocks that hold nothing, is a
/// `break`: what follows it in the blocks around it, and `at_end` (what
/// follows the `switch`) after the last item of a `switch` body. `None`
/// when the code after it is no straight-line code this can follow.
fn clang_after(before: &Before<'_, '_>, at_end: Option<bool>) -> Option<bool> {
    let mut before = before;
    loop {
        match *before {
            | Before::Items {
                items,
                index,
                outer,
            } => {
                if let Some(kind) = first_executed_in(&items[index + 1..]) {
                    return Some(matches!(kind, S::Break | S::NamedBreak(_)));
                }
                before = outer;
            },
            | Before::Label { outer, .. } => before = outer,
            | Before::Nothing => return at_end,
            | Before::Edge { .. } | Before::DoBody { .. } | Before::Case => return None,
        }
    }
}

/// The `switch` statement whose condition Clang's graph puts in the block
/// of a label on `child`: the one straight-line code leads to from the
/// label. `CFGBuilder::VisitSwitchStmt` makes that block before the blocks
/// of the body.
fn led_switch<'tu>(
    child: &'tu Statement<'tu>,
    rest: &'tu [BlockItem<'tu>],
) -> Option<&'tu Statement<'tu>> {
    /// A `switch`, or whether the statement is straight-line code.
    fn within<'tu>(statement: &'tu Statement<'tu>) -> Result<bool, &'tu Statement<'tu>> {
        match statement.kind {
            | S::Switch { .. } => Err(statement),
            | S::Expression(slot) => Ok(slot_expression(slot).is_none_or(|e| !splits_block(e))),
            | S::Null | S::Declaration(_) => Ok(true),
            | S::Compound { items } => {
                for item in items {
                    match *item {
                        | BlockItem::Statement(statement) =>
                            if !within(statement)? {
                                return Ok(false);
                            },
                        | BlockItem::Declaration(_) | BlockItem::FunctionDefinition(_) => {},
                    }
                }
                Ok(true)
            },
            | _ => Ok(false),
        }
    }
    match within(child) {
        | Err(switch) => return Some(switch),
        | Ok(false) => return None,
        | Ok(true) => {},
    }
    for item in rest {
        if let BlockItem::Statement(statement) = *item {
            match within(statement) {
                | Err(switch) => return Some(switch),
                | Ok(false) => return None,
                | Ok(true) => {},
            }
        }
    }
    None
}

/// What the walk records for Clang's check, by the identity of a statement
/// or of a declaration in a block. Each only grows from pass to pass.
pub(super) struct Facts<'s> {
    /// Those whose start is reachable.
    starts: ArenaMap<'s, usize, ()>,
    /// Those whose end is.
    ends:   ArenaMap<'s, usize, ()>,
    /// The selection and iteration statements whose condition can be false
    /// where it is reached.
    falses: ArenaMap<'s, usize, ()>,
    /// The loops and switches a reachable `break` leaves.
    breaks: ArenaMap<'s, usize, ()>,
    /// The labeled statements a reachable jump names.
    jumps:  ArenaMap<'s, usize, ()>,
}

impl<'s> Facts<'s> {
    fn new(scratch: &'s Bump) -> Self {
        let map = || ArenaMap::with_hasher_in(FxBuildHasher, scratch);
        Self {
            starts: map(),
            ends:   map(),
            falses: map(),
            breaks: map(),
            jumps:  map(),
        }
    }

    pub(super) fn note_visit(&mut self, id: usize, live: bool, end: bool) {
        if live {
            _ = self.starts.insert(id, ());
        }
        if end {
            _ = self.ends.insert(id, ());
        }
    }

    pub(super) fn note_exits(&mut self, statement: &Statement<'_>, no: bool, breaks: bool) {
        let id = std::ptr::from_ref(statement).addr();
        if no {
            _ = self.falses.insert(id, ());
        }
        if breaks {
            _ = self.breaks.insert(id, ());
        }
    }

    pub(super) fn note_jumped(&mut self, statement: &Statement<'_>) {
        _ = self.jumps.insert(std::ptr::from_ref(statement).addr(), ());
    }

    fn started(&self, statement: &Statement<'_>) -> bool {
        self.starts
            .contains_key(&std::ptr::from_ref(statement).addr())
    }

    fn ended(&self, statement: &Statement<'_>) -> bool {
        self.ends
            .contains_key(&std::ptr::from_ref(statement).addr())
    }

    fn leaves_false(&self, statement: &Statement<'_>) -> bool {
        self.falses
            .contains_key(&std::ptr::from_ref(statement).addr())
    }

    fn broken(&self, statement: &Statement<'_>) -> bool {
        self.breaks
            .contains_key(&std::ptr::from_ref(statement).addr())
    }

    fn jumped(&self, statement: &Statement<'_>) -> bool {
        self.jumps
            .contains_key(&std::ptr::from_ref(statement).addr())
    }
}

/// What leads to a statement's start in Clang's graph.
#[derive(Clone, Copy)]
enum Before<'a, 'tu> {
    /// Nothing but what the walk follows: the start of a function, or of
    /// the body of a `switch`, which only its own edges enter.
    Nothing,
    /// The items before `index` of a compound statement whose start is
    /// `outer`.
    Items {
        items: &'tu [BlockItem<'tu>],
        index: usize,
        outer: &'a Self,
    },
    /// The edge of a condition into the branch or loop body `arm` it
    /// guards; for an `if` statement, the statement and, when the block
    /// that ends in its condition leads into `arm` itself, what leads to
    /// the statement's start.
    Edge {
        arm:       &'tu Statement<'tu>,
        statement: Option<(&'tu Statement<'tu>, Option<&'a Self>)>,
    },
    /// The start of the `do` statement `statement` and its back edge.
    DoBody {
        statement: &'tu Statement<'tu>,
        outer:     &'a Self,
    },
    /// The empty block of the label of `statement`.
    Label {
        statement: &'tu Statement<'tu>,
        outer:     &'a Self,
    },
    /// The empty block of a `case` or `default` label.
    Case,
}

/// What reading an unreachable block for a `fallthrough` statement met.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unreached {
    /// The statement.
    Found,
    /// The start of the block: another statement's end, or a jump.
    Ended,
    /// Nothing but straight-line code: the block goes on before it.
    Through,
}

/// How control comes to a label other than by its `switch`.
#[derive(Clone, Copy, Default)]
struct Arrivals {
    /// A reachable block that does not end in a `fallthrough` statement.
    unannotated: bool,
    /// A block that does.
    annotated:   bool,
}

/// One label to warn about.
#[derive(Clone, Copy)]
struct Report {
    /// The label's keyword.
    site:     SourceVectors,
    /// Whether Clang suggests its edits: no block is annotated.
    notes:    bool,
    /// The label's statements begin with a `break`.
    to_break: bool,
}

/// The state of [`Analyzer::clang_scan`].
struct Scan<'f, 's> {
    flow:                  &'f Flow<'s>,
    /// The labels to warn about, in Clang's order.
    reports:               ArenaVec<'s, Report>,
    /// Those that wait for the end of a `switch`, by its identity.
    held:                  ArenaVec<'s, (usize, Report)>,
    /// Each `fallthrough` statement in source order: its identity, where
    /// it begins, and whether a label's check read it.
    statements:            ArenaVec<'s, (usize, SourceVectors, bool)>,
    /// Whether the function has a statement expression to look for.
    statement_expressions: bool,
    /// For each `switch` being read, innermost last, whether the code
    /// after it begins with a `break`, when that is known.
    switch_exits:          ArenaVec<'s, Option<bool>>,
}

impl<'s> Scan<'_, 's> {
    fn facts(&self) -> &Facts<'s> {
        self.flow
            .fallthrough
            .as_ref()
            .expect("the walk for this check records its facts")
    }

    /// A label's check read the `fallthrough` statement `statement`.
    fn read(&mut self, statement: &Statement<'_>) {
        let id = std::ptr::from_ref(statement).addr();
        if let Some(entry) = self.statements.iter_mut().rev().find(|entry| entry.0 == id) {
            entry.2 = true;
        }
    }
}
