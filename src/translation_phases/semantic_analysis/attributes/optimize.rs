//! GCC's `optimize` attribute, and the lists `#pragma GCC optimize` gives
//! the functions after it (`pragma_target.rs`): the options a function is
//! compiled with (`configuration/optimize.rs`).
//! GNU extension: GCC manual, "Common Function Attributes", `optimize`, and
//! "Function Specific Option Pragmas".
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>
//! C99: §6.7, p. 97; PDF p. 109 (declarations, extended by GNU attributes).

use super::{
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    configuration::{
        DiagnosticGroup,
        GccIgnored,
        GccOptions,
        gcc_ignored_option,
        read_optimize_list,
    },
    diagnostics::format_in,
    translation_phases::{
        ErrorSeverity,
        SourceVectors,
        preprocessing::{
            StringTokenType,
            TokenType,
        },
        semantic_analysis::{
            Analyzer,
            SemanticErrorKind,
        },
    },
};

/// One `optimize` list of the declaration being analyzed: its text, where
/// it stands, and whether a pragma gave it, whose own faults the
/// preprocessor reported.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) struct OptimizeText<'s> {
    text:   &'s str,
    source: SourceVectors,
    pragma: bool,
}

impl Analyzer<'_, '_, '_> {
    /// Reads GCC's `optimize` on `subject` under GCC's identity: each
    /// option GCC ignores gets GCC's warning, and the lists join those of
    /// the declaration (`Self::finish_optimize`). Clang knows no such
    /// attribute and ignores it with its unknown-attribute warning, as bcc
    /// does under the other identities.
    /// GNU extension: GCC manual, "Common Function Attributes", `optimize`.
    pub(super) fn optimize_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.gcc_identity() {
            let name = self.context.string_cache.intern(attribute.name);
            self.error(
                SemanticErrorKind::UnknownAttribute,
                attribute.scope_source,
                Some(name),
                None,
            );
            return;
        }
        if !matches!(subject, Subject::Function { .. }) {
            return;
        }
        for token in attribute.arguments.unwrap_or_default() {
            // GCC reads a number as `-O` of it, which changes no meaning.
            if let TokenType::String(StringTokenType::String(id)) = token.kind
                && let Some(text) = self.context.literal_text_in(self.scratch, id, false)
            {
                self.gcc_ignored_options(text, attribute.source);
                self.attributes.optimize_texts.push(OptimizeText {
                    text,
                    source: attribute.source,
                    pragma: false,
                });
            }
        }
    }

    /// Starts the `optimize` lists of a declaration of `subject` with the
    /// pragmas', which GCC puts before the declaration's own
    /// (`decl_attributes` in `attribs.cc`), warning of each option GCC
    /// ignores again, at the declaration, as GCC does.
    pub(super) fn pragma_optimize_attribute(&mut self, subject: Subject) {
        self.attributes.optimize_texts.clear();
        let (true, Subject::Function { .. }, Some(pragma)) =
            (self.gcc_identity(), subject, self.pragma_optimize)
        else {
            return;
        };
        let text = self.scratch.alloc_str(pragma.text);
        let at = self.attributes.declaration_start.unwrap_or(pragma.literal);
        self.gcc_ignored_options(text, at);
        self.attributes.optimize_texts.push(OptimizeText {
            text,
            source: pragma.literal,
            pragma: true,
        });
    }

    /// Warns of each option of `text`, one `optimize` list, that GCC
    /// ignores, in GCC's words, at `source`.
    fn gcc_ignored_options(&mut self, text: &str, source: SourceVectors) {
        for option in text.split(',') {
            let Some((ignored, (prefix, rest))) = gcc_ignored_option(option) else {
                continue;
            };
            let message = match ignored {
                | GccIgnored::Bad => format_in!(
                    self.scratch,
                    "bad option '{prefix}{rest}' to attribute 'optimize'"
                ),
                | GccIgnored::OtherLanguage(languages) => format_in!(
                    self.scratch,
                    "command-line option '{prefix}{rest}' is valid for {languages} but not for C"
                ),
            };
            self.target_warning(DiagnosticGroup::GccAttributes, message, source);
        }
    }

    /// Applies the `optimize` lists of a declaration of `subject` together,
    /// as GCC reads a function's lists, each over the ones before it. bcc
    /// compiles every function with the command line's options: an option
    /// the function may rely on that asks for what bcc does not give is
    /// refused by name; one that only permits more is ignored with a
    /// warning (`-Wattributes`, once per unit and severity), as compiling
    /// without the permission is one of the executions it allows; one that
    /// asks for protection bcc gives per function gives the function its
    /// attribute (`no_stack_protector`, `stack_protect`, `aligned`); the
    /// rest, levels included (which leave the macros alone in an
    /// attribute), change nothing a program can tell. A pragma's lists were
    /// refused or warned of where they stand.
    pub(super) fn finish_optimize(&mut self, subject: Subject) {
        let Subject::Function { binding, .. } = subject else {
            return;
        };
        if self.attributes.optimize_texts.is_empty() {
            return;
        }
        let lists = std::mem::replace(
            &mut self.attributes.optimize_texts,
            crate::util::bump::ArenaVec::new_in(self.scratch),
        );
        let mut texts = crate::util::bump::ArenaVec::new_in(self.scratch);
        texts.extend(lists.iter().map(|list| list.text));
        let command_line = self.context.configuration;
        let list = read_optimize_list(&texts, GccOptions::command_line(command_line), command_line);
        // Whether GCC folds what reading an object decides depends on the
        // level (`Self::unexpanded_beyond_innermost_sizeof`).
        let identity = self.function_identity(binding);
        _ = self
            .functions
            .gcc_levels
            .insert(identity, list.gcc.level.optimize);
        // The list that wrote `option`, the attribute's before a pragma's.
        let written = |option: &str| {
            let contains =
                |list: &&OptimizeText<'_>| list.text.split(',').any(|part| part.trim() == option);
            lists
                .iter()
                .filter(|list| !list.pragma)
                .find(contains)
                .or_else(|| lists.iter().find(contains))
                .copied()
        };
        if let Some(option) = list.refused {
            if let Some(own) = written(option).filter(|list| !list.pragma) {
                let message = format_in!(
                    self.scratch,
                    "bcc does not implement attribute 'optimize' with '{option}': the function \
                     may rely on it"
                );
                self.target_refusal(message, own.source);
            }
            return;
        }
        if let Some(option) = list.ignored
            && let Some(own) = written(option).filter(|list| !list.pragma)
        {
            let severity = self
                .context
                .configuration_at(own.source)
                .diagnostic_severity(DiagnosticGroup::GccAttributes);
            // What a system header, `-w` or the group leaves unreported
            // uses up nothing.
            let configuration = self.context.configuration;
            let severity = severity.filter(|&severity| {
                !(self
                    .context
                    .withholds(ErrorSeverity::Warning, false, own.source)
                    || severity == ErrorSeverity::Warning && configuration.suppress_warnings())
            });
            let bit = match severity {
                | Some(ErrorSeverity::Error) => 2,
                | Some(ErrorSeverity::Warning) => 1,
                | None => 0,
            };
            if self.optimize_ignored & bit != bit {
                self.optimize_ignored |= bit;
                let message = format_in!(
                    self.scratch,
                    "bcc ignores '{option}' in attribute 'optimize': it compiles the function \
                     with the command line's semantics, which the option only relaxes"
                );
                self.target_warning(DiagnosticGroup::GccAttributes, message, own.source);
            }
        }
        let entity = self.entity_of(binding);
        let attributes = self.attributes.entity(entity);
        match list.request.stack_protector {
            | Some(true) => attributes.stack_protect = true,
            | Some(false) => attributes.no_stack_protector = true,
            | None => {},
        }
        attributes.code_alignment = attributes.code_alignment.max(list.request.alignment);
    }
}
