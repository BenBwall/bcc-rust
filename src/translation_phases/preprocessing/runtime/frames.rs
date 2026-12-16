//! Push and pop source-file and macro-replacement frames.
//!
//! C99: translation phase 4, §5.1.1.2 paragraph 1 item 4, p. 10; PDF p. 22;
//! includes, §6.10.2 paragraphs 2-3, pp. 149-150; PDF pp. 161-162;
//! macro invocations, §6.10.3 paragraphs 9-11, p. 152; PDF p. 164;
//! rescanning, §6.10.3.4 paragraph 1, p. 155; PDF p. 167.
//! Directive handlers and replacement operators decide which frames to push.

use std::{
    fmt::Debug,
    mem::take,
};

use super::super::{
    Expander,
    PreprocessorError,
    PreprocessorErrorType,
    macro_expansion::{
        FunctionLikeMacroArgument,
        MacroArguments,
        MacroDefinition,
    },
};
use crate::{
    translation_phases::{
        ArgumentSubstitution,
        SourceVector,
        TextEvent,
        TextEventKind,
        preprocessor_tokenizer::{
            TokenSource,
            TokenSpacing,
        },
    },
    util::string_cache::StringCacheId,
};

impl<'x> Expander<'_, '_, '_, 'x> {
    pub(in crate::translation_phases::preprocessing) fn push_tokenizer_frame(
        &mut self,
        frame: TokenizerFrame<'x>,
    ) {
        // The includer's frame is gone when the tail of an `#include` ran to
        // the end of the input without a newline (`#include "a.h" x` at the
        // end of the main file): its exhausted tokenizer needs no saving,
        // and the header is still read, as in GCC and Clang.
        if let Some(parent) = self.tokenizer_stack.last_mut() {
            parent.tokenizer = take(&mut self.tokenizer);
        }
        self.tokenizer = frame.tokenizer.clone();
        self.tokenizer_stack.push(frame);
        self.pushed_frames += 1;
    }

    /// Pops the innermost frame. Popping a source file reports the
    /// conditionals it left open: each file passes through phase 4 on its
    /// own, so its `if-section`s close within it, as GCC and Clang require.
    ///
    /// C99: §5.1.1.2 paragraph 1 item 4, p. 10; PDF p. 22, and the
    /// `if-section` grammar of §6.10 paragraph 1, p. 145; PDF p. 157.
    pub(in crate::translation_phases::preprocessing) fn pop_tokenizer_frame(&mut self) {
        let frame = self.tokenizer_stack.pop();
        let was_source_file = matches!(
            frame,
            Some(TokenizerFrame {
                frame_type: TokenizerFrameType::SourceFile { .. },
                ..
            })
        );
        if let Some(TokenizerFrame {
            frame_type:
                TokenizerFrameType::SourceFile {
                    conditional_base,
                    physical_source_file_index,
                    ..
                },
            ..
        }) = frame
        {
            // File-local openings are owned copies, so their provenance
            // survives preprocessor-arena compaction. Macro frame pops
            // leave conditional state untouched. They are reported in the
            // reading of the file that ends, before its includer resumes.
            let base = conditional_base.min(self.state.open_conditionals.len());
            for vectors in self.state.open_conditionals.split_off(base) {
                let source_vectors = self.context.push_source_vectors(vectors.source);
                self.context.preprocessor_error(PreprocessorError {
                    error_type: PreprocessorErrorType::MoreIfDirectivesThanEndifDirectives,
                    source_vectors,
                });
            }
            self.context.leave_source_file(physical_source_file_index);
        }
        if let Some(last) = self.tokenizer_stack.last() {
            self.tokenizer = last.tokenizer.clone();
        }
        if was_source_file && self.state.text_includes > 0 {
            self.state.text_includes -= 1;
            self.record_text_return();
        }
    }

    /// Records for a text of phase 4 that the reader returned from an included
    /// file to the one that names it, on the line after the `#include`.
    #[inline(never)]
    fn record_text_return(&mut self) {
        if let Some((file, position)) = self.reading_position() {
            self.context.text_events.push(TextEvent {
                position: self.context.preprocessed_tokens,
                file,
                line: position.line + 1,
                kind: TextEventKind::FileReturned,
            });
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub(in crate::translation_phases::preprocessing) struct TokenizerFrame<'a> {
    pub(in crate::translation_phases::preprocessing) frame_type: TokenizerFrameType<'a>,
    pub(in crate::translation_phases::preprocessing) tokenizer:  TokenSource<'a>,
}

/// What a frame of the tokenizer stack reads.
#[derive(Debug, PartialEq, Clone)]
pub(in crate::translation_phases::preprocessing) enum TokenizerFrameType<'a> {
    /// Tokens replayed ahead of the frame below: the remainder of a
    /// boundary-crossing macro call, rejected lookahead, the result of
    /// `##` operators, or the output of a builtin query or `#embed`, or a
    /// macro-replaced argument substituted for its parameter.
    Rescan {
        /// The substitution, when the tokens are a substituted argument.
        ///
        /// C99: §6.10.3.1 paragraph 1, p. 153; PDF p. 165.
        argument:      Option<ArgumentSubstitution>,
        /// The padding its end brings, for a text of phase 4.
        end:           TokenSpacing,
        /// The substitution of each token by its place in the replay, for
        /// tokens that `##` operators formed, where an argument operand's
        /// own tokens keep theirs and a token that pasting formed has none,
        /// and for what a macro call collected across a replacement list
        /// leaves of a parameter's replacement.
        ///
        /// C99: §6.10.3.1 paragraph 1, p. 153; PDF p. 165; §6.10.3.3
        /// paragraph 2, p. 154; PDF p. 166.
        substitutions: Option<&'a [Option<ArgumentSubstitution>]>,
    },
    /// Already collected query arguments, replayed without macro replacement
    /// until their enclosing embed parameter is evaluated.
    /// C23: §6.10.4.2p3, p. 174; PDF p. 187.
    DeferredQuery,
    /// A source file, the main file or one named by `#include`.
    ///
    /// C99: §6.10.2 paragraphs 2-3, pp. 149-150; PDF pp. 161-162.
    SourceFile {
        /// Caller groups below this depth cannot be modified by this file.
        conditional_base:           usize,
        /// Physical file identity, unaffected by #line.
        physical_source_file_index: u32,
        /// Configured search entry for this opening; local, absolute and main
        /// files have none. GNU `#include_next` continues from this origin.
        include_search_index:       Option<usize>,
    },
    /// The replacement list of an object-like macro being rescanned.
    ///
    /// C99: §6.10.3 paragraph 9, p. 152; PDF p. 164.
    ObjectLikeMacroInvocation {
        name:           StringCacheId,
        invocation:     SourceVector,
        invocation_end: SourceVector,
        /// Spelling before replacement, for nested expansion notes.
        spelling:       SourceVector,
        /// The replacement was read to its end by a call that closes beyond
        /// it, so `name` is no longer being replaced (see
        /// `MacroCallCursor::commit`).
        released:       bool,
    },
    /// The replacement list of a function-like macro, with the arguments
    /// that its parameters stand for.
    ///
    /// C99: §6.10.3 paragraphs 10-11, p. 152; PDF p. 164.
    FunctionLikeMacroInvocation {
        invocation:     SourceVector,
        invocation_end: SourceVector,
        name:           StringCacheId,
        arguments:      MacroArguments<'a>,
        is_variadic:    bool,
        /// Spelling before replacement, for nested expansion notes.
        spelling:       SourceVector,
        /// As for object-like replacements.
        released:       bool,
    },
    /// The tokens of one argument, read where its parameter is substituted.
    ///
    /// C99: §6.10.3.1 paragraph 1, p. 153; PDF p. 165.
    FunctionLikeMacroArgument {
        argument:            &'a FunctionLikeMacroArgument<'a>,
        /// The parenthesis depth within an argument read from its invocation,
        /// or `None` for a replayed operand, which ends with its tokens.
        paren_depth:         Option<usize>,
        has_generated_token: bool,
        /// As for macro replacements: a call read past the argument's end,
        /// so its disabled names no longer apply to later tokens.
        released:            bool,
        /// The argument stands, as written, for a `##` operand of the
        /// replacement list below, and is rescanned with that list: a name
        /// read from it, or from a replacement it invokes, is disabled where
        /// the argument was read or where the list is (C99 §6.10.3.3
        /// paragraph 2, p. 154; PDF p. 166; §6.10.3.4 paragraphs 1-2,
        /// p. 155; PDF p. 167). A prescanned argument is replaced where it
        /// was read alone.
        operand:             bool,
        /// The padding its end brings, for a text of phase 4.
        end:                 TokenSpacing,
        /// The substitution of a `##` operand read in place, whose tokens
        /// besides the pasted ones are output as they are; `None` for an
        /// argument read to be prescanned or replaced.
        substitution:        Option<ArgumentSubstitution>,
    },
}

// Frames, the arguments they share, and macro definitions live in arenas,
// which run no destructors, so none of them may own other memory.
const _: () = {
    assert!(
        !std::mem::needs_drop::<TokenizerFrame<'static>>(),
        "tokenizer frames must not own memory outside their arena"
    );
    assert!(
        !std::mem::needs_drop::<MacroDefinition<'static>>(),
        "macro definitions must not own memory outside their arena"
    );
};

/// A source-file frame kept while no expansion is active.
#[derive(Debug)]
pub(super) struct FileFrame<'pp> {
    pub(super) conditional_base:           usize,
    pub(super) physical_source_file_index: u32,
    pub(super) include_search_index:       Option<usize>,
    pub(super) tokenizer:                  TokenSource<'pp>,
}
