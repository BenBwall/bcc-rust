//! Expand predefined macros and execute the pragma operator.
//!
//! C99: translation phase 4, §5.1.1.2 paragraph 1 item 4, p. 10; PDF p. 22;
//! predefined macros, §6.10.8 paragraph 1, p. 160; PDF p. 172;
//! pragma operator, §6.10.9 paragraph 1, p. 161; PDF p. 173;
//! string spelling, §6.4.5 paragraphs 1 and 3, p. 62; PDF p. 74.
//! Pragma payloads are passed to directive handling; dialect builtins are
//! delegated.

#[cfg(feature = "native")]
use std::time::SystemTime;
use std::{
    fmt::Write,
    mem::take,
    ops::ControlFlow,
    path::Path,
};

#[cfg(feature = "native")]
use chrono::Local;
use chrono::NaiveDateTime;

use super::{
    super::{
        Expander,
        PreprocessorError,
        PreprocessorErrorType,
        directives::PragmaOperator,
    },
    TokenizerFrameType,
};
use crate::{
    configuration::CompilerIdentity,
    translation_phases::{
        Context,
        STDIN_NAME,
        TranslationPhase,
        preprocessor_tokenizer::{
            PreprocessorToken,
            PreprocessorTokenType,
            TokenSource,
            TokenSpacing,
        },
    },
    util::{
        bump::{
            ArenaString,
            Bump,
        },
        raw_bytes,
        string_cache::StringCacheId,
    },
};

