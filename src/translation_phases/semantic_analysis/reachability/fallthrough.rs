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
//! (`fallthrough_comments`). So they disagree about code that cannot run,
//! about a loop or a `switch` before the label, and about a `fallthrough`
//! statement inside a block.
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
        Linkage,
        NoteEdit,
        RelatedNotes,
        SemanticErrorKind,
    },
    Analyzer,
    Flow,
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
        parsing::syntax::{
            AttributedStatement,
            BlockItem,
            Statement,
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
        let annotated = self.reachability.fallthroughs.contains(&function.id);
        if self.tainted || !(annotated || self.reachability.switches.contains(&function.id)) {
            return;
        }
        // GCC's check comes before what it says of the function's end,
        // and Clang's after its other analyses. GCC lowers an `inline`
        // function only if something calls it, which bcc takes for never.
        match self.context.configuration.compiler_identity() {
            | CompilerIdentity::Gcc if lowering => {
                let unlowered = function.binding.is_some_and(|binding| {
                    (self.bindings[binding].linkage == Linkage::Internal
                        && self.inline_declared(binding))
                        || self.is_inline_definition(binding)
                });
                // Without the option, only a `fallthrough` statement has
                // anything to be said about.
                let begin = Context::first_token_vector(function.syntax.source_vectors);
                let wanted = annotated
                    || self.context.has_diagnostic_pragmas()
                    || self
                        .context
                        .group_severity_read_at(G::ImplicitFallthrough, begin, begin)
                        .is_some();
                if wanted && !unlowered {
                    self.gcc_fallthrough(function.syntax.body);
                }
            },
            | CompilerIdentity::Gcc => {},
            | identity if !lowering && identity.rules() == RuleSet::Clang && !self.unused.cl =>
                self.clang_fallthrough(annotated),
            | _ => {},
        }
    }

    /// Clang's `DiagnoseSwitchLabelsFallthrough`, which runs if either
    /// warning is on where the function begins or the function has a
    /// `fallthrough` statement, and not after an error.
    fn clang_fallthrough(&mut self, annotated: bool) {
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
            || !self.reachability.switches.contains(&function.id)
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
            flow:       &flow,
            reports:    ArenaVec::new_in(scratch),
            held:       ArenaVec::new_in(scratch),
            statements: ArenaVec::new_in(scratch),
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
        &self,
        scan: &mut Scan<'_, 's>,
        statement: &'tu Statement<'tu>,
        before: &Before<'_, 'tu>,
    ) {
        match statement.kind {
            | S::Compound { items } => {
                let items = items.as_slice();
                for (index, item) in items.iter().enumerate() {
                    if let BlockItem::Statement(child) = *item {
                        let before = Before::Items {
                            items,
                            index,
                            outer: before,
                        };
                        self.clang_scan(scan, child, &before);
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
                then_statement,
                else_statement,
                ..
            } => {
                self.clang_scan(scan, then_statement, &Before::Edge(then_statement));
                if let Some(otherwise) = else_statement {
                    self.clang_scan(scan, otherwise, &Before::Edge(otherwise));
                }
            },
            | S::While { body_statement, .. } =>
                self.clang_scan(scan, body_statement, &Before::Edge(body_statement)),
            | S::For(for_loop) => self.clang_scan(
                scan,
                for_loop.body_statement,
                &Before::Edge(for_loop.body_statement),
            ),
            | S::DoWhile { body_statement, .. } => {
                let before = Before::DoBody {
                    statement,
                    outer: before,
                };
                self.clang_scan(scan, body_statement, &before);
            },
            | S::Switch { body_statement, .. } => {
                self.clang_scan(scan, body_statement, &Before::Nothing);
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

    /// Clang's `checkFallThroughIntoBlock` for the label `label` of the
    /// statement `child`.
    fn clang_label(
        &self,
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
        let report = Report {
            site:     Context::first_token_vector(label.source_vectors),
            notes:    !arrivals.annotated,
            to_break: matches!(first_executed(child, rest), Some(S::Break)),
        };
        match led_switch(child, rest) {
            | Some(switch) => scan.held.push((std::ptr::from_ref(switch).addr(), report)),
            | None => scan.reports.push(report),
        }
    }

    /// What leads to the place `before` describes.
    fn clang_arrivals(
        &self,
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
            | Before::Edge(arm) => arrivals.unannotated |= scan.facts().started(arm),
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
        &self,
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
                    } else {
                        self.clang_unreached_annotation(scan, items, at, arrivals);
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
        &self,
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
                then_statement,
                else_statement,
                ..
            } => {
                self.clang_arm_end(scan, then_statement, arrivals);
                match else_statement {
                    | Some(otherwise) => self.clang_arm_end(scan, otherwise, arrivals),
                    | None => arrivals.unannotated |= scan.facts().leaves_false(statement),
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
                } else if let Before::Items { items, index, .. } = *before {
                    self.clang_unreached_annotation(scan, items, index, arrivals);
                },
        }
        false
    }

    /// What leaves the end of an `if` statement's branch `arm`: its own
    /// end, or the condition's edge when it holds nothing.
    fn clang_arm_end(
        &self,
        scan: &mut Scan<'_, 's>,
        arm: &'tu Statement<'tu>,
        arrivals: &mut Arrivals,
    ) {
        if self.clang_end(scan, arm, &Before::Nothing, arrivals) {
            arrivals.unannotated |= scan.facts().started(arm);
        }
    }

    /// A `fallthrough` statement in the unreachable block that ends at the
    /// item `index`, which annotates the fall though nothing runs it.
    fn clang_unreached_annotation(
        &self,
        scan: &mut Scan<'_, 's>,
        items: &'tu [BlockItem<'tu>],
        index: usize,
        arrivals: &mut Arrivals,
    ) {
        for at in (0..=index).rev() {
            let BlockItem::Statement(statement) = items[at] else {
                continue;
            };
            match statement.kind {
                | S::Attributed(attributed)
                    if self.fallthrough_statement(attributed).is_some()
                        && !scan.facts().started(statement) =>
                {
                    arrivals.annotated = true;
                    scan.read(statement);
                    return;
                },
                | S::Expression(_) | S::Null | S::Attributed(_) => {},
                | _ => return,
            }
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
        let mut specifier = attributed;
        loop {
            if let Some(site) =
                super::super::attributes::fallthrough_site(specifier.attributes, self.context)
            {
                return matches!(empty_under_attributes(attributed).kind, S::Null).then_some(site);
            }
            let S::Attributed(inner) = specifier.statement.kind else {
                return None;
            };
            specifier = inner;
        }
    }

    /// Records a `switch` statement of the current function.
    pub(in crate::translation_phases::semantic_analysis) fn note_switch_statement(&mut self) {
        if let Some(function) = self.functions.current
            && self.reachability.switches.last() != Some(&function.id)
            && !self.reachability.switches.contains(&function.id)
        {
            self.reachability.switches.push(function.id);
        }
    }

    /// Checks an attributed statement that has the `fallthrough` attribute
    /// at `site`, and records the statement it makes. Clang rejects one
    /// outside any `switch`, and one on a statement that is not empty.
    /// Clang: `handleFallThroughAttr` in `SemaStmtAttr.cpp`.
    /// C23: §6.7.13.6p1, p. 146; PDF p. 159.
    pub(in crate::translation_phases::semantic_analysis) fn check_fallthrough_attribute(
        &mut self,
        attributed: &AttributedStatement<'tu>,
    ) {
        let Some(site) =
            super::super::attributes::fallthrough_site(attributed.attributes, self.context)
        else {
            return;
        };
        let statement = empty_under_attributes(attributed);
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang
            && !self.unused.cl;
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
        if let Some(function) = self.functions.current
            && !self.reachability.fallthroughs.contains(&function.id)
        {
            self.reachability.fallthroughs.push(function.id);
        }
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
            // A `do` statement's body begins in the label's own block.
            | S::DoWhile { body_statement, .. } => within(body_statement),
            | S::Compound { items } => items.iter().find_map(|item| match *item {
                | BlockItem::Statement(statement) => within(statement),
                | BlockItem::Declaration(declaration) => Some(S::Declaration(declaration)),
                | BlockItem::FunctionDefinition(_) => None,
            }),
            | kind => Some(kind),
        }
    }
    within(child).or_else(|| {
        rest.iter().find_map(|item| match *item {
            | BlockItem::Statement(statement) => within(statement),
            | BlockItem::Declaration(declaration) => Some(S::Declaration(declaration)),
            | BlockItem::FunctionDefinition(_) => None,
        })
    })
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
            | S::Null | S::Expression(_) | S::Declaration(_) => Ok(true),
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
    /// The edge of a condition into the branch or loop body it guards.
    Edge(&'tu Statement<'tu>),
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
    flow:       &'f Flow<'s>,
    /// The labels to warn about, in Clang's order.
    reports:    ArenaVec<'s, Report>,
    /// Those that wait for the end of a `switch`, by its identity.
    held:       ArenaVec<'s, (usize, Report)>,
    /// Each `fallthrough` statement in source order: its identity, where
    /// it begins, and whether a label's check read it.
    statements: ArenaVec<'s, (usize, SourceVectors, bool)>,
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
