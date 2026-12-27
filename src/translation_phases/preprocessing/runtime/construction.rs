//! Constructors and output settings for preprocessing.
//!
//! C99: translation phase 4, §5.1.1.2 paragraph 1 item 4, p. 10; PDF p. 22;
//! predefined macros, §6.10.8 paragraph 1, p. 160; PDF p. 172.
//! The constructed reader leaves C syntax and semantics to later phases.

use std::path::Path;
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    reason = "Test-only constructor arguments, compiled only under `cfg(test)`."
)]
use std::path::PathBuf;

use rustc_hash::FxBuildHasher;

use super::{
    super::{
        Preprocessor,
        command_line,
        expression::PreprocessorExpressionParser,
        language_features,
        macro_expansion::{
            MacroDefinition,
            SpacingState,
        },
        token_conversion::LiteralScratch,
    },
    OutputPurpose,
    PreprocessorState,
    Resting,
    frames::FileFrame,
    function_definitions::DefinitionWatch,
    target_attribute::TargetAttributeWatch,
};
#[cfg(test)]
use crate::util::shared::SharedVec;
use crate::{
    configuration::CompilerIdentity,
    headers::HeaderSearch,
    translation_phases::{
        Context,
        GetPosition,
        SourcePosition,
        preprocessor_tokenizer::LexedFiles,
    },
    util::bump::{
        ArenaMap,
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

impl<'tu, 'pp> Preprocessor<'tu, 'pp> {
    pub(crate) fn new_with_arena_source(
        pp: &'pp Bump,
        context: &mut Context<'tu>,
        source_name: &Path,
        source: &'tu str,
        search: HeaderSearch<'_>,
    ) -> Self {
        Self::new_inner(pp, context, source_name, source, Some(source), search)
    }

    fn new_inner(
        pp: &'pp Bump,
        context: &mut Context<'tu>,
        source_name: &Path,
        source: &str,
        arena_source: Option<&'tu str>,
        search: HeaderSearch<'_>,
    ) -> Self {
        context.set_header_search(search);
        let mut macro_definitions = ArenaMap::with_hasher_in(FxBuildHasher, pp);
        for name in PREDEFINED_MACRO_NAMES {
            if (name == "__STDC_VERSION__"
                && context.configuration.standard().version_macro().is_none())
                || (name == "__STRICT_ANSI__" && !context.configuration.strict_ansi())
                || !identity_defines(context.configuration, name)
            {
                continue;
            }
            _ = macro_definitions
                .insert(context.string_cache.intern(name), MacroDefinition::BuiltIn);
        }
        for &(name, feature) in language_features::LANGUAGE_BUILTINS {
            if language_features::language_builtin_defined(context.configuration, name, feature) {
                _ = macro_definitions
                    .insert(context.string_cache.intern(name), MacroDefinition::BuiltIn);
            }
        }
        let source_file_index = context.intern_source_file(source_name);
        context.source_map.open_main(source_file_index);
        let mut lexed_files = LexedFiles::new_in(pp);
        let tokenizer = lexed_files.open(context, source_file_index, source);
        let mut file_frames = ArenaVec::new_in(pp);
        file_frames.push(FileFrame {
            conditional_base:           0,
            physical_source_file_index: source_file_index,
            include_search_index:       None,
            tokenizer:                  tokenizer.clone(),
        });
        if let Some(source) = arena_source {
            context.record_arena_source_text(source_file_index, source);
        } else {
            context.record_source_text(source_file_index, source);
        }
        let end = (tokenizer.position(context), source_file_index);
        // The stack is read from the top: builtins, command line, main file.
        let command_line = command_line::source(context);
        let command_line_file = (!command_line.is_empty()).then(|| {
            let index =
                context.add_synthetic_source_file(Path::new("<command line>"), command_line);
            file_frames.push(FileFrame {
                conditional_base:           0,
                physical_source_file_index: index,
                include_search_index:       None,
                tokenizer:                  lexed_files.open_command_line(
                    context,
                    index,
                    command_line,
                ),
            });
            index
        });
        context.start_gcc_declared_isa();
        let target = context.configuration.target();
        let gnu = context.configuration.gnu_extensions();
        let table = match context.configuration.compiler_identity() {
            | CompilerIdentity::Gcc => target.gcc_predefined_macros(gnu),
            | _ => None,
        };
        let mut definitions = language_features::with_identity_macros(
            context.tu_arena(),
            table.unwrap_or_else(|| target.predefined_macros(context.tu_arena(), gnu)),
            context.configuration,
        );
        if context.configuration.standard_macros_only() {
            definitions = language_features::standard_macros(context.tu_arena(), definitions);
        }
        let builtin_index =
            context.add_synthetic_source_file(Path::new("<built-in>/predefined.h"), definitions);
        // Clang and GCC take the predefined macros for a system header's:
        // a value one spells (`__INT_MAX__`, so `INT_MAX`) is a system
        // macro's (`SourceManager::isInSystemMacro`).
        context.mark_predefined_source_file(builtin_index);
        let tokenizer = lexed_files.open(context, builtin_index, definitions);
        file_frames.push(FileFrame {
            conditional_base:           0,
            physical_source_file_index: builtin_index,
            include_search_index:       None,
            tokenizer:                  tokenizer.clone(),
        });
        Self {
            resting: Some(Resting {
                state: PreprocessorState {
                    counter: 0,
                    va_opt_name: context.string_cache.intern("__VA_OPT__"),
                    query_depth: 0,
                    conditional_queries: false,
                    in_directive: false,
                    pragma_operator: None,
                    retain_placeholders: false,
                    as_text: context.phase_four_text,
                    text_includes: 0,
                    arena: pp,
                    once_set: ArenaSet::with_hasher_in(FxBuildHasher, pp),
                    once_files: ArenaVec::new_in(pp),
                    entered_files: {
                        let mut entered = ArenaSet::with_hasher_in(FxBuildHasher, pp);
                        _ = entered.insert(context.file_identity(source_file_index));
                        entered
                    },
                    macro_definitions,
                    lazy_watch: false,
                    deprecated_macros: ArenaMap::with_hasher_in(FxBuildHasher, pp),
                    pushed_macros: ArenaVec::new_in(pp),
                    lexed_files,
                    file_frames,
                    command_line_file,
                    unlisted_depth: None,
                    open_conditionals: ArenaVec::new_in(pp),
                    translation_timestamp: None,
                    literal_scratch: LiteralScratch::new(pp),
                    trace: None,
                    header_names: None,
                    target_regions: crate::translation_phases::pragma_target::TargetRegions::new_in(
                        pp,
                    ),
                    feature_macro_value: None,
                    optimize_current: None,
                    optimize_saved: ArenaVec::new_in(pp),
                    optimize_ignored: 0,
                    optimize_owned: 0,
                    definitions: DefinitionWatch::default(),
                    target_attribute: TargetAttributeWatch::Idle,
                },
                tokenizer,
                last_was_newline: true,
                current_is_newline: true,
                output_purpose: OutputPurpose::Preprocessing,
                expression_parser: PreprocessorExpressionParser::new(pp),
                pending_parser_token: None,
                pending_parser_errors: ArenaVec::new_in(pp),
                source_segment_limit: usize::MAX,
                spacing: SpacingState::new(),
            }),
            expansion: Bump::new(),
            end,
        }
    }

    #[cfg(test)]
    #[expect(
        clippy::disallowed_types,
        reason = "Test-only constructor arguments, compiled only under `cfg(test)`."
    )]
    pub(crate) fn new(
        pp: &'pp Bump,
        context: &mut Context<'tu>,
        source_name: Box<Path>,
        source: &str,
        quote_include_directories: SharedVec<PathBuf>,
        system_include_directories: SharedVec<PathBuf>,
    ) -> Self {
        let quote: Vec<&Path> = quote_include_directories
            .iter()
            .map(PathBuf::as_path)
            .collect();
        let system: Vec<&Path> = system_include_directories
            .iter()
            .map(PathBuf::as_path)
            .collect();
        let preprocessor = Self::new_inner(
            pp,
            context,
            &source_name,
            source,
            None,
            HeaderSearch {
                quote: &quote,
                angled: &system,
                ..HeaderSearch::default()
            },
        );
        drop((quote, system));
        drop((
            source_name,
            quote_include_directories,
            system_include_directories,
        ));
        preprocessor
    }

    pub(crate) fn prepare_for_parsing(&mut self) {
        self.resting_mut().output_purpose = OutputPurpose::Parsing;
    }

    pub(in crate::translation_phases::preprocessing) fn resting_mut(
        &mut self,
    ) -> &mut Resting<'tu, 'pp> {
        self.resting
            .as_mut()
            .expect("preprocessing does not resume after stopping inside an expansion")
    }

    /// The most bytes the expansion arena has held at once.
    #[cfg(feature = "benchmarking-internals")]
    pub(crate) fn expansion_high_water(&self) -> usize {
        self.expansion.high_water()
    }

    /// Where reading stopped, for end-of-input diagnostics.
    pub(crate) fn end_position(&self) -> SourcePosition {
        self.end.0
    }

    /// The presumed source file where reading stopped.
    pub(crate) fn end_source_file_index(&self) -> u32 {
        self.end.1
    }
}