impl<'tu> Expander<'_, 'tu, '_, '_> {
    /// Expands a registered builtin at its invocation location. A consumed
    /// pragma returns no token; the caller resumes its frame reader.
    /// C99: §6.10.8p1 and §6.10.9p1, pp. 160-161; PDF pp. 172-173.
    ///
    /// Out of line, so that the frame of the macro replacement that calls
    /// it, which nested invocations stack up, does not hold its locals.
    #[inline(never)]
    pub(in crate::translation_phases::preprocessing) fn expand_builtin(
        &mut self,
        token: PreprocessorToken,
    ) -> Option<PreprocessorToken> {
        match self.context.string_cache.at(token.contents) {
            // C99 §6.10.8p1: each built-in expands to an ordinary
            // token spelled as C source, located at the invocation.
            // `__BASE_FILE__` names the main source file, as written on the
            // command line, wherever it is expanded; GCC, Clang and TCC
            // define it. Standard input is `<stdin>` in Clang, an empty
            // name in GCC and `-` in TCC. GNU extension: GCC manual,
            // "Common Predefined Macros".
            //
            // `__FILE_NAME__` is the last component of `__FILE__`, in GCC and
            // Clang. GNU extension: GCC manual, "Common Predefined Macros".
            | name @ ("__FILE__" | "__BASE_FILE__" | "__FILE_NAME__") => {
                let invocation = self.current_line_location(token);
                let base = name == "__BASE_FILE__";
                let index = if base {
                    self.base_source_file_index()
                } else {
                    invocation.source_file_index
                };
                let mut file = self.context.get_source_file(index);
                if base && index == 0 && file == Path::new(STDIN_NAME) {
                    match self.context.configuration.compiler_identity() {
                        | CompilerIdentity::Gcc => file = Path::new(""),
                        | CompilerIdentity::Tcc => file = Path::new("-"),
                        | CompilerIdentity::Clang
                        | CompilerIdentity::ClangCl
                        | CompilerIdentity::Msvc => (),
                    }
                }
                if name == "__FILE_NAME__" {
                    file = last_file_name(file, self.context.configuration.compiler_identity());
                }
                // A name that is not UTF-8 keeps its bytes, as GCC's and
                // Clang's do.
                let contents = if let Some(text) = raw_bytes::path_text(self.scratch, file) {
                    self.context.raw_source_bytes = true;
                    intern_string_literal(self.context, self.scratch, text)
                } else {
                    intern_string_literal(self.context, self.scratch, &file.to_string_lossy())
                };
                Some(PreprocessorToken {
                    spacing: TokenSpacing::NONE,
                    kind: PreprocessorTokenType::String,
                    contents,
                    source_vectors: self.context.push_source_vectors(&[invocation]),
                })
            },
            | "__LINE__" => {
                let invocation = self.current_line_location(token);
                let contents = intern_line_number(self.context, self.scratch, invocation.line);
                Some(PreprocessorToken {
                    spacing: TokenSpacing::NONE,
                    kind: PreprocessorTokenType::Number,
                    contents,
                    source_vectors: self.context.push_source_vectors(&[invocation]),
                })
            },
            // The nesting of `#include`s at the expansion, counting from 0 in
            // the main file; a forced `-include` header is at 1, though the
            // command line's pseudo-file reads it. Macros and `#line` do not
            // matter. GNU extension: GCC manual, "Common Predefined Macros".
            | "__INCLUDE_LEVEL__" => {
                let opened = self
                    .tokenizer_stack
                    .iter()
                    .filter(|frame| {
                        matches!(
                            frame.frame_type,
                            TokenizerFrameType::SourceFile {
                                physical_source_file_index,
                                ..
                            } if Some(physical_source_file_index) != self.state.command_line_file
                        )
                    })
                    .count();
                let level = u32::try_from(opened.saturating_sub(1)).unwrap_or(u32::MAX);
                let contents = intern_line_number(self.context, self.scratch, level);
                Some(PreprocessorToken {
                    kind: PreprocessorTokenType::Number,
                    contents,
                    source_vectors: token.source_vectors,
                    spacing: TokenSpacing::NONE,
                })
            },
            // Clang's built-in `__FLT_EVAL_METHOD__`: 0, as `<float.h>`'s
            // `FLT_EVAL_METHOD`, since bcc evaluates each floating operation
            // in its type's own format on every target, and refuses the
            // options (`-ffp-eval-method=double`, `-mno-sse`) that would
            // change it. C99: §5.2.4.2.2 paragraph 7, p. 24; PDF p. 36.
            // Clang extension: Clang Language Extensions, "Extensions to
            // specify floating-point flags".
            | "__FLT_EVAL_METHOD__" => Some(PreprocessorToken {
                spacing:        TokenSpacing::NONE,
                kind:           PreprocessorTokenType::Number,
                contents:       self.context.string_cache.intern("0\0"),
                source_vectors: token.source_vectors,
            }),
            | name @ ("__STDC__"
            | "__STDC_VERSION__"
            | "__STRICT_ANSI__"
            | "__STDC_HOSTED__"
            | "__STDC_MB_MIGHT_NEQ_WC__") => {
                // C99 §6.10.8p1. `__STDC_HOSTED__` follows the
                // configured execution environment (§4p6, §5.1.2):
                // 1 by default, 0 with `-ffreestanding`. The version
                // must retain its prescribed long suffix.
                // MB_MIGHT_NEQ_WC permits unequal codes; its 1
                // does not assert that their values differ.
                let spelling = if name == "__STDC_VERSION__" {
                    self.context
                        .configuration
                        .version_macro()
                        .expect("version built-in is registered only when defined")
                } else if name == "__STDC_HOSTED__" && !self.context.configuration.hosted() {
                    "0\0"
                } else {
                    "1\0"
                };
                Some(PreprocessorToken {
                    spacing:        TokenSpacing::NONE,
                    kind:           PreprocessorTokenType::Number,
                    contents:       self.context.string_cache.intern(spelling),
                    source_vectors: token.source_vectors,
                })
            },
            // MSVC extension: `cl`'s and clang-cl's `/Brepro` spell every date
            // and time `"1"`, so that an object does not record when it, or
            // its source, was written. That departs from C99 §6.10.8p1, which
            // asks for the date and time of translation, as a pinned
            // `SOURCE_DATE_EPOCH` does too.
            | "__DATE__" | "__TIME__" | "__TIMESTAMP__"
                if self.context.configuration.literal_one_date_macros() =>
                Some(PreprocessorToken {
                    spacing:        TokenSpacing::NONE,
                    kind:           PreprocessorTokenType::String,
                    contents:       intern_string_literal(self.context, self.scratch, "1"),
                    source_vectors: token.source_vectors,
                }),
            | name @ ("__DATE__" | "__TIME__") => {
                let is_date = name == "__DATE__";
                let source_date_epoch = self.context.configuration.source_date_epoch();
                let timestamp = self.state.translation_timestamp.get_or_insert_with(|| {
                    TranslationTimestamp::new(self.state.arena, source_date_epoch)
                });
                let contents = intern_string_literal(
                    self.context,
                    self.scratch,
                    if is_date {
                        &timestamp.date
                    } else {
                        &timestamp.time
                    },
                );
                Some(PreprocessorToken {
                    spacing: TokenSpacing::NONE,
                    kind: PreprocessorTokenType::String,
                    contents,
                    source_vectors: token.source_vectors,
                })
            },
            // GNU and MSVC extension: GCC manual, "Common Predefined Macros";
            // Microsoft Learn, "Predefined macros". Neither names a time zone
            // for it; Clang's `SOURCE_DATE_EPOCH` pins it, GCC's does not.
            | "__TIMESTAMP__" => {
                let contents = self.source_file_timestamp();
                Some(PreprocessorToken {
                    kind: PreprocessorTokenType::String,
                    contents,
                    source_vectors: token.source_vectors,
                    spacing: TokenSpacing::NONE,
                })
            },
            // In an argument's prescan the operator stays, to be carried
            // out where the replaced argument is rescanned among the
            // tokens around it, as GCC and Clang do: a pragma takes
            // effect at its place in the output (C99 §6.10.3.1p1,
            // §6.10.3.4p1), and a `#` of the replaced argument spells it.
            | "_Pragma" if self.in_prescan() => Some(token),
            // C99 §6.10.9p1: `_Pragma ( string-literal )` runs
            // the destringized literal, retokenized, as the
            // pp-tokens of a `#pragma`, and all four tokens
            // are removed.
            | "_Pragma" => {
                let invocation = self.invocation_location(token);
                let from = invocation.index;
                let outer = self.state.pragma_operator.replace(invocation);
                let operator = self.pragma_operator(token);
                self.expand_pragma_operator(from, operator);
                self.state.pragma_operator = outer;
                None
            },
            | name if super::language_features::LANGUAGE_BUILTINS
                .iter()
                .any(|(spelling, _)| *spelling == name) =>
                self.language_builtin(token),
            | s =>
                unreachable!("Compiler bug: Predefined macro {s:#?} not in PREDEFINED_MACRO_NAMES"),
        }
    }

    /// The literal `__TIMESTAMP__` expands to: when the source file being read
    /// was last modified, in local time and spelled as `asctime` spells it, or
    /// GCC's and Clang's question marks when that cannot be known. `#line`
    /// does not rename the file this asks about. Under Clang and clang-cl a
    /// pinned `SOURCE_DATE_EPOCH` (or `--source-date-epoch`) stands for it,
    /// in UTC, as for `__DATE__` and `__TIME__` (`ExpandBuiltinMacro` in
    /// Clang's `PPMacroExpansion.cpp`); GCC 14 and `cl` keep the file's time.
    fn source_file_timestamp(&mut self) -> StringCacheId {
        let file = self
            .tokenizer_stack
            .iter()
            .rev()
            .find_map(|frame| match frame.frame_type {
                | TokenizerFrameType::SourceFile {
                    physical_source_file_index,
                    ..
                } => Some(physical_source_file_index),
                | _ => None,
            });
        let pinned = match self.context.configuration.compiler_identity() {
            | CompilerIdentity::Clang | CompilerIdentity::ClangCl =>
                self.context.configuration.source_date_epoch(),
            | CompilerIdentity::Gcc | CompilerIdentity::Msvc | CompilerIdentity::Tcc => None,
        };
        let modified = match pinned {
            | Some(seconds) =>
                chrono::DateTime::from_timestamp(seconds, 0).map(|time| time.naive_utc()),
            | None => file.and_then(|file| file_modification_time(self.context, file)),
        };
        let mut spelling = ArenaString::new_in(self.scratch);
        if let Some(modified) = modified {
            write!(spelling, "{}", modified.format("%a %b %e %H:%M:%S %Y"))
                .expect("arena formatting cannot fail");
        } else {
            spelling.push_str("??? ??? ?? ??:??:?? ????");
        }
        intern_string_literal(self.context, self.scratch, &spelling)
    }

    /// Executes the C99 string-form pragma operator, which `cl`'s text writes
    /// back as `operator` says.
    /// C99: §6.10.9p1, p. 161; PDF p. 173.
    fn expand_pragma_operator(&mut self, from: u32, operator: Option<PragmaOperator<'tu>>) {
        _ =
            self.expect_token_preserving_rejected::<true>(
                |_, t| t.kind == PreprocessorTokenType::OpeningParenthesis,
                |_, token| {
                    ControlFlow::Break(PreprocessorError {
                        error_type:
                            PreprocessorErrorType::MissingOpeningParenthesisInPragmaOperator(
                                token.kind,
                            ),
                        source_vectors: token.source_vectors,
                    })
                },
                "parsing pragma operator",
            );

        let Some(string_token) = self.expect_token_preserving_rejected::<true>(
            |_, t| t.kind == PreprocessorTokenType::String,
            |_, token| {
                ControlFlow::Break(PreprocessorError {
                    error_type:     PreprocessorErrorType::MissingStringLiteralInPragmaOperator(
                        token.kind,
                    ),
                    source_vectors: token.source_vectors,
                })
            },
            "parsing pragma operator",
        ) else {
            return;
        };

        let input = Self::prepare_pragma_operator_string(self.context, string_token.contents);

        let at = self.reading_position();
        let tokenizer = take(&mut self.tokenizer);
        // Each operator gets its own identity:
        // diagnostics rendered later must quote this
        // payload, not the most recent one.
        let pragma_string = self
            .context
            .add_synthetic_source_file(Path::new("<pragma string>"), input);
        self.tokenizer = TokenSource::new(self.context, self.scratch, pragma_string, input);
        self.pushed_frames += 1;
        // C99: §6.10.9p1, p. 161; PDF p. 173: its tokens are processed as a
        // directive's, whose operands a text of phase 4 reads as tokens too.
        let in_directive = std::mem::replace(&mut self.state.in_directive, true);
        let operator = operator.map(|operator| operator.with_string(input));
        _ = self.parse_pragma_directive(from, at, operator);
        self.state.in_directive = in_directive;
        if self.tokenizer.next_item(self.context).is_some() {
            let source_vectors = self.current_location();
            self.context.preprocessor_error(PreprocessorError {
                error_type: PreprocessorErrorType::ExtraTokensAfterPragmaOperator,
                source_vectors,
            });
        }
        self.tokenizer = tokenizer;

        _ =
            self.expect_token_preserving_rejected::<true>(
                |_, t| t.kind == PreprocessorTokenType::ClosingParenthesis,
                |_, token| {
                    ControlFlow::Break(PreprocessorError {
                        error_type:
                            PreprocessorErrorType::MissingClosingParenthesisInPragmaOperator(
                                token.kind,
                            ),
                        source_vectors: token.source_vectors,
                    })
                },
                "parsing pragma operator",
            );
    }
}

