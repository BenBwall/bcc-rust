//! The comments GCC takes for a `fallthrough` statement. As GCC's
//! preprocessor lexes a comment it asks whether its whole text says the
//! fall is meant, by the level of `-Wimplicit-fallthrough=`, and marks the
//! next token it lexes in the same file; the parser then exempts a label
//! that begins with a marked token:
//!
//! ```c
//! case 1: g(1); /* FALLTHRU */      /* marks `case`: quiet             */
//! case 2: g(2); /* falls through */ /* and more */
//! case 3: g(3); /* fallthrough */ ; /* marks `;`, not the label        */
//! case 4: g(4); /* fallthrough */
//! #define NEXT 5                    /* a directive forgets the comment */
//! case NEXT: g(5);
//! }
//! ```
//!
//! Nothing here lexes again: the source text between the label's first
//! token and the token before it is in the translation unit's arena, and
//! only white space, comments and directive lines can be there.
//! GCC: `fallthrough_comment_p` and `_cpp_lex_direct` in libcpp's `lex.cc`;
//! `c_parser_label` in `c-parser.cc`; GCC manual, "Warning Options".
//! C99: comments are §6.4.9, p. 66; PDF p. 78; translation phase 3 is
//! §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.

use super::Analyzer;
use crate::translation_phases::SourceVectors;

impl Analyzer<'_, '_, '_> {
    /// Whether GCC marks the label whose first token is `token`: a comment
    /// that stands for a `fallthrough` statement at the current level comes
    /// before it, with only white space and other comments between them.
    pub(super) fn gcc_fallthrough_comment(&self, token: SourceVectors) -> bool {
        let level = self.context.configuration.implicit_fallthrough_level();
        if !(1..=4).contains(&level) {
            return false;
        }
        self.context
            .text_before_token(token)
            .is_some_and(|gap| marks_next_token(gap.as_bytes(), level))
    }
}

/// Whether a comment in `gap`, the text between two tokens, marks the
/// token after it at `level`.
fn marks_next_token(gap: &[u8], level: u8) -> bool {
    let mut marked = false;
    let mut at = 0;
    let mut line_start = true;
    while at < gap.len() {
        match gap[at] {
            | b'\n' => {
                line_start = true;
                at += 1;
            },
            | b' ' | b'\t' | b'\r' | 0x0B | 0x0C => at += 1,
            | b'\\' if matches!(gap.get(at + 1), Some(b'\n' | b'\r')) => at += 1,
            | b'/' if gap.get(at + 1) == Some(&b'*') => {
                let Some(length) = find(&gap[at + 2..], b"*/") else {
                    return false;
                };
                marked |= comment_says_fallthrough(&gap[at + 2..at + 2 + length], true, level);
                at += length + 4;
                line_start = false;
            },
            | b'/' if gap.get(at + 1) == Some(&b'/') => {
                let length = line_length(&gap[at + 2..]);
                marked |= comment_says_fallthrough(&gap[at + 2..at + 2 + length], false, level);
                at += length + 2;
                line_start = false;
            },
            // A directive is lexed apart, so the comment before it marks
            // nothing.
            | b'#' if line_start => {
                marked = false;
                at += line_length(&gap[at..]);
            },
            | _ => return false,
        }
    }
    marked
}

/// The length of the logical line `text` begins, without its line break:
/// a backslash joins the next line to it.
fn line_length(text: &[u8]) -> usize {
    let mut at = 0;
    while at < text.len() && text[at] != b'\n' {
        if text[at] == b'\\' {
            let mut next = at + 1;
            if text.get(next) == Some(&b'\r') {
                next += 1;
            }
            if text.get(next) == Some(&b'\n') {
                at = next + 1;
                continue;
            }
        }
        at += 1;
    }
    at
}

fn find(text: &[u8], needle: &[u8]) -> Option<usize> {
    text.windows(needle.len())
        .position(|window| window == needle)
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
