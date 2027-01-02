//! The syntax parser builds an immutable tree from a preprocessed token array.
//! [`Parser::drive`] parses one external declaration at a time with
//! recursive-descent productions in `grammar/`. Each production owns its
//! delimiters, calls the productions it is built from, and returns typed
//! syntax. Typedef classification follows the current scope. Recovery keeps
//! useful syntax and its source provenance so semantic analysis can inspect
//! repaired declarations and function definitions. Type checking and the
//! remaining language constraints belong to that later phase.
//!
//! For `typedef int T; T f(T x) { return x + 1; }`, the first call to
//! [`Parser::drive`] parses an external declaration whose declaration
//! recognizes the typedef and publishes `T` before the first root returns.
//! The second call again parses a declaration, whose declaration specifiers
//! classify `T` as a typedef name; it parses the head `T f(T x)` and returns
//! it. Seeing a definition head before `{`, the external declaration parses a
//! function definition, whose compound statement parses the `return`
//! statement and its expression `x + 1`. The completed syntax returns up the
//! same calls until the second root is complete.
//!
//! Read these items first:
//!
//! 1. [`Parser::parse_translation_unit`], [`Parser::next_item`], then
//!    [`Parser::drive`] for the caller seams and the root loop; [`Parser`]
//!    holds the state they run on.
//! 2. `grammar.rs` for production entry, the nesting-depth limit, and
//!    [`grammar::ProductionKind`].
//! 3. [`Parser::parse_external_declaration`], then
//!    [`Parser::parse_declaration`] for the declaration/function split.
//! 4. [`Parser::parse_expression`] for the Double-E reducer, and
//!    [`Parser::recover`] for synchronization after malformed input.
//! 5. [`ParsedTranslationUnit`] and [`ParsedTranslationUnit::inspect`] for the
//!    retained result and its iterative inspection view.
//!
//! Files are grouped by role under `parsing/`:
//!
//! - Parser core: `scratch_pool.rs` recycles production scratch storage;
//!   `token_cursor.rs` owns token access; `scope.rs` classifies names;
//!   `recovery.rs` scans to production-specific boundaries.
//! - Construction and shared operations: `construction.rs` creates parsers;
//!   `limits.rs` handles resource exhaustion; `allocation.rs` allocates syntax;
//!   `lookahead.rs` resolves declaration/type ambiguity; `errors.rs` reports
//!   diagnostics; `token_diagnostics.rs` tracks pending diagnostic occurrences.
//! - Grammar: `grammar.rs` groups the productions in `grammar/`, by
//!   declarations and types, function bodies, expressions and initialization,
//!   and extensions.
//! - Extensions: `extensions.rs` applies diagnostic policy and groups the
//!   extension syntax in `extensions/modern.rs`, `gnu.rs`, and `msvc.rs`.
//! - Retained syntax and views: `syntax.rs` and `declaration_syntax.rs` define
//!   nodes; `translation_unit.rs` defines the input and result boundaries;
//!   `inspection.rs` and `inspection/labels.rs` render the tree;
//!   `syntax_log.rs` records allocations in test builds. `tests.rs` groups the
//!   suites in `tests/`.
//!
//! References use WG14/N1256, ISO/IEC 9899:TC3 (C99 with Technical Corrigenda
//! 1-3).
//!
//! C99: translation phase 7, §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.
//!
//! C99: phrase-structure grammar, §6.5-§6.9, pp. 67-144; PDF pp. 79-156;
//! summarized in §A.2, pp. 409-416; PDF pp. 421-428.
//!
//! C99: translation-unit and external-declaration, §6.9 paragraph 1, p. 140;
//! PDF p. 152.
//!
//! C99: diagnostics, §5.1.1.3, p. 11; PDF p. 23.

// Parser core
mod recovery;
mod scope;
mod scratch_pool;
mod token_cursor;

// Construction and shared operations
mod allocation;
mod construction;
mod errors;
mod limits;
mod lookahead;
mod token_diagnostics;

// Grammar and extension syntax
mod extensions;
mod grammar;

// Retained syntax and inspection
pub(crate) mod declaration_syntax;
mod inspection;
pub(crate) mod syntax;
mod syntax_log;
mod translation_unit;