/// The date and time of translation, spelled as C99 §6.10.8p1 requires.
///
/// C99: §6.10.8 paragraph 1, p. 160; PDF p. 172: `"Mmm dd yyyy"` with a
/// space before a day below 10, and `"hh:mm:ss"`. The values stay constant
/// for the translation unit (§6.10.8 paragraph 3, p. 161; PDF p. 173).
#[derive(Debug)]
pub(super) struct TranslationTimestamp<'pp> {
    date: ArenaString<'pp>,
    time: ArenaString<'pp>,
}

/// When source file `file` was last modified, in local time. Standard input
/// has no file to ask: GCC reads the time of the pipe, which is about now, and
/// Clang's buffer has the Unix epoch.
#[cfg(feature = "native")]
fn file_modification_time(context: &Context<'_>, file: u32) -> Option<NaiveDateTime> {
    let path = context.get_source_file(file);
    let time = if path == Path::new(STDIN_NAME) {
        match context.configuration.compiler_identity() {
            | CompilerIdentity::Clang | CompilerIdentity::ClangCl => SystemTime::UNIX_EPOCH,
            | CompilerIdentity::Gcc | CompilerIdentity::Msvc | CompilerIdentity::Tcc =>
                SystemTime::now(),
        }
    } else {
        context.source_modification_time(path)?
    };
    Some(chrono::DateTime::<Local>::from(time).naive_local())
}

