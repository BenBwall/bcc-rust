//! [`Context`] holds the configuration, source files, interned strings,
//! literal values, source ranges, and pending diagnostics for one translation
//! unit. Its stores outlive the phases that use them. Token locations are
//! copied from temporary preprocessing storage before that storage is
//! compacted.
//!
//! For a macro that expands to `2`, the lexer records its definition's source
//! range. Preprocessing also records the invocation site. Retaining the output
//! token's range keeps both locations available to later diagnostics.
//!
//! Read [`Context`], [`Context::with_configuration`], and
//! [`Context::retain_token_source`]. Then follow [`Context::read_source_file`]
//! and [`Context::parser_error`] for source loading and diagnostic reporting.
//!
//! Files by role:
//! - Setup: `construction.rs`.
//! - Source storage: `source_files.rs`, `source_text.rs`.
//! - Provenance: `source_vectors.rs`, `expansion_sites.rs`, `merge_anchors.rs`.
//! - Include stacks and function spans for diagnostics: `source_map.rs`.
//! - Segmented storage: `segmented_vec.rs`.
//! - Phase results: `diagnostics.rs`, `diagnostic_pragmas.rs`, `literals.rs`.
//! - Context fixtures: `tests.rs`.
//!
//! C99: shared storage for translation phases 1-7, §5.1.1.2 paragraph 1,
//! pp. 9-10; PDF pp. 21-22. Diagnostics: §5.1.1.3 paragraph 1, p. 11;
//! PDF p. 23. Each phase remains responsible for its language rules.

// Context construction
mod construction;

// Source files
mod source_files;
mod source_text;

// Provenance storage
mod expansion_sites;
mod fix_it_places;
mod merge_anchors;
mod segmented_vec;
mod source_map;
mod source_vectors;

// Literals and diagnostics
mod declared_isa;
mod diagnostic_pragmas;
mod diagnostics;
mod literals;

use std::path::Path;

pub(crate) use diagnostic_pragmas::GroupPragma;
use diagnostics::ErrorReading;
pub(crate) use diagnostics::{
    DiagnosticPhase,
    StoppingPhase,
};
pub(crate) use expansion_sites::ArgumentSubstitution;
use expansion_sites::ExpansionSites;
pub(crate) use fix_it_places::FixItPlacement;
use rustc_hash::FxBuildHasher;
pub(crate) use source_files::{
    FileSystem,
    STDIN_NAME,
};
use source_map::SourceMap;
pub(crate) use source_map::{
    Inclusion,
    ReadingPosition,
};
use source_text::SourceText;

#[cfg(test)]
use super::provenance::SourcePosition;
use super::{
    TranslationError,
    provenance::{
        SourceVector,
        SourceVectorStack,
        SourceVectors,
    },
};
use crate::{
    configuration::CompilerConfiguration,
    translation_phases::{
        preprocessing::LiteralUnit,
        preprocessor_tokenizer::OutputSpacing,
    },
    util::{
        bump::{
            ArenaMap,
            ArenaQueue,
            ArenaVec,
            Bump,
        },
        dedup_arena::DedupArena,
        region_vec::RegionVec,
        string_cache::{
            StringCache,
            StringCacheId,
        },
    },
};

/// What a text of phase 4 writes between two tokens.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TextEvent<'tu> {
    /// Its output-token ordinal ([`Context::preprocessed_tokens`] before
    /// the next token).
    pub(crate) position: usize,
    /// The source file being read and the line the reader was on.
    pub(crate) file:     u32,
    pub(crate) line:     u32,
    pub(crate) kind:     TextEventKind<'tu>,
}

