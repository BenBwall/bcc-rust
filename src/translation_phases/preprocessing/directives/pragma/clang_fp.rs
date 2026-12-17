//! Clang's `#pragma clang fp option(value) ...`, read under Clang's rules.
//! bcc carries the pragma out for the whole translation unit rather than
//! for the block it stands in, so it applies only what can be applied that
//! way without fusing, reassociating or approximating where the program
//! asked for exact results:
//!
//! - `contract(off)` and `contract(on)` take the permission to contract from
//!   every floating operation of the unit, whatever `-ffp-contract=` and
//!   `-ffast-math` gave (Clang honours the pragma under `fast` too);
//!   `contract(fast)` only permits contraction, which bcc may leave undone.
//! - `reassociate(off)` and `reciprocal(off)` take those permissions from the
//!   unit; `on` only permits.
//! - `exceptions(ignore)` and `eval_method(source)` are what bcc does; the
//!   stricter exception modes and the wider evaluation methods would change
//!   results bcc does not produce, so they are ignored with a warning.
//!
//! Clang: `clang/lib/Parse/ParsePragma.cpp`, `PragmaFPHandler`.
//! C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
//! PDF p. 171; contracted expressions, §6.5 paragraph 8, p. 68; PDF p. 80.

use super::super::super::{
    Expander,
    errors::{
        PreprocessorError,
        PreprocessorErrorType,
    },
};
use crate::{
    translation_phases::preprocessor_tokenizer::PreprocessorTokenType,
    util::bump::ArenaVec,
};

impl Expander<'_, '_, '_, '_> {
    /// Carries out the `#pragma clang fp` whose `fp` comes next, up to and
    /// including its new-line.
    pub(in crate::translation_phases::preprocessing::directives) fn pragma_clang_fp(&mut self) {
        let mut tokens = ArenaVec::new_in(self.scratch);
        while let Some(token) = Self::next_ignore_whitespace(&mut self.tokenizer, self.context) {
            if token.kind == PreprocessorTokenType::Newline {
                break;
            }
            tokens.push(token);
        }
        // `fp`, then `name ( value )` repeated.
        for clause in tokens.get(1..).unwrap_or_default().chunks(4) {
            let [name, open, value, close] = clause else {
                break;
            };
            if open.kind != PreprocessorTokenType::OpeningParenthesis
                || close.kind != PreprocessorTokenType::ClosingParenthesis
            {
                break;
            }
            let name_text = self.context.string_cache.at(name.contents);
            let value_text = self.context.string_cache.at(value.contents);
            let not_applied = match (name_text, value_text) {
                | ("contract", "off" | "on") => {
                    self.context.fp_pragmas.no_contraction = true;
                    false
                },
                | ("reassociate", "off") => {
                    self.context.fp_pragmas.no_reassociation = true;
                    false
                },
                | ("reciprocal", "off") => {
                    self.context.fp_pragmas.no_reciprocals = true;
                    false
                },
                | ("exceptions", "maytrap" | "strict") | ("eval_method", "double" | "extended") =>
                    true,
                | _ => false,
            };
            if not_applied {
                let option = self.context.diagnostic_text(name_text);
                let setting = self.context.diagnostic_text(value_text);
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::ClangFpPragmaNotApplied(option, setting),
                    source_vectors: name.source_vectors,
                });
            }
        }
    }
}