/// Builds without the native host (the explorer's WebAssembly build) have
/// neither files with times nor a clock.
#[cfg(not(feature = "native"))]
fn file_modification_time(_: &Context<'_>, _: u32) -> Option<NaiveDateTime> {
    None
}

/// Spells `value` as a narrow C string literal whose evaluated contents are
/// exactly `value`, passing the spelling to `write` one character at a time.
///
/// C99: §6.4.5 paragraphs 1 and 3, p. 62; PDF p. 74: an `s-char` excludes
/// `"`, `\`, and new-line, which need escape sequences.
pub(in crate::translation_phases::preprocessing) fn spell_string_literal(
    value: &str,
    mut write: impl FnMut(char),
) {
    write('"');
    for c in value.chars() {
        match c {
            | '\\' | '"' => {
                write('\\');
                write(c);
            },
            | '\n' => {
                write('\\');
                write('n');
            },
            | _ => write(c),
        }
    }
    write('"');
}

/// Interns the string literal that [`spell_string_literal`] spells for
/// `value`, building it in `scratch`, which it leaves as it was when nothing
/// else allocated there meanwhile.
fn intern_string_literal(context: &mut Context<'_>, scratch: &Bump, value: &str) -> StringCacheId {
    let mut spelling = ArenaString::new_in(scratch);
    spell_string_literal(value, |c| spelling.push(c));
    context.string_cache.intern(&*spelling)
}