pub(crate) use construction::float80_names_long_double;
#[cfg(test)]
pub(crate) use declaration_syntax::DirectDeclarator;
pub(crate) use declaration_syntax::TypeSpecifiers;
pub(crate) use errors::ParserError;
use errors::{
    ParserErrorType,
    ParserResource,
};
use extensions::{
    gnu,
    modern,
    msvc,
};
pub(crate) use gnu::{
    Asm,
    Builtin,
    OffsetMember,
};
use grammar::{
    ProductionKind,
    expression_operators::is_operator,
};
pub(crate) use inspection::InspectionOptions;
use limits::ParserLimits;
pub(crate) use modern::{
    AttributePosition,
    AttributeSpecifier,
    AttributeSyntax,
    ExtendedType,
    GenericSelection,
    InterchangeFloat,
    SpecifierExtension,
    SpecifierExtensionKind,
    StaticAssertion,
    SyntaxOperand,
};
use recovery::RecoveryState;
use scope::{
    LabelScopes,
    ScopeStack,
    SwitchScope,
};
pub(crate) use syntax::ExternalDeclaration;
#[cfg(test)]
use syntax_log::SyntaxLog;
use token_cursor::TokenCursor;
pub(crate) use token_diagnostics::BIT_INT_SUFFIX;
pub(crate) use translation_unit::{
    DeclarationFacts,
    ParsedTranslationUnit,
    PreprocessedTranslationUnit,
};

use crate::{
    translation_phases::{
        Context,
        preprocessing::OperatorTokenType,
    },
    util::{
        bump::{
            ArenaVec,
            Bump,
        },
        region_vec::RegionVec,
        string_cache::StringCacheId,
    },
};

