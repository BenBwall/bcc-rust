//! C2y named loops (N3355): `break identifier ;` and `continue identifier ;`
//! leave or continue the iteration or `switch` statement a label names. A
//! label names the statement it labels when that is one of those; under
//! GCC's rules the label of a labeled statement names what the labeled
//! statement's own label names, so several labels, `case` and `default`
//! labels among them, may name one loop. Clang 23 takes only the label
//! right before the statement, attributes aside.
//!
//! Each label that names a statement is noted as the traversal meets it
//! ([`Analyzer::note_loop_name`]); the name is in force once the statement's
//! body begins ([`Analyzer::enter_named_body`]) and until it ends, so a jump
//! in a `for` clause, a `while` condition or a `switch` condition finds the
//! name noted but not yet in force, which GCC words as a jump outside the
//! body. A do-while condition comes after the body, where the name is gone.
//! A nested function sees only its own names. A resolved jump is an ordinary
//! `break` or `continue` jump fact to its statement, so every later reader
//! (the VLA storage it releases, lowering) takes it as such.
//!
//! C2y (N3355): §6.8.2 (labels name a statement), §6.8.7.3p1 and §6.8.7.4p1
//! (the constraints), <https://www.open-std.org/jtc1/sc22/wg14/www/docs/n3355.htm>.
//! GNU extension before C2y: GCC accepts the syntax in every mode.

