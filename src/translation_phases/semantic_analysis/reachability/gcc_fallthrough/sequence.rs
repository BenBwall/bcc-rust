//! GCC's statement sequence as far as the fallthrough checks tell its
//! statements apart, and the questions `gimple.cc` answers about it.
//! GCC: `gimple_stmt_may_fallthru` and `gimple_seq_may_fallthru` in
//! `gimple.cc`; `last_stmt_in_scope` in `gimplify.cc`.
//! C99: §6.8, pp. 131-139; PDF pp. 143-151.

use super::Lowering;
use crate::translation_phases::{
    Context,
    SourceVectors,
    parsing::syntax::{
        Expression,
        Statement,
    },
    semantic_analysis::unused::GccLocation,
};

/// One statement of GCC's sequence, as far as the checks tell them apart.
#[derive(Clone, Copy)]
pub(super) enum Gimple {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LabelKind {
    /// A `case` or `default` label.
    Case,
    User,
    /// One GCC made, which has no place.
    Artificial,
}

/// The statement left before a label.
#[derive(Clone, Copy)]
pub(super) enum Previous {
    /// A label a condition at this place falls to.
    Entry(GccLocation),
    /// A statement that may fall through.
    Falls,
    /// One that does not: a jump, a `return`, a call that does not return,
    /// or a `fallthrough` statement.
    Stops,
}

pub(super) struct Switch {
    /// It has a `default` label.
    pub(super) default: bool,
}

impl Lowering<'_> {
    pub(super) const fn label(&mut self) -> u32 {
        self.labels += 1;
        self.labels
    }

