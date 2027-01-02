//! Parser construction over a fully preprocessed translation unit.
//!
//! [`Parser::preprocess`] finishes the token array before parser working memory
//! is created. [`Parser::from_preprocessed`] then borrows the context and
//! creates the idle parser. Constructors also index pending token diagnostics
//! and seed the parser-visible builtin typedef names; these are implementation
//! extensions. Grammar decisions belong to the productions, and semantic
//! analysis follows parsing.
//!
//! C99: translation phases 1-7, §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.
//! C99: diagnostics, §5.1.1.3, p. 11; PDF p. 23.

use rustc_hash::FxBuildHasher;

use super::{
    CompoundEnd,
    Parser,
    PreprocessedTranslationUnit,
    grammar::ProductionKind,
    limits::ParserLimits,
    recovery::RecoveryState,
    scope::{
        LabelScopes,
        ScopeStack,
    },
    scratch_pool::ScratchPools,
    token_cursor::{
        TokenCursor,
        Upstream,
    },
    token_diagnostics::{
        TokenDiagnostic,
        TokenDiagnostics,
    },
};
use crate::{
    translation_phases::{
        Context,
        GetPosition,
        GetSourceFileIndex,
        SourcePosition,
        TranslationError,
        preprocessing::Preprocessor,
    },
    util::{
        bump::{
            ArenaMap,
            ArenaQueue,
            ArenaVec,
            Bump,
        },
        region_vec::RegionVec,
    },
};

impl<'c, 'tu, 'p> Parser<'c, 'tu, 'p> {
    pub(crate) fn preprocess(
        preprocessor: Preprocessor<'tu, '_>,
        context: &mut Context<'tu>,
    ) -> PreprocessedTranslationUnit {
        Self::preprocess_with_limit(
            preprocessor,
            context,
            ParserLimits::default().source_segments,
        )
    }

    fn preprocess_with_limit(
        mut preprocessor: Preprocessor<'tu, '_>,
        context: &mut Context<'tu>,
        source_segment_limit: usize,
    ) -> PreprocessedTranslationUnit {
        preprocessor.prepare_for_parsing();
        let upstream = Upstream::preprocess_all(preprocessor, context, source_segment_limit);
        context.drop_diagnostics_past_error_limit();
        context.release_preprocessor_vectors();
        PreprocessedTranslationUnit { upstream }
    }

    fn with_upstream(upstream: Upstream, context: &'c mut Context<'tu>, arena: &'p Bump) -> Self {
        context.parsing_started = true;
        context.begin_diagnostic_phase(crate::translation_phases::DiagnosticPhase::Parsing);
        let mut token_diagnostics: TokenDiagnostics<'tu, 'p> =
            ArenaMap::with_hasher_in(FxBuildHasher, arena);
        for (index, error) in context.pending_errors.iter().enumerate() {
            let (spelling, source, occurrence) = match error.unclassified() {
                | TranslationError::Extension(error) => (
                    error.spelling(),
                    error.source_vectors,
                    TokenDiagnostic::Extension(error.suppressed),
                ),
                | TranslationError::Preprocessing(error) => {
                    let Some(spelling) = super::msvc::constant_diagnostic(&error.error_type) else {
                        continue;
                    };
                    (
                        spelling,
                        error.source_vectors,
                        TokenDiagnostic::Constant(index),
                    )
                },
                | _ => continue,
            };
            let vectors = context.copy_source_vectors_in(source, arena);
            token_diagnostics
                .entry((spelling, vectors, context.user_source_end(source)))
                .or_insert_with(|| ArenaQueue::new_in(arena))
                .push_back(occurrence);
        }
        // Reserved resource-header type is present even without <stdarg.h>.
        // C99: implementation extension supporting §7.15p3, p. 249; PDF p. 261.
        let mut scopes = ScopeStack::new_in(arena);
        // C99: Foreword paragraph 5, p. xii; PDF p. 10 ("new block scopes
        // for selection and iteration statements").
        scopes.statement_blocks =
            context.configuration.standard() >= crate::configuration::CStandard::C99;
        scopes.publish(
            context.string_cache.intern("__builtin_va_list"),
            super::scope::NameClass::Typedef,
        );
        // GNU reserved builtin typedefs (C99 §4p6 extension).
        for name in ["__int128_t", "__uint128_t"] {
            scopes.publish(
                context.string_cache.intern(name),
                super::scope::NameClass::Typedef,
            );
        }
        // GCC names the x87 extended format `__float80` on the targets
        // whose `long double` it is; Clang does not.
        // GNU extension: GCC manual, "Additional Floating Types".
        if float80_names_long_double(context.configuration) {
            scopes.publish(
                context.string_cache.intern("__float80"),
                super::scope::NameClass::Typedef,
            );
        }
        // GCC's attribute order reads where names are declared and whether
        // a `copy` attribute is written (`DeclarationFacts`); under another
        // identity nothing reads them.
        let gcc = context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc;
        scopes.records_nested_names = gcc;
        let copy_names = if gcc {
            ["copy", "__copy__"].map(|name| context.string_cache.get_id_from_string(name))
        } else {
            [None; 2]
        };
        let tree = context.tu_arena();
        let limits = ParserLimits::for_configuration(context.configuration);
        Self {
            cursor: TokenCursor::new(upstream),
            arena,
            tree,
            context,
            pools: ScratchPools::new_in(arena),
            depth: 0,
            max_depth: 0,
            failure: None,
            #[cfg(test)]
            syntax: super::SyntaxLog::default(),
            syntax_nodes: 0,
            emitted_roots: RegionVec::new(),
            root_ends: ArenaVec::new_in(tree),
            root_starts: ArenaVec::new_in(tree),
            root_start: 0,
            scopes,
            label_scopes: LabelScopes::new_in(arena),
            func_name: None,
            switch_scopes: ArenaVec::new_in(arena),
            binding_scan: ArenaVec::new_in(arena),
            recovery: RecoveryState::new_in(arena),
            hard_error_count: 0,
            pedantic_suppression: 0,
            token_diagnostics,
            switch_floor: 0,
            active_production: ProductionKind::ExternalDeclaration,
            has_external_declaration: false,
            reported_empty_translation_unit: false,
            external_declaration_count: 0,
            limits,
            resource_limit_reported: false,
            compound_end: CompoundEnd::Brace,
            copy_names,
            facts: super::DeclarationFacts::default(),
        }
    }