use super::{
    super::{
        Analyzer,
        ControlTarget,
        SemanticErrorKind,
        errors::NamedJumpFault,
        facts::StatementId,
    },
    FinallyExit,
};
use crate::{
    configuration::{
        CStandard,
        RuleSet,
    },
    diagnostics::format_in,
    translation_phases::parsing::syntax::{
        Identifier,
        Statement,
        StatementType as S,
    },
    util::{
        bump::Bump,
        string_cache::StringCacheId,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// `break name ;` (`is_continue` false) or `continue name ;`: resolves
    /// the name to an enclosing named statement and records the jump, or
    /// reports why it names none, in the words of the compiler whose rules
    /// apply.
    /// C2y (N3355): §6.8.7.3p1, §6.8.7.4p1.
    pub(in crate::translation_phases::semantic_analysis) fn named_jump(
        &mut self,
        statement: &'tu Statement<'tu>,
        name: Identifier,
        is_continue: bool,
    ) {
        let keyword = if is_continue { "continue" } else { "break" };
        let clang = self.context.configuration.compiler_identity().rules() == RuleSet::Clang;
        if clang && self.context.configuration.standard() < CStandard::C2y {
            let text = self.context.string_cache.intern(format_in!(
                self.scratch,
                "named '{keyword}' is only supported in C2y"
            ));
            self.error(
                SemanticErrorKind::NamedJump(NamedJumpFault::BeforeC2y),
                name.source_vectors,
                Some(text),
                None,
            );
        }
        if self.tainted {
            return;
        }
        let function = self.functions.current.map_or(usize::MAX, |f| f.id);
        let found = self
            .statements
            .loop_names
            .iter()
            .rev()
            .filter(|entry| entry.function == function)
            .find(|entry| entry.name.name == name.name)
            .copied();
        let fault = match found {
            | Some(LoopName {
                body: Some(body), ..
            }) if is_continue && body.loop_index.is_none() => NamedJumpFault::SwitchContinued,
            | Some(LoopName {
                body: Some(body),
                label,
                ..
            }) => {
                if let Some(label) = label {
                    _ = self.statements.labels[label].used.get_or_insert(name);
                }
                self.resolved_named_jump(statement, body, is_continue);
                return;
            },
            | Some(LoopName {
                body: None, owner, ..
            }) if !clang =>
                if owner.is_loop {
                    NamedJumpFault::LoopHeader
                } else {
                    NamedJumpFault::SwitchHeader
                },
            | _ => NamedJumpFault::Unnamed,
        };
        // Clang's lookup of the label marks it used, whatever it names.
        if clang && let Some(&label) = self.statements.label_names.get(&(function, name.name)) {
            _ = self.statements.labels[label].used.get_or_insert(name);
        }
        let spelling = self.context.string_cache.at(name.name);
        let text = match (clang, fault) {
            | (true, NamedJumpFault::SwitchContinued) =>
                "label of 'continue' refers to a switch statement",
            | (true, _) if is_continue => "'continue' label does not name an enclosing loop",
            | (true, _) => "'break' label does not name an enclosing loop or 'switch'",
            | (false, NamedJumpFault::SwitchContinued) => format_in!(
                self.scratch,
                "'continue' statement operand '{spelling}' refers to a named 'switch'"
            ),
            | (false, NamedJumpFault::LoopHeader) => format_in!(
                self.scratch,
                "'{keyword}' statement operand '{spelling}' refers to a loop outside of its body"
            ),
            | (false, NamedJumpFault::SwitchHeader) => format_in!(
                self.scratch,
                "'{keyword}' statement operand '{spelling}' refers to a 'switch' outside of its \
                 body"
            ),
            | (false, _) => {
                let what = if is_continue {
                    "a named loop"
                } else {
                    "a named loop or 'switch'"
                };
                let suggestion = self
                    .loop_name_suggestion(function, spelling, is_continue)
                    .map(|id| self.context.string_cache.at(id));
                match suggestion {
                    | Some(suggestion) => format_in!(
                        self.scratch,
                        "'{keyword}' statement operand '{spelling}' does not refer to {what}; did \
                         you mean '{suggestion}'?"
                    ),
                    | None => format_in!(
                        self.scratch,
                        "'{keyword}' statement operand '{spelling}' does not refer to {what}"
                    ),
                }
            },
        };
        // GCC notes where the name it found is defined.
        let note = match (clang, found) {
            | (false, Some(entry))
                if matches!(
                    fault,
                    NamedJumpFault::SwitchContinued
                        | NamedJumpFault::LoopHeader
                        | NamedJumpFault::SwitchHeader
                ) =>
                Some(entry.name.source_vectors),
            | _ => None,
        };
        let text = self.context.string_cache.intern(text);
        self.error(
            SemanticErrorKind::NamedJump(fault),
            name.source_vectors,
            Some(text),
            note,
        );
    }

    /// The statement a resolved named `break` or `continue` leaves or
    /// continues, for the analyses that follow control after traversal.
    pub(in crate::translation_phases::semantic_analysis) fn named_jump_target(
        &self,
        statement: &Statement<'_>,
    ) -> Option<&'tu Statement<'tu>> {
        let id = self.control.statement_id(statement)?;
        let jump = self.control.statements[id.0].jump?;
        match self.control.jumps[jump.0].target {
            | ControlTarget::LoopBreak(target)
            | ControlTarget::LoopContinue(target)
            | ControlTarget::SwitchBreak(target) => Some(self.control.statements[target.0].syntax),
            | _ => None,
        }
    }

    /// Records a named jump to the statement whose body it is in: the same
    /// jump fact a plain `break` or `continue` of that statement records.
    /// C2y (N3355): §6.8.7.3 and §6.8.7.4, the semantics paragraphs.
    fn resolved_named_jump(
        &mut self,
        statement: &'tu Statement<'tu>,
        body: NamedBody,
        is_continue: bool,
    ) {
        self.check_named_finally_exit(statement, body.target, is_continue);
        let (target, destination) = match (is_continue, body.loop_index) {
            | (true, Some(index)) => {
                let facts = self.control.loops[index];
                (ControlTarget::LoopContinue(facts.statement), facts.step)
            },
            | (false, Some(index)) => (
                ControlTarget::LoopBreak(body.target),
                self.control.loops[index].exit,
            ),
            | (_, None) => (
                ControlTarget::SwitchBreak(body.target),
                self.control.statements[body.target.0].entry,
            ),
        };
        if !is_continue {
            self.generated_break_to(body.target);
        }
        _ = self.control.jump(statement, target, destination);
        self.functions.dead = true;
    }

    /// Notes the label `name` of the labeled statement `label`, whose child
    /// is `child`, if it names an iteration or `switch` statement.
    /// C2y (N3355): §6.8.2, the paragraphs on naming.
    pub(in crate::translation_phases::semantic_analysis) fn note_loop_name(
        &mut self,
        name: Identifier,
        child: &'tu Statement<'tu>,
    ) {
        let gcc = self.context.configuration.compiler_identity().rules() == RuleSet::Gcc;
        let Some(named) = self.named_statement(child, gcc) else {
            return;
        };
        let label = if self.tainted {
            None
        } else {
            self.label_index(name)
        };
        self.statements.loop_names.push(LoopName {
            name,
            owner: NamedOwner {
                statement: std::ptr::from_ref(named).addr(),
                is_loop:   !matches!(named.kind, S::Switch { .. }),
            },
            function: self.functions.current.map_or(usize::MAX, |f| f.id),
            label,
            body: None,
        });
    }

    /// The iteration or `switch` statement a label on `child` names, if
    /// any: `child` itself, or under GCC's rules what a label of `child`
    /// names, `case` and `default` labels included. Attributes before a
    /// statement change nothing. Each statement a chain passes is
    /// remembered, so that a chain of labels costs time linear in its
    /// length.
    fn named_statement(
        &mut self,
        child: &'tu Statement<'tu>,
        gcc: bool,
    ) -> Option<&'tu Statement<'tu>> {
        let start = self.statements.chain.len();
        let mut statement = child;
        let named = loop {
            if let Some(&known) = self
                .statements
                .named
                .get(&std::ptr::from_ref(statement).addr())
            {
                break known;
            }
            let next = match statement.kind {
                | S::Attributed(attributed) => attributed.statement,
                | S::Label(_, inner) | S::Case(_, inner) | S::Default(inner) if gcc => inner,
                | S::CaseRange(range) if gcc => range.statement,
                | S::For(_) | S::While { .. } | S::DoWhile { .. } | S::Switch { .. } =>
                    break Some(statement),
                | _ => break None,
            };
            self.statements
                .chain
                .push(std::ptr::from_ref(statement).addr());
            statement = next;
        };
        for index in start..self.statements.chain.len() {
            _ = self
                .statements
                .named
                .insert(self.statements.chain[index], named);
        }
        self.statements.chain.truncate(start);
        named
    }

    /// Puts the names of `owner` in force as its body begins: `target` is
    /// its statement, and `loop_index` its loop facts, none for a `switch`.
    pub(in crate::translation_phases::semantic_analysis) fn enter_named_body(
        &mut self,
        owner: &'tu Statement<'tu>,
        target: StatementId,
        loop_index: Option<usize>,
    ) {
        let owner = std::ptr::from_ref(owner).addr();
        for entry in self.statements.loop_names.iter_mut().rev() {
            if entry.owner.statement != owner {
                break;
            }
            entry.body = Some(NamedBody { target, loop_index });
        }
    }

    /// Takes the names of `owner` out of force as its body ends.
    pub(in crate::translation_phases::semantic_analysis) fn leave_named_body(
        &mut self,
        owner: &'tu Statement<'tu>,
    ) {
        let owner = std::ptr::from_ref(owner).addr();
        while self
            .statements
            .loop_names
            .last()
            .is_some_and(|entry| entry.owner.statement == owner)
        {
            _ = self.statements.loop_names.pop();
        }
    }

    /// Drops the names a function noted that are still there as it ends:
    /// those of a statement whose body was never analyzed.
    pub(in crate::translation_phases::semantic_analysis) fn finish_loop_names(&mut self) {
        let function = self.functions.current.map_or(usize::MAX, |f| f.id);
        while self
            .statements
            .loop_names
            .last()
            .is_some_and(|entry| entry.function == function)
        {
            _ = self.statements.loop_names.pop();
        }
    }

    /// GCC's suggestion for a name that names no enclosing statement: the
    /// closest name in force, innermost first, a loop's alone for
    /// `continue`, within GCC's edit-distance cutoff.
    /// GCC: `best_match` and `get_edit_distance_cutoff` in `spellcheck.cc`.
    fn loop_name_suggestion(
        &self,
        function: usize,
        word: &str,
        is_continue: bool,
    ) -> Option<StringCacheId> {
        let mut best: Option<(usize, StringCacheId)> = None;
        for entry in self.statements.loop_names.iter().rev() {
            if entry.function != function
                || entry
                    .body
                    .is_none_or(|body| is_continue && body.loop_index.is_none())
            {
                continue;
            }
            let candidate = self.context.string_cache.at(entry.name.name);
            let distance = edit_distance(self.scratch, word, candidate);
            if distance == 0 || distance > edit_distance_cutoff(word.len(), candidate.len()) {
                continue;
            }
            if best.is_none_or(|(best, _)| distance < best) {
                best = Some((distance, entry.name.name));
            }
        }
        best.map(|(_, candidate)| candidate)
    }

    /// Clang's `-Wjump-seh-finally` for a named jump that leaves a
    /// `__finally` block on its way out of `target`.
    /// MSVC extension: Microsoft Learn, "try-finally statement".
    fn check_named_finally_exit(
        &mut self,
        statement: &'tu Statement<'tu>,
        target: StatementId,
        is_continue: bool,
    ) {
        let exit = if is_continue {
            FinallyExit::Continue
        } else {
            FinallyExit::Break
        };
        let owner = &self.control.statements[target.0];
        let do_while = matches!(owner.syntax.kind, S::DoWhile { .. });
        self.report_finally_exit(statement, exit, Some(owner.entry.region), do_while);
    }
}

/// A label that names an iteration or `switch` statement.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct LoopName {
    name:     Identifier,
    owner:    NamedOwner,
    function: usize,
    /// The label's index among the unit's labels, to mark it used.
    label:    Option<usize>,
    /// Set while the statement's body is being analyzed.
    body:     Option<NamedBody>,
}