impl<'tu> Parser<'_, 'tu, '_> {
    /// Parses the complete phase-7 input into one source-ordered translation
    /// unit whose roots and syntax live in the translation-unit arena.
    ///
    /// Roots already observed through [`Self::next_item`] remain part of the
    /// aggregate result so mixing the streaming adapter with the owning seam
    /// cannot silently produce a suffix-only translation unit.
    pub(crate) fn parse_translation_unit(mut self) -> ParsedTranslationUnit<'tu> {
        while let Some(root) = self.drive() {
            self.emitted_roots.push(root);
            self.root_ends.push(self.cursor.consumed);
            self.root_starts.push(self.root_start);
        }
        let mut facts = self.facts;
        facts.nested_names = self.scopes.take_nested_names();
        ParsedTranslationUnit {
            roots: self.emitted_roots,
            ends: self.root_ends.leak(),
            starts: self.root_starts.leak(),
            facts,
        }
    }

    /// Streaming adapter: parses the next external declaration and returns
    /// it.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "Tests stream roots; the pipeline parses whole translation units."
        )
    )]
    pub(crate) fn next_item(&mut self) -> Option<ExternalDeclaration<'tu>> {
        let root = self.drive()?;
        self.emitted_roots.push(root);
        self.root_ends.push(self.cursor.consumed);
        self.root_starts.push(self.root_start);
        Some(root)
    }

    /// Parses the next root of the translation unit, or returns `None` at
    /// the end of input or after a terminal resource failure, which yields
    /// exactly one error root.
    ///
    /// C99: translation-unit is a nonempty sequence of external-declaration
    /// values under §6.9 paragraph 1, p. 140; PDF p. 152.
    fn drive(&mut self) -> Option<ExternalDeclaration<'tu>> {
        // A resource failure is terminal: the remaining input is neither
        // fetched nor parsed, so it cannot grow the exhausted storage. So is
        // reaching the error limit, after which nothing more is reported
        // (`Context::stop_at_error_limit`).
        if self.resource_limit_reported || self.context.stopped_at_error_limit {
            return None;
        }
        if let Some(token) = self.cursor.upstream.preprocessing_limit_token.take() {
            return self.resource_failure_at(
                ParserResource::SourceSegments,
                self.limits.source_segments,
                Some(token),
            );
        }
        loop {
            let Some(token) = self.cursor.current() else {
                // C99 §6.9p1: `translation-unit` needs at least one
                // `external-declaration`. GCC, Clang and TCC accept an empty
                // one (a source whose text is all conditioned out) and
                // report it only under `-pedantic`, a warning, or
                // `-pedantic-errors`, an error.
                if !self.has_external_declaration
                    && !self.reported_empty_translation_unit
                    && !self.context.pragma_content
                    && crate::translation_phases::policy_severity(
                        self.context
                            .configuration_at(crate::translation_phases::SourceVectors::default())
                            .extension_policy(),
                        crate::translation_phases::DiagnosticPolicy::Extension,
                    )
                    .is_some()
                {
                    self.reported_empty_translation_unit = true;
                    self.report(ParserErrorType::EmptyTranslationUnit, None);
                }
                return None;
            };
            // C99 §6.9p1 has no empty external declaration. GNU extension: a
            // `;` between external declarations, such as one an empty macro
            // leaves behind, declares nothing. As in Clang, it keeps the
            // translation unit from being empty.
            if !is_operator(Some(token), OperatorTokenType::Semicolon) {
                break;
            }
            self.extension(
                crate::configuration::Feature::ExtraSemicolons,
                "extra semicolon outside a function",
                token,
            );
            self.has_external_declaration = true;
            self.cursor.consume();
        }
        self.root_start = self.cursor.consumed;
        if self.external_declaration_count >= self.limits.external_declarations {
            return self.resource_failure(
                ParserResource::ExternalDeclarations,
                self.limits.external_declarations,
            );
        }
        let Some(root) = self
            .parse_external_declaration(self.hard_error_count, self.context.pending_errors.len())
        else {
            return self.failure.take();
        };
        debug_assert_eq!(self.depth, 0, "every production entry left");
        #[cfg(test)]
        assert_eq!(
            self.syntax_nodes,
            self.syntax.node_count(),
            "the running syntax-node total matches the log"
        );
        // The root that crosses a limit keeps the nodes it allocated: the
        // translation-unit arena cannot take memory back while references
        // into it may exist. Parsing stops here, so those nodes are freed
        // with the arena.
        if self.context.source_segment_count() > self.limits.source_segments {
            return self
                .resource_failure(ParserResource::SourceSegments, self.limits.source_segments);
        }
        if self.syntax_nodes > self.limits.syntax_nodes {
            return self.resource_failure(ParserResource::SyntaxNodes, self.limits.syntax_nodes);
        }
        self.has_external_declaration = true;
        self.external_declaration_count = self
            .external_declaration_count
            .checked_add(1)
            .expect("external declaration count overflows usize");
        self.scopes.clear_retained_bindings();
        self.context.discard_completed_macro_locations(
            self.cursor.previous.map(|token| token.source_vectors),
        );
        Some(root)
    }
}

