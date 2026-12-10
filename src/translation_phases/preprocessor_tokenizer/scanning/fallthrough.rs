//! The comments GCC takes for a `fallthrough` statement. As GCC's
//! preprocessor lexes a comment it asks whether its whole text says the
//! fall is meant, by the level of `-Wimplicit-fallthrough=`, and marks the
//! next token it lexes in the same file (`PREV_FALLTHROUGH`); the mark
//! stays on the token through macro replacement, and the parser exempts a
//! label that begins with a marked token:
//!
//! ```c
//! case 1: g(1); /* FALLTHRU */      /* marks `case`: quiet             */
//! case 2: g(2); /* falls through */ /* and more */
//! case 3: g(3); /* fallthrough */ ; /* marks `;`, not the label        */
//! case 4: g(4); /* fallthrough */
//! #define NEXT 5                    /* marks `#`: the comment is lost  */
//! case NEXT: g(5);
//! #define LABEL /* FALLTHRU */ case 6: /* marks the body's `case`      */
//! }
//! ```
//!
//! The comment is read here, where phase 3 replaces it, from the text
//! phases 1 and 2 left, so a trigraph or a spliced line inside it reads as
//! GCC reads it. [`Lexer::note_comment`] records the white-space entry the
//! comment is part of, and [`marked_entries`] names the tokens the marks
//! fall on once the file is lexed, so the entry loop does nothing for it.
//! GCC: `fallthrough_comment_p` and `_cpp_lex_direct` in libcpp's `lex.cc`;
//! `c_parser_label` in `c-parser.cc`; GCC manual, "Warning Options".
//! C99: comments are §6.4.9, p. 66; PDF p. 78; translation phase 3 is
//! §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.

use super::super::{
    Lexer,
    PreprocessorTokenType,
    storage::Entry,
};

impl Lexer<'_, '_, '_, '_> {
    /// Notes the comment whose text is `body..end` of the spliced source,
    /// a block comment's if `block`, when it stands for a `fallthrough`
    /// statement at the level of the command line: the entry being lexed
    /// holds it.
    #[cold]
    #[inline(never)]
    pub(super) fn note_comment(&mut self, body: usize, end: usize, block: bool) {
        if comment_says_fallthrough(&self.bytes[body..end], block, self.fallthrough_level) {
            let entry = Self::checked_entry_index(self.file.entries.len());
            if self.file.fallthrough_comments.last() != Some(&entry) {
                self.file.fallthrough_comments.push(entry);
            }
        }
    }
}

/// The entries of `entries` GCC marks for the comments in the white-space
/// entries `comments`: for each, the next token of the file. A directive
/// is lexed as a line of its own, so a comment on one marks only a token
/// of the same line, and the `#` of a directive takes the mark of a
/// comment before it. Sorted, as `comments` is.
///
/// One pass: the line a comment is on is read once, and a comment that a
/// search before it already passed over shares its token, so a run of
/// comments costs no more than the entries it spans.
pub(in crate::translation_phases::preprocessor_tokenizer) fn marked_entries(
    entries: &[Entry],
    comments: &[u32],
    mut mark: impl FnMut(u32),
) {
    use PreprocessorTokenType as T;
    // Entries before `read` are read: whether the line so far began with
    // a token, and whether that token is a directive's `#`.
    let mut read = 0;
    let mut line_begun = false;
    let mut directive = false;
    // The latest search in each mode, outside a directive and in one:
    // from where, and the entry it stopped at (`entries.len()` at the
    // end). Every entry between the two is one the search skips.
    let mut searches = [None::<(usize, usize)>; 2];
    let mut last = None;
    for &comment in comments {
        let comment = comment as usize;
        for entry in &entries[read..comment] {
            match entry.kind {
                | Some(T::Newline) => (line_begun, directive) = (false, false),
                | None | Some(T::Whitespace) => {},
                | Some(kind) if !line_begun => (line_begun, directive) = (true, kind == T::Hash),
                | Some(_) => {},
            }
        }
        read = comment;
        let search = &mut searches[usize::from(directive)];
        let next = match *search {
            | Some((from, to)) if (from..=to).contains(&comment) => to,
            | _ => {
                let to = entries[comment..]
                    .iter()
                    .position(|entry| match entry.kind {
                        | None | Some(T::Whitespace) => false,
                        | Some(T::Newline) => directive,
                        | Some(_) => true,
                    })
                    .map_or(entries.len(), |offset| comment + offset);
                *search = Some((comment, to));
                to
            },
        };
        if next < entries.len() && entries[next].kind != Some(T::Newline) && last != Some(next) {
            last = Some(next);
            mark(u32::try_from(next).expect("entry indices fit u32"));
        }
    }
}

/// GCC's `fallthrough_comment_p` for the text `body` of a comment, a
/// block comment's if `block`: any comment at level 1, one that holds
/// `falls?[ \t-]*thr(ough|u)` in any case at level 2, and at levels 3 and
/// 4 one that is, whole, a spelling GCC lists.
fn comment_says_fallthrough(body: &[u8], block: bool, level: u8) -> bool {
    match level {
        | 1 => return true,
        | 2 => return holds_falls_through(body),
        | 3 | 4 => {},
        | _ => return false,
    }
    let rest = if let Some(rest) = body
        .strip_prefix(b"-fallthrough")
        .or_else(|| body.strip_prefix(b"@fallthrough@"))
    {
        rest
    } else if let Some(rest) = body.strip_prefix(b"lint -fallthrough") {
        skip(rest, b" \t")
    } else if level == 4 {
        let rest = skip(body, b" \t");
        let Some(rest) = rest
            .strip_prefix(b"FALLTHROUGH")
            .or_else(|| rest.strip_prefix(b"FALLTHRU"))
        else {
            return false;
        };
        skip(rest, b" \t")
    } else {
        let Some(rest) = listed_spelling(skip(body, b" \t.!")) else {
            return false;
        };
        let rest = skip(rest, b" \t.!");
        // `-` begins a remark, which runs to the end of the comment on
        // its line.
        match rest.strip_prefix(b"-") {
            | Some(remark) if !remark.iter().any(|&byte| matches!(byte, b'\n' | b'\r')) => &[],
            | _ => rest,
        }
    };
    // A block comment ends here; a line comment's line does.
    rest.is_empty() || (!block && matches!(rest, [b'\r']))
}