    /// Creates an idle parser over `preprocessed` that borrows `context` for
    /// the whole parse. Its syntax tree goes to the context's
    /// translation-unit arena and its working memory comes from the parse
    /// arena.
    pub(crate) fn from_preprocessed(
        preprocessed: PreprocessedTranslationUnit,
        context: &'c mut Context<'tu>,
        arena: &'p Bump,
    ) -> Self {
        Self::with_upstream(preprocessed.upstream, context, arena)
    }

    /// Preprocesses the whole translation unit, then creates an idle parser
    /// over the result. Every preprocessing diagnostic is pending in
    /// `context` before any parser diagnostic.
    ///
    /// C99: the input is the translation unit (§5.1.1.1, p. 9; PDF p. 21)
    /// left by phases 1-6, whose preprocessing tokens phase 7 converts to
    /// tokens (§5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22).
    #[cfg(test)]
    pub(crate) fn new(
        preprocessor: Preprocessor<'tu, '_>,
        context: &'c mut Context<'tu>,
        arena: &'p Bump,
    ) -> Self {
        Self::new_with_config(preprocessor, context, ParserLimits::default(), arena)
    }

    #[cfg(test)]
    fn new_with_config(
        preprocessor: Preprocessor<'tu, '_>,
        context: &'c mut Context<'tu>,
        limits: ParserLimits,
        arena: &'p Bump,
    ) -> Self {
        let preprocessed =
            Self::preprocess_with_limit(preprocessor, context, limits.source_segments);
        let mut parser = Self::from_preprocessed(preprocessed, context, arena);
        parser.limits = limits;
        parser
    }

    #[cfg(test)]
    pub(super) fn new_with_limits(
        preprocessor: Preprocessor<'tu, '_>,
        context: &'c mut Context<'tu>,
        limits: ParserLimits,
        arena: &'p Bump,
    ) -> Self {
        Self::new_with_config(preprocessor, context, limits, arena)
    }

    /// Where the preprocessor stopped reading, for end-of-input locations.
    pub(super) fn position(&self) -> SourcePosition {
        self.cursor.upstream.position(self.context)
    }

    /// The translation context this parser borrows, for tests outside the
    /// parser.
    #[cfg(test)]
    pub(crate) fn context(&mut self) -> &mut Context<'tu> {
        self.context
    }
}

impl GetSourceFileIndex for Parser<'_, '_, '_> {
    fn source_file_index(&self) -> u32 {
        self.cursor.upstream.source_file_index()
    }
}

/// Whether `__float80` is a built-in name for `long double`: under GCC's
/// identity, where `long double` is the x87 extended format.
/// GNU extension: GCC manual, "Additional Floating Types".
pub(crate) fn float80_names_long_double(
    configuration: crate::configuration::CompilerConfiguration,
) -> bool {
    configuration.compiler_identity() == crate::configuration::CompilerIdentity::Gcc
        && configuration.target().layout().long_double_is_x87()
}