/// The statement a label names, by identity.
#[derive(Clone, Copy)]
struct NamedOwner {
    statement: usize,
    is_loop:   bool,
}

/// A named statement whose body is being analyzed.
#[derive(Clone, Copy)]
struct NamedBody {
    target:     StatementId,
    /// Its loop facts; none for a `switch`.
    loop_index: Option<usize>,
}

/// GCC's edit-distance cutoff for a suggestion between words of these
/// lengths. GCC: `get_edit_distance_cutoff` in `spellcheck.cc`.
fn edit_distance_cutoff(goal: usize, candidate: usize) -> usize {
    let (longest, shortest) = (goal.max(candidate), goal.min(candidate));
    if longest <= 1 {
        0
    } else if longest - shortest <= 1 {
        (longest / 3).max(1)
    } else {
        longest.div_ceil(3)
    }
}

/// The Levenshtein distance between `a` and `b`, which GCC's suggestions
/// use with transpositions added; label names rarely differ by one.
fn edit_distance(scratch: &Bump, a: &str, b: &str) -> usize {
    let b = scratch.alloc_slice_fill_iter(b.chars());
    let row = scratch.alloc_slice_fill_iter(0..=b.len());
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(ca != cb));
            diagonal = above;
        }
    }
    row[b.len()]
}
