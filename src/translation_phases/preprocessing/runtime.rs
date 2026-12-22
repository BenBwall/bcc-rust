//! Preprocessor working state keeps macro definitions, opened files,
//! conditionals, and reusable literal storage for the translation unit. While
//! macros are active, an expander also holds a frame stack in a temporary
//! arena. Suspend and resume move the source-file cursors between that stack
//! and the long-lived state, so the temporary arena can be reset without losing
//! the current input position.
//!
//! For an object-like macro, the reader pushes a replacement frame and later
//! pops it to return to the source file. Once enough frames have accumulated
//! and only source-file frames remain, the outer loop suspends the expander,
//! resets its arena, and resumes with the same file cursors.
//!
//! Read [`PreprocessorState`], [`Expander::resume`](super::Expander::resume),
//! and [`Expander::suspend`](super::Expander::suspend) first. Then follow
//! [`Expander::push_tokenizer_frame`](super::Expander::push_tokenizer_frame)
//! and [`Expander::next_parser_token`](super::Expander::next_parser_token). The
//! driving loops and their [`Preprocessor`](super::Preprocessor) and
//! [`Expander`](super::Expander) types live in the parent entry file.
//!
//! Files by role:
//!
//! - Construction and arena lifetimes: `runtime/construction.rs`,
//!   `runtime/lifecycle.rs`, `runtime/expansion_state.rs`.
//! - Input frames and output reading: `runtime/frames.rs`, `runtime/reader.rs`.
//! - Locations, builtins, and macro-use diagnostics: `runtime/location.rs`,
//!   `runtime/builtins.rs`, `runtime/diagnostics.rs`.
//! - Preprocessed-text output (`-E`): where the reader is in its source file,
//!   and the `-dM` listing of the definitions in effect:
//!   `runtime/text_output.rs`.
//! - The opt-in record of what phase 4 did, for the explorer:
//!   `runtime/trace.rs`.
//!
//! C99: translation phases 4-7, §5.1.1.2 paragraph 1 items 4-7, p. 10; PDF p.
//! 22.
//!
//! C99: macro replacement and rescanning, §6.10.3, pp. 151-153; PDF pp.
//! 163-165; §6.10.3.4, p. 155; PDF p. 167.
//!
//! C99: predefined macros, §6.10.8, pp. 160-161; PDF pp. 172-173;
//! pragma operator, §6.10.9, pp. 161-162; PDF pp. 173-174.
//! The frame storage schedules these operations; it does not analyze C syntax.

// Construction and arena lifetimes.
mod construction;
mod expansion_state;
mod lifecycle;

// Input frames and output reading.
mod frames;
mod function_definitions;
mod reader;
mod target_attribute;

// Locations, builtins, and macro-use diagnostics.
mod builtins;
mod diagnostics;
mod location;

// Preprocessed-text output and the phase-4 trace.
mod text_output;
mod trace;

use builtins::TranslationTimestamp;
pub(super) use builtins::spell_string_literal;
pub(super) use diagnostics::MacroDeprecation;
pub(super) use expansion_state::{
    OutputPurpose,
    QueryExpansion,
    RESET_EXPANSIONS_AFTER_FRAMES,
};
use frames::FileFrame;
pub(super) use frames::{
    TokenizerFrame,
    TokenizerFrameType,
};
pub(super) use function_definitions::DefinitionWatch;
pub(super) use lifecycle::Resting;
pub(crate) use text_output::ReadAt;
#[cfg(test)]
pub(super) use trace::TRACE_BYTES;
use trace::Trace;
pub(crate) use trace::{
    TraceEvent,
    Truncated,
};