/// Owns parser input, production state, the syntax node count, scopes, and
/// diagnostics.
///
/// Calling [`Parser::next_item`] parses one external declaration or observes
/// the end of the preprocessed token stream.
///
/// C99: translation units and external declarations are specified by §6.9,
/// p. 140; PDF p. 152: a translation unit “consists of a sequence of external
/// declarations.” The diagnostic obligation is §5.1.1.3, p. 11; PDF p. 23.
pub(crate) struct Parser<'c, 'tu, 'p> {
    /// The translation context, borrowed for the whole parse.
    pub(super) context: &'c mut Context<'tu>,
    /// The parse arena, which holds the parser's working memory until
    /// parsing ends.
    arena: &'p Bump,
    /// The translation-unit arena, which holds the syntax tree until the
    /// translation unit ends.
    tree: &'tu Bump,
    /// Buffered parser-facing token stream.
    cursor: TokenCursor<'tu, 'p>,
    /// Spare storage lent to productions and reclaimed before they return.
    pools: scratch_pool::ScratchPools<'tu, 'p>,
    /// Productions entered and not yet left, counted against the
    /// nesting-depth limit.
    depth: usize,
    /// The deepest `depth` reached so far.
    max_depth: usize,
    /// The error root of a resource failure detected inside a production,
    /// returned by [`Self::drive`] once every production has unwound.
    failure: Option<ExternalDeclaration<'tu>>,
    /// Every syntax node this parser allocated, by kind, for tests.
    #[cfg(test)]
    syntax: SyntaxLog<'tu>,
    /// Running total of the syntax nodes allocated in the translation-unit
    /// arena, maintained by [`Self::alloc_syntax`] and
    /// [`Self::alloc_syntax_list`].
    syntax_nodes: usize,
    /// Roots parsed so far. They are output rather than working memory, so
    /// they grow in place in their own region instead of the parse arena.
    /// The finished vector becomes the parsed unit's, without a copy.
    emitted_roots: RegionVec<ExternalDeclaration<'tu>>,
    /// The tokens consumed through each emitted root's last one, in the
    /// translation-unit arena: a region of its own would exceed a small
    /// compilation's region budget.
    root_ends: ArenaVec<'tu, usize>,
    /// The tokens consumed before each emitted root's first one, past the
    /// semicolons that declare nothing, so that a pragma between them and
    /// the root comes before the root.
    root_starts: ArenaVec<'tu, usize>,
    /// The tokens consumed before the root being parsed.
    root_start: usize,
    /// Parser-visible ordinary-name classification used for typedef ambiguity.
    ///
    /// C99: scopes are §6.2.1, pp. 29-30; PDF pp. 41-42; typedef-name is
    /// §6.7.7 paragraph 1, p. 123; PDF p. 135.
    scopes: ScopeStack<'p>,
    /// Function-local label namespaces, independent of ordinary identifiers.
    ///
    /// C99: labels have function scope (§6.2.1 paragraph 3, p. 29; PDF p. 41)
    /// and their own name space (§6.2.3 paragraph 1, p. 31; PDF p. 43).
    label_scopes: LabelScopes<'p>,
    /// Interned `__func__`, predeclared in every function body.
    ///
    /// C99: §6.4.2.2 paragraph 1, p. 52; PDF p. 64.
    func_name: Option<StringCacheId>,
    /// Active switch contexts used to associate `case` and `default` labels.
    ///
    /// C99: §6.8.4.2 paragraph 3, p. 134; PDF p. 146.
    switch_scopes: ArenaVec<'p, SwitchScope>,
    /// Scan storage for the nested specifiers whose enumeration constants a
    /// function definition's parameters declare, reused by every definition.
    binding_scan: ArenaVec<'p, TypeSpecifiers<'tu>>,
    /// Delimiter depth and ownership while a synchronization scan is active.
    recovery: RecoveryState<'p>,
    /// Number of hard parser diagnostics emitted so far.
    hard_error_count: usize,
    /// Open `__extension__` scopes; while any is open, extension diagnostics
    /// for the tokens read are suppressed.
    pedantic_suppression: usize,
    /// Token diagnostics indexed once by spelling, provenance and invocation.
    token_diagnostics: token_diagnostics::TokenDiagnostics<'tu, 'p>,
    /// The number of `switch_scopes` entries that belong to enclosing
    /// function bodies, so a nested function's `case` labels never attach
    /// to an outer `switch`.
    switch_floor: usize,
    /// Production currently executing, captured into every parser
    /// diagnostic.
    active_production: ProductionKind,
    /// Whether at least one external declaration has reduced successfully or
    /// through recovery.
    has_external_declaration: bool,
    /// Prevents repeated end-of-stream polling from diagnosing an empty
    /// translation unit more than once.
    reported_empty_translation_unit: bool,
    external_declaration_count: usize,
    limits: ParserLimits,
    resource_limit_reported: bool,
    /// How the compound statement parsed last ended, which a function
    /// definition records.
    compound_end: CompoundEnd,
    /// The string-cache IDs of `copy` and `__copy__` under GCC's identity,
    /// to find a parsed `copy` attribute ([`DeclarationFacts`]).
    copy_names: [Option<StringCacheId>; 2],
    /// What the parser records for [`DeclarationFacts`] while it parses.
    facts: DeclarationFacts,
}

/// How a compound statement ended: at its `}`, or at the end of the input,
/// which leaves it open.
/// C99: §6.8.2 paragraph 1, p. 132; PDF p. 144.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CompoundEnd {
    Brace,
    EndOfInput,
}

// Tests
#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests build inputs and expected values with std types; the arena rule covers the \
              compiler, not its tests."
)]
mod tests;
