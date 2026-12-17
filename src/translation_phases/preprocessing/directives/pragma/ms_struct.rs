//! Clang's `#pragma ms_struct on|off|reset`, read under the Clang
//! identities only. `on` gives every structure and union defined after it
//! the bit-field layout the `ms_struct` attribute asks for, and `off` or
//! `reset` the command line's again (`-m[no-]ms-bitfields`, or the
//! target's); the layout pragma crosses into semantic analysis by
//! output-token ordinal (`pragma_comment.rs`), which reads it where a
//! record's definition begins, as Clang's `Sema::ActOnTag` adds the
//! attribute there (`AddMsStructLayoutForRecord`). The operand is
//! macro-replaced, as Clang's handler lexes it; anything else is ignored
//! with Clang's warning. GCC on the targets bcc has knows no such pragma.
//!
//! Clang: `clang/lib/Parse/ParsePragma.cpp`, `PragmaMSStructHandler`.
//! C99: implementation-defined pragma behavior, §6.10.6 paragraph 1, p. 159;
//! PDF p. 171; bit-field allocation, §6.7.2.1 paragraph 10, p. 102;
//! PDF p. 114.

use super::super::super::{
    Expander,
    errors::{
        PreprocessorError,
        PreprocessorErrorType,
    },
};
use crate::{
    translation_phases::{
        pragma_comment::LayoutPragma,
        preprocessor_tokenizer::PreprocessorToken,
    },
    util::bump::ArenaVec,
};

impl Expander<'_, '_, '_, '_> {
    /// Carries out the `#pragma ms_struct` whose `ms_struct` is `pragma`, up
    /// to and including its new-line.
    pub(in crate::translation_phases::preprocessing::directives) fn pragma_ms_struct(
        &mut self,
        pragma: PreprocessorToken,
    ) {
        let mut tokens = ArenaVec::new_in(self.scratch);
        let (end, _) =
            self.expand_pragma_line(pragma.source_vectors, |_, token| tokens.push(token));
        let state = tokens
            .first()
            .filter(|token| token.kind.is_identifier())
            .and_then(|token| match self.context.string_cache.at(token.contents) {
                | "on" => Some(Some(true)),
                | "off" | "reset" => Some(None),
                | _ => None,
            });
        let problem = match (state, tokens.as_slice()) {
            | (None, [first, ..]) => Some((false, first.source_vectors)),
            | (None, []) => Some((false, end.unwrap_or(pragma.source_vectors))),
            | (Some(_), [_, extra, ..]) => Some((true, extra.source_vectors)),
            | (Some(_), _) => None,
        };
        if let Some((extra_tokens, source_vectors)) = problem {
            self.context.preprocessor_error(PreprocessorError {
                error_type: PreprocessorErrorType::MsStructPragma { extra_tokens },
                source_vectors,
            });
            return;
        }
        // On MinGW, bcc's Microsoft bit-field layout follows GCC, where
        // Clang's `ms_struct` layout differs, so the pragma is not carried
        // out there; it says so when it would have changed a layout.
        if self.context.configuration.target() == crate::target::Target::WindowsGnu {
            if state == Some(Some(true)) && self.context.configuration.ms_bitfields() == Some(false)
            {
                self.context.preprocessor_error(PreprocessorError {
                    error_type:     PreprocessorErrorType::MsStructPragmaNotApplied,
                    source_vectors: pragma.source_vectors,
                });
            }
            return;
        }
        if let Some(ms_bitfields) = state {
            let source = self.context.retain_token_source(pragma.source_vectors);
            self.context.layout_pragmas.push(LayoutPragma {
                position: self.context.preprocessed_tokens,
                ms_bitfields,
                ms_struct: Some(source),
            });
        }
    }
}
