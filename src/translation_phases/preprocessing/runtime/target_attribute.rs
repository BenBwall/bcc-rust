//! Finds GCC `target` attributes in the output tokens of a translation unit
//! being compiled: GCC declares the x86 builtins of the extensions such an
//! attribute enables once its parser has read the attribute on a function
//! declaration (`ix86_valid_target_attribute_p`), and its preprocessor, which
//! runs beside the parser, answers `__has_builtin` accordingly from then on.
//! bcc preprocesses the whole unit before parsing, so the preprocessor follows
//! the attribute syntax itself: `__attribute__ ((... target ("...", ...)
//! ...))` and `[[gnu::target ("...")]]`, in either spelling of the names.
//! A `target ("...")` anywhere else, such as a call of a function named
//! `target`, enables nothing, as in GCC. Under `-E` GCC runs no parser and
//! no attribute counts, so the reader does not watch then
//! (`reader.rs`).
//!
//! What is not followed: GCC ignores the attribute (with a warning) on
//! anything but a function, a `typedef` included, which the tokens alone do
//! not tell apart; bcc counts it there too.
//! GNU extension: GCC manual, "Attribute Syntax" and "x86 Function
//! Attributes", `target`.

/// One output token, as the watch reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Lexeme {
    /// `__attribute__` or `__attribute`.
    Attribute,
    /// `target` or `__target__`.
    Target,
    /// `gnu` or `__gnu__`.
    Gnu,
    OpenParenthesis,
    CloseParenthesis,
    OpenBracket,
    CloseBracket,
    Comma,
    Colon,
    /// An ordinary string literal: an option list.
    String,
    Other,
}

/// How far the output tokens have spelled a `target` attribute.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::preprocessing) enum TargetAttributeWatch {
    Idle,
    /// `__attribute__`, or `__attribute__ (`, or `[`.
    Opening {
        standard: bool,
        opened:   u8,
    },
    /// Within the attribute list; `depth` counts the parentheses and
    /// brackets opened inside it, and `step` where the current attribute's
    /// name stands: 0 at its start, then (standard syntax) 1 after `gnu`, 2
    /// and 3 after each `:`, and 4 after `target`, 5 anywhere else.
    List {
        standard: bool,
        depth:    u16,
        step:     u8,
    },
    /// Within `target (...)`: a string at `depth` 0 is an option list.
    Arguments {
        standard: bool,
        depth:    u16,
    },
}

impl TargetAttributeWatch {
    /// The state after `lexeme`, and whether `lexeme` is a string that
    /// lists a `target` attribute's options.
    pub(super) fn next(self, lexeme: Lexeme) -> (Self, bool) {
        use Lexeme as L;
        let next = match (self, lexeme) {
            | (Self::Idle, L::Attribute) => Self::Opening {
                standard: false,
                opened:   0,
            },
            | (Self::Idle, L::OpenBracket) => Self::Opening {
                standard: true,
                opened:   1,
            },
            | (
                Self::Opening {
                    standard: false,
                    opened,
                },
                L::OpenParenthesis,
            ) =>
                if opened == 1 {
                    Self::List {
                        standard: false,
                        depth:    0,
                        step:     0,
                    }
                } else {
                    Self::Opening {
                        standard: false,
                        opened:   1,
                    }
                },
            | (Self::Opening { standard: true, .. }, L::OpenBracket) => Self::List {
                standard: true,
                depth:    0,
                step:     0,
            },
            | (Self::Opening { .. }, _) => Self::Idle,
            | (
                Self::List {
                    standard,
                    depth,
                    step,
                },
                lexeme,
            ) => return Self::list(standard, depth, step, lexeme),
            | (Self::Arguments { standard, depth }, lexeme) => {
                let next = match lexeme {
                    | L::OpenParenthesis | L::OpenBracket => Self::Arguments {
                        standard,
                        depth: depth.saturating_add(1),
                    },
                    | L::CloseParenthesis | L::CloseBracket if depth == 0 => Self::List {
                        standard,
                        depth: 0,
                        step: 5,
                    },
                    | L::CloseParenthesis | L::CloseBracket => Self::Arguments {
                        standard,
                        depth: depth - 1,
                    },
                    | _ => self,
                };
                return (next, depth == 0 && matches!(lexeme, L::String));
            },
            | (Self::Idle, _) => Self::Idle,
        };
        (next, false)
    }