/// The rest of `text` after one of the level 3 spellings, each in one of
/// three cases: all capitals, a capital first, or small letters, where
/// `else` and `intentional` may then begin with a capital.
///
/// ```text
/// (ELSE,? |INTENTIONAL(LY)? )?FALL(S | |-)?THR(OUGH|U)
/// (Else,? |Intentional(ly)? )?Fall((s | |-)[Tt]|t)hr(ough|u)
/// ([Ee]lse,? |[Ii]ntentional(ly)? )?fall(s | |-)?thr(ough|u)
/// ```
fn listed_spelling(text: &[u8]) -> Option<&[u8]> {
    let upper = |text: &[u8], word: &[u8]| -> bool {
        text.len() >= word.len()
            && text[..word.len()]
                .iter()
                .zip(word)
                .all(|(byte, expected)| byte.to_ascii_lowercase() == *expected)
            && text[..word.len()].iter().all(u8::is_ascii_uppercase)
    };
    // The lead-in word, and whether it is in capitals, begins with one, or
    // is in small letters.
    let mut rest = text;
    let mut lead = None;
    for word in [&b"else"[..], b"intentional"] {
        if rest.len() < word.len() || !rest[..word.len()].eq_ignore_ascii_case(word) {
            continue;
        }
        let written = &rest[..word.len()];
        let case = if upper(written, word) {
            Case::Upper
        } else if written[1..] == word[1..] && written[0].is_ascii_uppercase() {
            Case::Capital
        } else if written == word {
            Case::Lower
        } else {
            return None;
        };
        let mut after = &rest[word.len()..];
        if word == b"else" {
            after = after.strip_prefix(b",").unwrap_or(after);
        } else {
            let suffix: &[u8] = if case == Case::Upper { b"LY" } else { b"ly" };
            after = after.strip_prefix(suffix).unwrap_or(after);
        }
        rest = after.strip_prefix(b" ")?;
        lead = Some(case);
        break;
    }
    let case = if rest.starts_with(b"FALL") {
        Case::Upper
    } else if rest.starts_with(b"Fall") {
        Case::Capital
    } else if rest.starts_with(b"fall") {
        Case::Lower
    } else {
        return None;
    };
    // The lead-in agrees with the word: capitals with capitals, a capital
    // first with either other case.
    match (lead, case) {
        | (None, _)
        | (Some(Case::Upper), Case::Upper)
        | (Some(Case::Capital), Case::Capital | Case::Lower)
        | (Some(Case::Lower), Case::Lower) => {},
        | _ => return None,
    }
    let rest = &rest[4..];
    let (s, t) = if case == Case::Upper {
        (b'S', b'T')
    } else {
        (b's', b't')
    };
    // `s `, a space or a hyphen may part the two words.
    let (parted, rest) = if rest.first() == Some(&s) && rest.get(1) == Some(&b' ') {
        (true, &rest[2..])
    } else if matches!(rest.first(), Some(b' ' | b'-')) {
        (true, &rest[1..])
    } else {
        (false, rest)
    };
    // After a capital first letter, the second word may have one too, if
    // the words are parted.
    let rest = match rest.first() {
        | Some(&byte) if byte == t => &rest[1..],
        | Some(b'T') if case == Case::Capital && parted => &rest[1..],
        | _ => return None,
    };
    let (hr, ough, u): (&[u8], &[u8], &[u8]) = if case == Case::Upper {
        (b"HR", b"OUGH", b"U")
    } else {
        (b"hr", b"ough", b"u")
    };
    let rest = rest.strip_prefix(hr)?;
    rest.strip_prefix(ough).or_else(|| rest.strip_prefix(u))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Upper,
    Capital,
    Lower,
}

/// Level 2: `falls?[ \t-]*thr(ough|u)` anywhere, in any case.
fn holds_falls_through(body: &[u8]) -> bool {
    (0..body.len()).any(|start| {
        let text = &body[start..];
        if text.len() < 4 || !text[..4].eq_ignore_ascii_case(b"fall") {
            return false;
        }
        let mut rest = &text[4..];
        if matches!(rest.first(), Some(b's' | b'S')) {
            rest = &rest[1..];
        }
        let rest = skip(rest, b" \t-");
        rest.len() >= 4
            && rest[..3].eq_ignore_ascii_case(b"thr")
            && (rest[3].eq_ignore_ascii_case(&b'u')
                || (rest.len() >= 7 && rest[3..7].eq_ignore_ascii_case(b"ough")))
    })
}

/// `text` after its leading bytes that are in `set`.
fn skip<'a>(text: &'a [u8], set: &[u8]) -> &'a [u8] {
    let length = text.iter().take_while(|byte| set.contains(byte)).count();
    &text[length..]
}