/// The names defined before the first line is read.
///
/// C99: §6.10.8 paragraph 1, p. 160; PDF p. 172. None of the conditionally
/// defined names of §6.10.8 paragraph 2, p. 161; PDF p. 173, is defined.
/// `_Pragma` is an operator (§6.10.9, p. 161; PDF p. 173), not a macro; it
/// is registered here so that rescanning recognizes it. Clang's
/// `__FLT_EVAL_METHOD__` is one of these built-ins too, which its `-dM`
/// listing leaves out.
const PREDEFINED_MACRO_NAMES: [&str; 14] = [
    "__LINE__",
    "__FILE__",
    "__BASE_FILE__",
    "__FILE_NAME__",
    "__INCLUDE_LEVEL__",
    "__DATE__",
    "__TIME__",
    "__TIMESTAMP__",
    "_Pragma",
    "__STDC__",
    "__STDC_VERSION__",
    "__STRICT_ANSI__",
    "__STDC_HOSTED__",
    "__FLT_EVAL_METHOD__",
];

/// Whether the compiler being mimicked has predefined `name`. GCC and Clang
/// have every extension here; Microsoft's list has only `__TIMESTAMP__` and
/// TCC has none of these three. Microsoft Learn, "Predefined macros". None
/// defines the optional `__STDC_MB_MIGHT_NEQ_WC__` on bcc's targets
/// (C99 §6.10.8p2), as measured with GCC 14, Clang 23 and TCC 0.9.27's
/// `tcc_new`. Clang leaves `__STDC__` out under Microsoft compatibility, as
/// on the MSVC target (`InitPreprocessor.cpp`), and so does clang-cl.
/// Neither `cl` nor clang-cl defines GCC's
/// `__STRICT_ANSI__` in any mode, and `CMake` reads it to decide whether
/// the compiler's default language has extensions. `cl` defines
/// `__STDC__` only under `/Za` or `/Zc:__STDC__`, for which its
/// personality defines it, and the Universal C Runtime's headers declare
/// POSIX names such as `O_RDONLY` and `open` only where it is undefined.
/// Microsoft Learn: "/Zc:__STDC__ (Enable __STDC__ macro)". Clang and
/// clang-cl define `__FLT_EVAL_METHOD__` as a built-in, whose value
/// follows `#pragma clang fp eval_method` (Clang's `PPMacroExpansion.cpp`);
/// GCC's identity defines it as an ordinary macro instead
/// (`write_gcc_environment_macros`).
fn identity_defines(
    configuration: crate::configuration::CompilerConfiguration,
    name: &str,
) -> bool {
    let identity = configuration.compiler_identity();
    let msvc_target = configuration.target() == crate::target::Target::WindowsMsvc;
    match name {
        | "__STDC__" => match identity {
            | CompilerIdentity::Msvc => false,
            | CompilerIdentity::ClangCl => !msvc_target,
            | CompilerIdentity::Clang => !(msvc_target && configuration.msvc_compatibility()),
            | _ => true,
        },
        | "__STRICT_ANSI__" =>
            !matches!(identity, CompilerIdentity::Msvc | CompilerIdentity::ClangCl),
        | "__FILE_NAME__" | "__INCLUDE_LEVEL__" =>
            !matches!(identity, CompilerIdentity::Msvc | CompilerIdentity::Tcc),
        | "__TIMESTAMP__" => !matches!(identity, CompilerIdentity::Tcc),
        | "__FLT_EVAL_METHOD__" => matches!(
            identity,
            CompilerIdentity::Clang | CompilerIdentity::ClangCl
        ),
        | _ => true,
    }
}
