//! Syntax and diagnostic policy for later ISO and vendor extensions.
//! [`Parser::extension`] reports accepted syntax through the configured
//! diagnostic policy. The extension productions in `grammar/modern.rs`,
//! `grammar/gnu.rs`, and `grammar/msvc.rs` own their delimiters and call the
//! ordinary expression, type-name, and compound productions; the syntax they
//! build is defined here. Semantic interpretation belongs to analysis.
//!
//! For `_Alignof(int)`, the ISO construct production owns the parentheses and
//! calls the type-name production for `int`. It then consumes `)` and returns
//! the [`modern::SyntaxOperand`] that the expression production wraps.
//!
//! Read [`Parser::extension`] first for diagnostic policy, then the syntax of
//! the dialect in question.
//!
//! Files under `extensions/` are grouped by origin:
//!
//! - `modern.rs`: later ISO operands, generic selections, assertions, and
//!   attribute specifiers (including their GNU and MSVC spellings).
//! - `gnu.rs`: GNU assembly, builtins, and local labels.
//! - `msvc.rs`: Microsoft SEH and inline assembly.
//!
//! C99: translation phase 7, §5.1.1.2 paragraph 1, pp. 9-10; PDF pp. 21-22.
//! C99: extensions, §4 paragraph 6, p. 7; PDF p. 19; diagnostics, §5.1.1.3,
//! p. 11; PDF p. 23. Array-parameter syntax is §6.7.5 paragraph 1, p. 114;
//! PDF p. 126; its availability before C99 is handled by the same policy.

// Later ISO syntax
pub(crate) mod modern;

// Vendor syntax
pub(crate) mod gnu;
pub(crate) mod msvc;

use super::Parser;
use crate::translation_phases::{
    SourceVectors,
    preprocessing::{
        KeywordTokenType,
        Token,
        TokenType,
    },
};

impl Parser<'_, '_, '_> {
    /// Opens or closes `__extension__` scopes until `depth` are open.
    /// Where a pragma sets GCC's `pedantic` flag somewhere in the unit, the
    /// context records where each scope starts and ends, since GCC restores
    /// at its end the flag it saved at its start
    /// ([`Context::set_extension_marks`]). A scope opened at the keyword
    /// itself starts after it.
    /// GNU extension: GCC manual, "Alternate Keywords".
    ///
    /// [`Context::set_extension_marks`]: crate::translation_phases::Context::set_extension_marks
    pub(super) fn set_pedantic_suppression(&mut self, depth: usize) {
        if depth != self.pedantic_suppression && self.context.tracks_extension_marks() {
            let next = self.cursor.current();
            let after_keyword = next.is_some_and(|token| {
                matches!(token.kind, TokenType::Keyword(KeywordTokenType::Extension))
            });
            self.context.set_extension_marks(
                next.map(|token| token.source_vectors),
                after_keyword,
                self.pedantic_suppression,
                depth,
            );
        }
        self.pedantic_suppression = depth;
    }

    /// Reports a syntax feature through the shared mode policy.
    /// C99: §5.1.1.3, p. 11; PDF p. 23. Later ISO syntax is an extension.
    pub(super) fn extension(
        &mut self,
        feature: crate::configuration::Feature,
        spelling: &'static str,
        token: Token,
    ) {
        self.extension_source(feature, spelling, token.source_vectors);
    }

    /// Out of line so the recursive productions that call it keep small
    /// native frames.
    #[inline(never)]
    pub(super) fn extension_source(
        &mut self,
        feature: crate::configuration::Feature,
        spelling: &'static str,
        source: SourceVectors,
    ) {
        if self.pedantic_suppression == 0
            || self
                .context
                .gcc_pedantic_set_inside_mark(feature.origin(), source)
        {
            self.context.report_extension(feature, spelling, source);
        } else {
            // GCC still reports there what an option of its own that is on
            // asks for: mixed declarations and code in a marked function
            // under `-Wdeclaration-after-statement`.
            self.context
                .report_extension_inside_mark(feature, spelling, source);
        }
    }

    /// [`Self::extension_source`] for syntax Clang warns of by default
    /// ([`Context::report_extension_outside_pedantic`]). Clang's
    /// `__extension__` silences only the extension diagnostics it does not
    /// report by default (`DiagnosticIDs::getDiagnosticSeverity`), so under
    /// its rules this one reports inside `__extension__` too. GCC files the
    /// same syntax under `-Wpedantic`, which its `__extension__` silences.
    pub(super) fn extension_outside_pedantic(
        &mut self,
        feature: crate::configuration::Feature,
        spelling: &'static str,
        source: SourceVectors,
    ) {
        if self.pedantic_suppression == 0
            || self.context.configuration.compiler_identity().rules()
                == crate::configuration::RuleSet::Clang
        {
            self.context
                .report_extension_outside_pedantic(feature, spelling, source);
        }
    }

    /// Reports the C99 array-parameter syntax feature.
    /// C99: array declarators §6.7.5 paragraph 1, p. 114; PDF p. 126.
    pub(super) fn c99_syntax_extension(&mut self, spelling: &'static str, token: Token) {
        if self.pedantic_suppression == 0 {
            self.context.report_extension(
                crate::configuration::Feature::ArrayParameterSyntax,
                spelling,
                token.source_vectors,
            );
        }
    }
}