/// Interns the spelling of the number `line`, building it in `scratch`, which
/// it leaves as it was when nothing else allocated there meanwhile. Number
/// spellings carry the trailing NUL that numeric conversion expects.
fn intern_line_number(context: &mut Context<'_>, scratch: &Bump, line: u32) -> StringCacheId {
    let mut spelling = ArenaString::new_in(scratch);
    write!(spelling, "{line}\0").expect("arena formatting cannot fail");
    context.string_cache.intern(&*spelling)
}

impl<'pp> TranslationTimestamp<'pp> {
    /// Spells `source_date_epoch`, seconds since the Unix epoch, in UTC, so
    /// builds can pin the expansion (the CLI takes it from `SOURCE_DATE_EPOCH`,
    /// as GCC and Clang do). Without it, or for seconds that no date can
    /// represent, spells the local time.
    ///
    /// A pinned value stands in for the actual time of translation that
    /// C99 §6.10.8p1 names; that is GCC's and Clang's choice too.
    ///
    /// Builds without the native host (the explorer's WebAssembly build)
    /// have no clock, so they spell the Unix epoch instead of the local time.
    fn new(pp: &'pp Bump, source_date_epoch: Option<i64>) -> Self {
        #[cfg(feature = "native")]
        let now = || Local::now().naive_local();
        #[cfg(not(feature = "native"))]
        let now = || chrono::DateTime::UNIX_EPOCH.naive_utc();
        let time = source_date_epoch
            .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
            .map_or_else(now, |time| time.naive_utc());
        let mut date = ArenaString::new_in(pp);
        let mut clock = ArenaString::new_in(pp);
        write!(date, "{}", time.format("%b %e %Y")).expect("arena formatting cannot fail");
        write!(clock, "{}", time.format("%H:%M:%S")).expect("arena formatting cannot fail");
        Self { date, time: clock }
    }
}

/// The file name `__FILE_NAME__` gives: what follows the last separator, as
/// GCC's `lbasename` takes it, so a name that ends in a separator gives an
/// empty one. Clang's `sys::path::filename` gives `.` there, and `/` for a
/// root. GNU extension: GCC manual, "Common Predefined Macros".
fn last_file_name(file: &Path, identity: CompilerIdentity) -> &Path {
    let bytes = file.as_os_str().as_encoded_bytes();
    let is_separator = |byte: &u8| std::path::is_separator(char::from(*byte));
    let start = bytes.iter().rposition(is_separator).map_or(0, |at| at + 1);
    if start == bytes.len() && start > 0 && identity.rules() == crate::configuration::RuleSet::Clang
    {
        return Path::new(if bytes.iter().all(is_separator) {
            "/"
        } else {
            "."
        });
    }
    // SAFETY: `start` is 0 or follows an ASCII separator, a boundary that
    // `from_encoded_bytes_unchecked` allows.
    Path::new(unsafe { std::ffi::OsStr::from_encoded_bytes_unchecked(&bytes[start..]) })
}