/// One kind of [`TextEvent`].
#[derive(Clone, Copy, Debug)]
pub(crate) enum TextEventKind<'tu> {
    /// A pragma, written back where it was: `#pragma` and its tokens as
    /// spelled, each run of white space as one space.
    /// C99: §6.10.6 paragraph 1, p. 159; PDF p. 171.
    Pragma(&'tu str),
    /// The pragma of a `_Pragma` or `__pragma` operator, which `cl`'s text
    /// keeps where the operator stood, among the tokens of its line:
    /// `__pragma(` and the pragma's text, `_Pragma`'s literal destringized
    /// as written, then `)`. `column` is where the operator is, and
    /// `spacing` how it is separated from the token before it, as for a
    /// token. Recorded under the `cl` identity only.
    /// Microsoft Learn, "Pragma directives and the __pragma keyword".
    /// C99: §6.10.9 paragraph 1, p. 161; PDF p. 173.
    PragmaOperator {
        text:    &'tu str,
        column:  u32,
        spacing: OutputSpacing,
    },
    /// An `#include` opened `file`.
    /// C99: §6.10.2 paragraph 3, p. 149; PDF p. 161.
    FileEntered,
    /// The reader returned to `file` from one it had included.
    FileReturned,
    /// The reader reached the `#include` on `line` of `file`, which `cl`'s
    /// text gives the included file's line marker. Recorded under the `cl`
    /// identity, whose text has a line for each source line, only.
    IncludeLine,
    /// The conditional directive on `line` of `file` ended a group: an
    /// `#endif`, or an `#elif` that takes its group after a skipped one.
    /// `cl`'s text replaces it with a line marker for the next line.
    /// Recorded under the `cl` identity only.
    /// C99: §6.10.1 paragraph 6, p. 149; PDF p. 161.
    ConditionalEnded,
    /// A fatal error, a missing header (C1083) or `#error` (C1189), at which
    /// `cl` stops its text. Recorded under the `cl` identity only.
    Stopped,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent fact about the translation unit's input."
)]
pub(crate) struct Context<'tu> {
    tu: &'tu Bump,
    pub(crate) configuration: CompilerConfiguration,
    pub(crate) preprocessing_options: &'tu [crate::configuration::PreprocessingOption<'tu>],
    /// What the compiler being mimicked says about its command line with
    /// the unit's diagnostics.
    pub(crate) command_line: crate::diagnostics::CommandLineDiagnostics<'tu>,
    /// The library functions code generation may treat as builtins.
    pub(crate) library_builtins: crate::configuration::LibraryBuiltins<'tu>,
    /// What code generation may assume where C leaves the behaviour of
    /// pointers undefined.
    pub(crate) code_assumptions: crate::target::CodeAssumptions,
    /// A `#pragma STDC FENV_ACCESS ON` was read: somewhere in the unit the
    /// program may test the floating exception flags or run under another
    /// rounding mode. Lowering tells the module, whose optimizer then keeps
    /// every floating operation where and as it is written in the whole
    /// unit; semantic analysis follows each pragma's extent
    /// ([`Self::fenv_pragmas`]).
    /// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199.
    pub(crate) fenv_access: bool,
    /// What the unit's floating-point pragmas take away from every floating
    /// operation ([`crate::configuration::CompilerConfiguration::contract_flags`]).
    pub(crate) fp_pragmas: crate::configuration::FpPragmas,
    /// Whether a `#pragma STDC FENV_ROUND` names a constant mode, so that
    /// lowering brackets operations (`lowering/static_rounding.rs`).
    pub(crate) fenv_round: bool,
    /// Whether such a pragma naming a mode other than to nearest has been
    /// read: from then on a standard floating constant out of its type's
    /// range to nearest is reported by semantic analysis, which knows the
    /// mode it is converted in ([`Self::deferred_float_ranges`]).
    pub(crate) fenv_round_directed: bool,
    /// The places (source file and offset of their first spelling) of the
    /// floating constants whose range diagnostic waits for semantic
    /// analysis.
    pub(crate) deferred_float_ranges: crate::util::bump::ArenaSet<'tu, (u32, usize)>,
    /// Each `#pragma STDC FENV_ACCESS` and `FENV_ROUND`, in order, placed
    /// by the parser.
    pub(crate) fenv_pragmas: ArenaVec<'tu, super::pragma_fenv::FenvPragma>,
    /// The state each compound statement with such a pragma sets.
    pub(crate) fenv_blocks: super::pragma_fenv::FenvBlocks<'tu>,
    /// The rounding direction a file-scope `#pragma STDC FENV_ROUND` sets
    /// for each function definition in its scope, by the address of the
    /// definition's syntax node; semantic analysis records it for lowering.
    pub(crate) fenv_functions: ArenaMap<'tu, usize, super::pragma_fenv::RoundingDirection>,
    /// The expressions of static initializers semantic analysis evaluated
    /// in the scope of such a pragma, by address, with its direction:
    /// lowering converts their values to the objects' formats in it.
    pub(crate) fenv_initializers: ArenaMap<'tu, usize, super::pragma_fenv::RoundingDirection>,
    /// The source is already preprocessed (GCC's `-fpreprocessed`): no
    /// macro is replaced, and only line markers, `#pragma`, `#ident` and
    /// `#sccs` take effect; `#define` and `#undef` are read but, with
    /// replacement off, change nothing.
    pub(crate) preprocessed_input: bool,
    /// Phase 4 runs for a text of its tokens, as `-E` prints it; set before
    /// the preprocessor is made. Adjacent string literals stay apart, which
    /// phase 6 would concatenate, and phases 5 and 7 neither decode nor
    /// check a token: each keeps its spelling, so a character no C token
    /// starts with, a number that is no constant or an escape C does not
    /// define passes through unreported, and a `'` or `"` that closes on no
    /// line keeps the rest of its line with a warning, as in GCC's and
    /// Clang's `-E`.
    /// C99: §5.1.1.2 paragraph 1 items 3-7, p. 10; PDF p. 22.
    pub(crate) phase_four_text: bool,
    /// A source file held malformed UTF-8, whose bytes its text carries as
    /// [`crate::util::raw_bytes`] stand-ins; only then are they bytes.
    pub(crate) raw_source_bytes: bool,
    /// The presumed names line markers with flag 1 entered from, innermost
    /// last: a flag-2 marker returns to the last of them.
    pub(crate) line_marker_includers: ArenaVec<'tu, StringCacheId>,
    /// Where GCC ignores a line marker for its nesting: a flag-2 marker that
    /// names a file other than the one the matching flag-1 marker entered
    /// from, or returns from none, until the next line marker of that
    /// physical file, as (physical file, start, end) byte offsets. Between
    /// them GCC stays where it was (in a system header, say) while bcc
    /// follows the marker; GCC's attribute order leaves declarations there
    /// alone (`emission/noreturn/gcc_order.rs`).
    pub(crate) misnested_markers: ArenaVec<'tu, (u32, usize, usize)>,
    /// Each `#include` that entered a header, in order, with its nesting
    /// depth (1 for a header the main file includes), when recorded for
    /// GCC's `-H` or `cl /showIncludes`. An inclusion whose include guard
    /// is already defined, which GCC and Clang do not read again, is left
    /// out.
    pub(crate) include_entries: Option<ArenaVec<'tu, IncludeEntry>>,
    /// The header read before the main file and the `-include` files, as
    /// GCC on a glibc target reads `<stdc-predef.h>` (its
    /// `TARGET_C_PREINCLUDE`) when hosted and searching the standard
    /// directories: it defines `__STDC_IEC_559__` and `__STDC_ISO_10646__`,
    /// which the C library knows to be true. `None` when there is none.
    pub(crate) preinclude: Option<&'tu str>,
    /// Whether a header that cannot be found is taken to be generated
    /// later, as GCC's `-MG` takes it: it is no error, and the dependency
    /// rules list it as written.
    pub(crate) missing_headers_generated: bool,
    /// The headers [`Self::missing_headers_generated`] took to be
    /// generated, each interned as written, with whether its name was a
    /// `<...>` one.
    pub(crate) generated_headers: ArenaVec<'tu, (u32, bool)>,
    /// Where included files and `#embed` resources are found and read:
    /// the host's file system for the command line, only in-memory files
    /// for the explorer.
    pub(crate) file_system: FileSystem<'tu>,
    /// Output-token ordinals preserve directive order across includes/macros.
    pub(crate) preprocessed_tokens: usize,
    pub(crate) pack_pragmas: ArenaVec<'tu, super::pragma_pack::PackPragma<'tu>>,
    /// The names `#pragma weak` makes weak, which semantic analysis keeps
    /// out of the values Clang's evaluator folds, each with its output-token
    /// ordinal ([`Self::preprocessed_tokens`] before the next token) and
    /// where the pragma spells it.
    pub(crate) weak_pragmas: ArenaVec<'tu, (usize, StringCacheId, SourceVectors)>,
    /// Under the GCC identity on an x86 target, the ISA extensions whose
    /// builtins GCC has declared, each set from the output-token ordinal
    /// it starts at, growing: the command line's from 0, and more after
    /// each `#pragma GCC target` and `target` attribute that enables more
    /// ([`crate::target::DeclaredIsa`]). Empty under the other identities.
    pub(crate) gcc_declared_isa: ArenaVec<'tu, (usize, crate::target::DeclaredIsa)>,
    /// Each `#pragma weak NAME = TARGET`, which semantic analysis turns into
    /// a weak alias.
    pub(crate) weak_alias_pragmas: ArenaVec<'tu, WeakAliasPragma>,
    /// A pragma the identity's compiler hands to its parser was read,
    /// which keeps a translation unit that declares nothing from being
    /// empty.
    pub(crate) pragma_content: bool,
    /// The parser has started: an extension diagnostic now reports syntax
    /// or semantics of translation phase 7 rather than the preprocessor's.
    pub(crate) parsing_started: bool,
    /// Whether `<immintrin.h>` includes the AVX-512 headers, or this is a
    /// lazy pass that watches for their names
    /// (`preprocessing/lazy_headers.rs`).
    pub(crate) intrinsic_headers: super::preprocessing::IntrinsicHeaders,
    /// A phase stopped early because the errors it queued reached the error
    /// limit ([`Self::stop_at_error_limit`]), so the reporter ends the
    /// diagnostics with the limit's message even if errors it folds leave
    /// it short of the stopping error.
    pub(crate) stopped_at_error_limit: bool,
    /// The preprocessor ended the parser's input early because its own
    /// errors reached the error limit ([`Self::stop_at_error_limit`]): the
    /// parser still reads the tokens it produced, whose diagnostics the
    /// reporter places among the preprocessor's.
    pub(crate) input_cut_at_error_limit: bool,
    /// The queue length at which the preprocessor's errors reached the
    /// error limit after it had handed tokens on; what it queues later is
    /// dropped before parsing ([`Self::drop_diagnostics_past_error_limit`]).
    error_limit_queue_cut: Option<usize>,
    /// The preprocessor's diagnostics after the error limit were dropped.
    pub(crate) diagnostics_dropped_at_error_limit: bool,
    /// The distinct places of the queued errors, which bound from below the
    /// errors the reporter writes ([`Self::stop_at_error_limit`]).
    error_places: diagnostics::ErrorPlaces<'tu>,
    /// What `#pragma GCC diagnostic` and `#pragma clang diagnostic` changed.
    diagnostic_pragmas: diagnostic_pragmas::DiagnosticPragmas<'tu>,
    /// The pragmas a text of phase 4 ([`Self::phase_four_text`]) writes back
    /// where they were and the files it enters and leaves, in order.
    pub(crate) text_events: ArenaVec<'tu, TextEvent<'tu>>,
    /// Each opening of a source file and the function definitions, for the
    /// include stacks and function names GCC and Clang print.
    pub(crate) source_map: SourceMap<'tu>,
    /// GCC's `#pragma scalar_storage_order` directives, in order, under the
    /// GCC identity only.
    pub(crate) storage_order_pragmas:
        ArenaVec<'tu, super::pragma_storage_order::StorageOrderPragma>,
    /// The pragmas that give functions a `target` attribute, in order: GCC's
    /// under the GCC identity, Clang's under Clang's rules.
    pub(crate) target_pragmas: ArenaVec<'tu, super::pragma_target::TargetPragma<'tu>>,
    /// The bit-field layouts TCC's `#pragma comment(option, "...")` sets,
    /// in order, under the TCC identity only.
    pub(crate) layout_pragmas: ArenaVec<'tu, super::pragma_comment::LayoutPragma>,
    pub(crate) source_vectors: SourceVectorStack,
    parser_token_vectors: RegionVec<SourceVector>,
    retained_vectors: RegionVec<SourceVector>,
    pub(crate) string_cache: StringCache<'tu>,
    /// Where the long parenthesized groups of attribute tokens close, which
    /// semantic analysis records as it reads attribute specifiers.
    pub(crate) attribute_groups: super::semantic_analysis::AttributeGroups<'tu>,
    pub(crate) canonical_identifiers: ArenaMap<'tu, StringCacheId, StringCacheId>,
    /// Where `-Wdangling-else` reports about each statement that can hold a
    /// nested `if`, by the statement's address.
    dangling_else_sites: ArenaMap<'tu, usize, SourceVectors>,
    literal_values: DedupArena<'tu, &'tu [LiteralUnit], FxBuildHasher>,
    /// Sparse endpoints follow their source arena's lifetime.
    expansion_sites: [ExpansionSites<'tu>; 3],
    /// Where the outermost macro invocation that produced a token begins and
    /// ends, keyed by the token's first vector. Unlike the endpoints, these
    /// last for the whole translation unit, so semantic diagnostics can use
    /// them.
    expansion_starts: [ExpansionSites<'tu>; 3],
    /// Where the `##` that formed a token is written in its macro's
    /// replacement list, keyed by the token's first vector, for as long as
    /// the invocation starts last.
    paste_sites: [ExpansionSites<'tu>; 3],
    /// The tokens that follow a comment GCC takes for a `fallthrough`
    /// statement, by their first vector in each source arena, in order
    /// (`preprocessor_tokenizer/scanning/fallthrough.rs`).
    fallthrough_marks: [ArenaVec<'tu, u32>; 3],
    ignore_tokenizer_errors: bool,
    /// Phase 4 is skipping a conditional group, whose lines it reads only
    /// for conditional directives (C99 §6.10.1p6).
    pub(crate) skipping_group: bool,
    pub(super) pending_errors: ArenaQueue<'tu, TranslationError<'tu>>,
    /// The stretch of source the preprocessor was reading when it queued a
    /// diagnostic, by the diagnostic's range in each source arena: which
    /// reading of a file read more than once the diagnostic is in, and how
    /// far its output had come ([`ErrorReading`]). Like the ranges, they
    /// follow their arena's lifetime.
    error_readings: [ArenaMap<'tu, SourceVectors, ErrorReading>; 3],
    /// How many leading pending errors have had their reading recorded in
    /// `error_readings`.
    recorded_errors: usize,
    suppressed_errors: usize,
    /// Error-severity diagnostics already taken from `pending_errors`.
    drained_errors: usize,
    /// Every diagnostic taken from `pending_errors` so far, suppressed ones
    /// included: the queue position, counted from the first diagnostic of
    /// the unit, of the next one taken.
    popped_errors: usize,
    /// The queue positions, counted as `popped_errors` counts them, at which
    /// parsing and then semantic analysis began to queue diagnostics
    /// ([`Self::begin_diagnostic_phase`]).
    diagnostic_phase_starts: [usize; 2],
    /// Counts each change to a queued diagnostic that can change
    /// [`Self::error_count`]: one leaving the queue or being suppressed.
    queue_edits: u64,
    /// How far [`Self::error_count`] has counted the pending errors, valid
    /// while `queue_edits` has not moved since.
    error_tally: std::cell::Cell<diagnostics::ErrorTally>,
    /// How many leading pending errors no longer refer to the preprocessor
    /// arena, so compaction relocates each error's provenance only once.
    relocated_errors: usize,
    source_files: DedupArena<'tu, &'tu Path, FxBuildHasher>,
    /// Presumed filename identities introduced by `#line`, mapped to the
    /// physical source file whose bytes their vectors still index.
    presumed_files: ArenaMap<'tu, u32, u32>,
    /// The source files that are bcc's embedded headers, marked where
    /// header search interns one, whatever a user file's path spells.
    builtin_headers: ArenaMap<'tu, u32, ()>,
    /// Every configured header search entry in order, the resource
    /// directory included; the first `quote_include_count` are `-iquote`
    /// entries. An entry's index is its identity for `#include_next`.
    include_directories: &'tu [&'tu Path],
    quote_include_count: usize,
    /// The index of the first system entry in `include_directories`.
    system_include_start: usize,
    /// Each system header, with the byte offset from which it is one: 0
    /// for a header found through a system directory, or the position of
    /// its `#pragma GCC system_header`.
    system_headers: ArenaMap<'tu, u32, u32>,
    /// The regions GNU line markers with flag 3 make system headers, as
    /// in preprocessed input, in the order they were opened.
    system_regions: ArenaVec<'tu, SystemRegion>,
    /// The predefined macros' file, which a macro it spells is a system
    /// macro's (Clang's `<built-in>` buffer) without making the file a
    /// system header for the rest ([`Self::in_system_header`]).
    predefined_source_file: Option<u32>,
    /// Original text of each source file, indexed like `source_files`, kept
    /// so diagnostics can quote the lines they point at.
    source_texts: ArenaVec<'tu, Option<SourceText<'tu>>>,
}

/// One `#include` that entered a header: the header's source file index,
/// its nesting depth, and whether it was found beside an includer in the
/// working directory or one reached from it that way, whose path Clang
/// begins with `./`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct IncludeEntry {
    pub(crate) file:   u32,
    pub(crate) depth:  u32,
    pub(crate) here:   bool,
    /// Reached from a command-line include, which `-H` leaves out.
    pub(crate) forced: bool,
}

/// Bytes `start..end` of physical file `physical` that a line marker with
/// flag 3 made a system header; `end` is `u32::MAX` until a later marker in
/// the file ends the region.
/// GNU extension: GCC preprocessor manual, "Preprocessor Output".
#[derive(Clone, Copy, Debug)]
pub(crate) struct SystemRegion {
    physical: u32,
    start:    u32,
    end:      u32,
}

/// A `#pragma weak NAME = TARGET`: from output-token ordinal `position`,
/// `name` is a weak alias of `target`. `source` is `NAME` where the pragma
/// spells it, where both compilers report what they find of the alias.
/// GNU extension: GCC manual, "Weak Pragmas".
#[derive(Clone, Copy, Debug)]
pub(crate) struct WeakAliasPragma {
    pub(crate) position: usize,
    pub(crate) name:     StringCacheId,
    pub(crate) target:   StringCacheId,
    pub(crate) source:   SourceVectors,
}

// Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
mod tests;