    /// The state after `lexeme` within an attribute list.
    fn list(standard: bool, depth: u16, step: u8, lexeme: Lexeme) -> (Self, bool) {
        use Lexeme as L;
        let at = |step| Self::List {
            standard,
            depth,
            step,
        };
        let next = match lexeme {
            | L::OpenParenthesis if depth == 0 && step == 4 =>
                Self::Arguments { standard, depth: 0 },
            | L::OpenParenthesis | L::OpenBracket => Self::List {
                standard,
                depth: depth.saturating_add(1),
                step: 5,
            },
            // The list's own closing parenthesis or bracket.
            | L::CloseParenthesis | L::CloseBracket if depth == 0 => Self::Idle,
            | L::CloseParenthesis | L::CloseBracket => Self::List {
                standard,
                depth: depth - 1,
                step: 5,
            },
            | L::Comma if depth == 0 => at(0),
            | L::Target if depth == 0 && ((!standard && step == 0) || (standard && step == 3)) =>
                at(4),
            | L::Gnu if depth == 0 && standard && step == 0 => at(1),
            | L::Colon if depth == 0 && standard && (step == 1 || step == 2) => at(step + 1),
            | _ => at(5),
        };
        (next, false)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Lexeme as L,
        TargetAttributeWatch,
    };

    /// How many of the strings of `lexemes` the watch reads as options.
    fn options(lexemes: &[L]) -> usize {
        let mut watch = TargetAttributeWatch::Idle;
        let mut count = 0;
        for &lexeme in lexemes {
            let (next, option) = watch.next(lexeme);
            watch = next;
            count += usize::from(option);
        }
        count
    }

    #[test]
    fn only_attribute_syntax_lists_options() {
        use L::{
            Attribute,
            CloseBracket as Cb,
            CloseParenthesis as Cp,
            Colon,
            Comma,
            Gnu,
            OpenBracket as Ob,
            OpenParenthesis as Op,
            Other,
            String,
            Target,
        };
        // `__attribute__((target("avx2")))`
        assert_eq!(
            options(&[Attribute, Op, Op, Target, Op, String, Cp, Cp, Cp]),
            1
        );
        // `__attribute__((always_inline, __target__("sse3", "avx2")))`
        assert_eq!(
            options(&[
                Attribute, Op, Op, Other, Comma, Target, Op, String, Comma, String, Cp, Cp, Cp
            ]),
            2
        );
        // `[[gnu::target("avx2")]]`
        assert_eq!(
            options(&[Ob, Ob, Gnu, Colon, Colon, Target, Op, String, Cp, Cb, Cb]),
            1
        );
        // `target("avx2");`, a call, and `x[target("avx2")]`.
        assert_eq!(options(&[Target, Op, String, Cp, Other]), 0);
        assert_eq!(options(&[Other, Ob, Target, Op, String, Cp, Cb]), 0);
        // `__attribute__((section(target("avx2"))))`: not the attribute's name.
        assert_eq!(
            options(&[
                Attribute, Op, Op, Other, Op, Target, Op, String, Cp, Cp, Cp, Cp
            ]),
            0
        );
        // `__attribute__((target_clones("avx2")))` reads as another name.
        assert_eq!(
            options(&[Attribute, Op, Op, Other, Op, String, Cp, Cp, Cp]),
            0
        );
        // `[[target("avx2")]]` without the `gnu` namespace is not GCC's.
        assert_eq!(options(&[Ob, Ob, Target, Op, String, Cp, Cb, Cb]), 0);
    }
}