    pub(super) fn push_label(&mut self, id: u32, unused: bool) {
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
    pub(super) fn open(&mut self, at: GccLocation, checked: bool) -> usize {
        self.sequence.push(Gimple::Bind {
            length: 0,
            at,
            checked,
            breaks: false,
        });
        self.sequence.len() - 1
    }

    pub(super) fn close(&mut self, bind: usize) {
        let inner = self.sequence.len() - bind - 1;
        let ends_in_break = matches!(self.sequence.last(), Some(Gimple::BreakLabel));
        if let Gimple::Bind { length, breaks, .. } = &mut self.sequence[bind] {
            *length = u32::try_from(inner).unwrap_or(u32::MAX);
            *breaks = ends_in_break;
        }
        // A closed scope's statements change no more but for a
        // `fallthrough` statement taken out, which ends it as the
        // statement did; so its end is found once, and a scope around it
        // finds its own without walking into it again.
        let end = self.last_in_scope(bind + 1, self.sequence.len());
        _ = self.scope_ends.insert(bind, end);
    }

    /// Ends the `try` whose statements are those of the scope at `bind`
    /// so far, with GCC's `finally` after them: `last_stmt_in_scope`
    /// takes the `finally`'s last statement for the scope's when the
    /// statements may fall through into it, and that one has no place, so
    /// that the outermost scope's stands for it.
    pub(super) fn finish_try(&mut self, bind: usize) {
        let falls = !matches!(
            self.last_in_scope(bind + 1, self.sequence.len()),
            Some((Previous::Stops, _))
        );
        if falls {
            self.sequence.push(Gimple::Statement {
                at:    GccLocation::point(SourceVectors::default()),
                falls: true,
            });
        }
    }

    /// Notes that the statements so far depend on a step of GCC's front
    /// end or gimplifier that the lowering only approximates, so that a
    /// label after them does not warn unless plain statements come between
    /// ([`Self::approximated`]). A step is noted once its statements are
    /// in the sequence, or at their start and again by [`Self::settle`].
    pub(super) fn approximate(&mut self) {
        let at = self.sequence.len();
        if self.approximated.last() != Some(&at) {
            self.approximated.push(at);
        }
    }

    /// Notes that the statements from here on, approximated, may begin
    /// with a jump in GCC's sequence or be left out, so that a label right
    /// before them does not warn ([`Self::starts_approximated`]).
    pub(super) fn approximate_start(&mut self) {
        let at = self.sequence.len();
        if self.approximated_starts.last() != Some(&at) {
            self.approximated_starts.push(at);
        }
    }

    /// The count of approximated steps so far, for [`Self::settle_since`].
    pub(super) fn approximations(&self) -> usize {
        self.approximated.len()
    }

    /// [`Self::settle`] after a statement or expression if a step since
    /// `count` ([`Self::approximations`]) was approximated.
    pub(super) fn settle_since(&mut self, count: usize) {
        if self.approximated.len() != count {
            self.settle();
        }
    }

    /// Whether what falls to the label at `label` from the statements after
    /// `start` rests on an approximated step: one was taken from `start` on,
    /// and the statements after the last of them are not plain statements
    /// alone, whose last is the statement before the label whatever came
    /// before it.
    pub(super) fn approximated(&self, start: usize, label: usize) -> bool {
        let after = self.approximated.partition_point(|&at| at <= label);
        self.approximated[..after]
            .last()
            .is_some_and(|&last| last >= start && !self.plain(last, label))
    }

    /// Notes, after a statement whose lowering approximated a step, that
    /// its end depends on that step too, unless plain statements follow
    /// the last approximated one ([`Self::approximated`]); so a statement
    /// around it is approximated as far as it ends in it.
    fn settle(&mut self) {
        let end = self.sequence.len();
        if let Some(&last) = self.approximated.last()
            && last != end
            && !self.plain(last, end)
        {
            self.approximated.push(end);
        }
    }

    /// Whether the statements from `start` to `end` are plain ones whose
    /// place is known, jumps, `return`s and `fallthrough` statements, and
    /// not none.
    fn plain(&self, start: usize, end: usize) -> bool {
        let statements = &self.sequence[start..end];
        statements
            .iter()
            .any(|statement| !matches!(statement, Gimple::Removed))
            && statements.iter().all(|statement| match *statement {
                | Gimple::Statement { at, .. } => at.caret.length() != 0,
                | Gimple::Goto { .. }
                | Gimple::Return
                | Gimple::Fallthrough { .. }
                | Gimple::Removed => true,
                | _ => false,
            })
    }

    /// Whether the statements from `at` begin with approximated ones.
    pub(super) fn starts_approximated(&self, at: usize) -> bool {
        self.approximated_starts.binary_search(&at).is_ok()
    }

    /// The statements a step from `at` passes: a scope's count with it.
    pub(super) fn step(&self, at: usize) -> usize {
        match self.sequence[at] {
            | Gimple::Bind { length, .. } => 1 + length as usize,
            | _ => 1,
        }
    }

    /// `gimple_seq_may_fallthru` of the sequence so far.
    pub(super) fn may_fall_through(&self) -> bool {
        self.may_fall_through_since(0)
    }

    pub(super) fn may_fall_through_since(&self, start: usize) -> bool {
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
    pub(super) fn classify(&self, at: usize) -> (Option<Previous>, Option<GccLocation>) {
        match self.sequence[at] {
            // The statement of a `finally` has no place.
            | Gimple::Statement { at, falls } => (
                Some(if falls {
                    Previous::Falls
                } else {
                    Previous::Stops
                }),
                (at.caret.length() != 0).then_some(at),
            ),
            | Gimple::Goto { .. } | Gimple::Return | Gimple::Fallthrough { .. } =>
                (Some(Previous::Stops), None),
            | Gimple::Cond { at, .. } => (Some(Previous::Falls), Some(at)),
            | Gimple::BreakLabel => (Some(Previous::Falls), None),
            // A scope falls through if its last statement does, and its
            // place is its own.
            | Gimple::Bind { at: place, .. } => {
                let last = self.scope_end(at);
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
    pub(super) fn last_in_scope(
        &self,
        start: usize,
        end: usize,
    ) -> Option<(Previous, Option<GccLocation>)> {
        let (mut start, mut end) = (start, end);
        loop {
            // Find the last statement at this scope's own depth; a label no
            // branch reaches is not there for GCC.
            let mut at = start;
            let mut last = None;
            while at < end {
                if !matches!(self.sequence[at], Gimple::Label { unused: true, .. }) {
                    last = Some(at);
                }
                at += self.step(at);
            }
            let last = last?;
            return match self.sequence[last] {
                | Gimple::Bind { length, .. } => {
                    if let Some(&end) = self.scope_ends.get(&last) {
                        return end;
                    }
                    (start, end) = (last + 1, last + 1 + length as usize);
                    continue;
                },
                // A label the user wrote is where it is; one GCC made has
                // no place.
                | Gimple::Label {
                    kind: LabelKind::Case | LabelKind::User,
                    at,
                    ..
                } => Some((Previous::Falls, Some(GccLocation::point(at)))),
                | Gimple::Label { .. } | Gimple::BreakLabel => Some((Previous::Falls, None)),
                | Gimple::Removed => Some((Previous::Stops, None)),
                | _ => {
                    let (kind, at) = self.classify(last);
                    kind.map(|kind| (kind, at))
                },
            };
        }
    }

    /// [`Self::last_in_scope`] of the scope at `bind`.
    fn scope_end(&self, bind: usize) -> Option<(Previous, Option<GccLocation>)> {
        if let Some(&end) = self.scope_ends.get(&bind) {
            return end;
        }
        let length = match self.sequence[bind] {
            | Gimple::Bind { length, .. } => length as usize,
            | _ => 0,
        };
        self.last_in_scope(bind + 1, bind + 1 + length)
    }
}

/// No label: the target of a jump out of the sequence.
pub(super) const NO_LABEL: u32 = u32::MAX;

pub(super) fn first_token<T: HasSource>(node: &T) -> SourceVectors {
    Context::first_token_vector(node.source())
}

pub(super) trait HasSource {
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