use super::{
    conditional::ConditionalGroup,
    language_features,
    macro_expansion::MacroDefinition,
    token_conversion::LiteralScratch,
};
use crate::{
    translation_phases::{
        SourceVector,
        pragma_target::TargetRegions,
        preprocessor_tokenizer::{
            LexedFiles,
            TokenSource,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaSet,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// State kept from the start of preprocessing to its end.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent mode of reading or output."
)]
pub(super) struct PreprocessorState<'pp> {
    pub(super) counter:             u64,
    /// Reserved optional-replacement marker, checked by ID on token paths.
    pub(super) va_opt_name:         StringCacheId,
    pub(super) query_depth:         usize,
    pub(super) conditional_queries: bool,
    /// Directives end at their first new-line (C99 §6.10p2).
    pub(super) in_directive:        bool,
    /// Where the `_Pragma` operator whose pragma is running was invoked, the
    /// outermost macro invocation that wrote it included: a warning about
    /// that pragma is reported and asks its settings there, as GCC's does,
    /// since the tokens of its string belong to no file (C99 §6.10.9p1).
    pub(super) pragma_operator:     Option<SourceVector>,
    pub(super) retain_placeholders: bool,
    /// Produce phase 4's tokens for a text of them, unconverted
    /// ([`Context::phase_four_text`](crate::translation_phases::Context::phase_four_text)).
    pub(super) as_text:             bool,
    /// How many files a text of phase 4 has entered by `#include` and not yet
    /// returned from, so that the frames beneath them make no line markers.
    pub(super) text_includes:       u32,
    pub(super) arena:               &'pp Bump,
    /// The files `#pragma once` marked, by
    /// [`Context::file_identity`](crate::translation_phases::Context::file_identity).
    pub(super) once_set:            ArenaSet<'pp, (u64, u64)>,
    /// Every source file read so far, the main file included, by
    /// [`Context::file_identity`](crate::translation_phases::Context::file_identity):
    /// what `#import` does not read again.
    pub(super) entered_files:       ArenaSet<'pp, (u64, u64)>,
    /// The source files `#pragma once` or `#import` marked, by index, which
    /// GCC compares a header read under another name with.
    pub(super) once_files:          ArenaVec<'pp, u32>,
    pub(super) macro_definitions:   ArenaMap<'pp, StringCacheId, MacroDefinition<'pp>>,
    /// A lazy pass has left out the intrinsic headers and watches for the
    /// names they declare (`lazy_headers.rs`).
    pub(super) lazy_watch:          bool,
    /// Implementation-defined pragma markers (C99 §6.10.6p1).
    pub(super) deprecated_macros:   ArenaMap<'pp, StringCacheId, MacroDeprecation<'pp>>,
    /// `#pragma push_macro` saves: each name with its definition then, or
    /// `None` when it was not a macro, most recent last.
    pub(super) pushed_macros:       ArenaVec<'pp, (StringCacheId, Option<MacroDefinition<'pp>>)>,
    /// Every source file opened, including the main file and headers.
    pub(super) lexed_files:         LexedFiles<'pp>,
    /// Source-file frames, outermost first, while no expansion is active.
    /// During an expansion segment they live on the expander's stack and
    /// this vector stays empty, keeping its capacity.
    file_frames:                    ArenaVec<'pp, FileFrame<'pp>>,
    pub(super) command_line_file:   Option<u32>,
    /// The nesting depth of a command-line include while its headers are
    /// read, which `-H` leaves out with it.
    pub(super) unlisted_depth:      Option<usize>,
    /// Provenance of open conditionals is owned because token iteration
    /// compacts temporary preprocessor provenance while groups remain open.
    pub(super) open_conditionals:   ArenaVec<'pp, ConditionalGroup<'pp>>,
    /// Fixed on first use so every `__DATE__` and `__TIME__` agrees.
    translation_timestamp:          Option<TranslationTimestamp<'pp>>,
    /// Storage that string-literal conversion reuses.
    pub(super) literal_scratch:     LiteralScratch<'pp>,
    /// What phase 4 did, when a caller asked for a record of it.
    pub(super) trace:               Option<Trace<'pp>>,
    /// Where each `#include` read its header name, when a caller asked.
    pub(super) header_names:        Option<ArenaVec<'pp, SourceVector>>,
    /// GCC's target pragmas in force, for the feature macros
    /// (`directives/pragma/target.rs`).
    pub(super) target_regions:      TargetRegions<'pp, 'pp>,
    /// The replacement list `1` of the feature macros those pragmas define.
    pub(super) feature_macro_value: Option<TokenSource<'pp>>,
    /// The options GCC has in force for `#pragma GCC optimize`, whose
    /// floating-point and optimization macros it redefines, `None` for the
    /// command line's, and those `push_options` saved
    /// (`directives/pragma/target.rs`).
    pub(super) optimize_current:    Option<crate::configuration::GccOptions>,
    pub(super) optimize_saved:      ArenaVec<'pp, Option<crate::configuration::GccOptions>>,
    /// The severities bcc's warning for an option the pragma permits and
    /// bcc ignores was reported with, a bit each (1 a warning, 2 an
    /// error): the warning comes once per unit and severity.
    pub(super) optimize_ignored:    u8,
    /// Which of the macros `#pragma GCC optimize` redefines hold its own
    /// definition, a bit each in `set_gcc_options`' order: replacing one of
    /// those is no redefinition of the program's.
    pub(super) optimize_owned:      u16,
    /// Where the file-scope function definitions end, which put the command
    /// line's options back in force for GCC while a pragma's are
    /// (`function_definitions.rs`).
    pub(super) definitions:         DefinitionWatch,
    /// How far the output tokens have spelled a GCC `target` attribute,
    /// which declares GCC's builtins of its extensions
    /// (`target_attribute.rs`,
    /// [`Context::gcc_declared_isa`](crate::translation_phases::Context::gcc_declared_isa)).
    pub(super) target_attribute:    target_attribute::TargetAttributeWatch,
}
