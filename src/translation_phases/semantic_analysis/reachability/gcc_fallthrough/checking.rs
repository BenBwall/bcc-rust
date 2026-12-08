//! What GCC asks of a `switch` body's statements: at each label, whether
//! the statement left before it may fall through, and of each
//! `fallthrough` statement, whether a `case` label follows it. A label
//! warns only where the answer is certain: not after statements whose
//! lowering approximates GCC's ([`Lowering::approximate`]).
//! GCC: `warn_implicit_fallthrough_r`, `collect_fallthrough_labels`,
//! `should_warn_for_implicit_fallthrough` and `expand_FALLTHROUGH_r` in
//! `gimplify.cc`.
//! C99: §6.8.4.2, pp. 134-135; PDF pp. 146-147. C23: §6.7.13.6,
//! pp. 146-147; PDF pp. 159-160.

use super::{
    Lowering,
    reporting::LateFallthrough,
    sequence::{
        Gimple,
        LabelKind,
        Previous,
    },
};
use crate::{
    translation_phases::semantic_analysis::{
        Analyzer,
        unused::{
            GccLocation,
            Late,
        },
    },
    util::bump::ArenaVec,
};

impl<'s> Analyzer<'_, '_, 's> {
    /// GCC's `maybe_warn_implicit_fallthrough` and `expand_FALLTHROUGH`
    /// over a `switch` body, which is the sequence from `start` on
    /// (`gimplify_switch_expr`).
    pub(super) fn gcc_check_sequence(&mut self, l: &mut Lowering<'s>, start: usize) {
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
        let first = cursor;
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
        // Where what falls to the label rests on a step of GCC's that the
        // lowering approximates, the label does not warn: bcc's GCC may
        // miss this warning, but does not give one GCC would not.
        let warned = if quiet || !should_warn(l, cursor, end) || l.approximated(first, cursor) {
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
    /// and the jump over an `else` branch. The statements read are taken
    /// out, as GCC takes them out, and each is read: GCC 13's walk stepped
    /// over the statement after one it removed, which GCC 14's does not
    /// (`walk_stmt_info::removed_stmt`).
    fn gcc_expand_fallthrough(&mut self, l: &mut Lowering<'s>, start: usize) {
        // The ends of the scopes around the statement read, innermost last.
        let mut scopes: ArenaVec<'s, usize> = ArenaVec::new_in(self.scratch);
        let mut at = start;
        while at < l.sequence.len() {
            while scopes.last().is_some_and(|&end| end <= at) {
                _ = scopes.pop();
            }
            let site = match l.sequence[at] {
                | Gimple::Fallthrough { at: site } => site,
                | Gimple::Bind { length, .. } => {
                    scopes.push(at + 1 + length as usize);
                    at += 1;
                    continue;
                },
                | _ => {
                    at += 1;
                    continue;
                },
            };
            l.sequence[at] = Gimple::Removed;
            // The end of the scope it is in.
            let end = scopes.last().map_or(l.sequence.len(), |&end| end);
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
            at += 1;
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
/// whose statements begin with a jump, or that has none, is left alone.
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
    // A label with nothing after it in its sequence, as the last of a
    // `switch` or of the statements a `finally` follows (whose own
    // statement has no place), is left alone too, and so is one before
    // statements that GCC may begin with a jump or leave out.
    cursor < end
        && !matches!(l.sequence[cursor], Gimple::Goto { .. } | Gimple::Return)
        && !matches!(l.sequence[cursor], Gimple::Statement { at, .. } if at.caret.length() == 0)
        && !l.starts_approximated(cursor)
}
