//! GCC's `optimize` attribute: the options its function is compiled with
//! (`configuration/optimize.rs`).
//! GNU extension: GCC manual, "Common Function Attributes", `optimize`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>
//! C99: §6.7, p. 97; PDF p. 109 (declarations, extended by GNU attributes).

use super::{
    entities::Subject,
    written::WrittenAttribute,
};
use crate::{
    configuration::{
        DiagnosticGroup,
        read_optimize_list,
    },
    diagnostics::format_in,
    translation_phases::{
        preprocessing::{
            StringTokenType,
            TokenType,
        },
        semantic_analysis::{
            Analyzer,
            UnsupportedAttribute,
        },
    },
    util::bump::ArenaVec,
};

impl Analyzer<'_, '_, '_> {
    /// Applies GCC's `optimize` to `subject` under GCC's identity. bcc
    /// compiles every function with the command line's options: an option
    /// the function may rely on that asks for more is refused by name; one
    /// that only permits more is ignored with a warning (`-Wattributes`,
    /// once per unit), as compiling without the permission is one of the
    /// executions it allows; the rest, levels included (which leave the
    /// macros alone in an attribute), change nothing a program can tell.
    /// Clang knows no such attribute, and its identity ignores it.
    /// GNU extension: GCC manual, "Common Function Attributes", `optimize`.
    pub(super) fn optimize_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.gcc_identity() || !matches!(subject, Subject::Function { .. }) {
            return;
        }
        let mut texts = ArenaVec::new_in(self.scratch);
        for token in attribute.arguments.unwrap_or_default() {
            // GCC reads a number as `-O` of it, which changes no meaning.
            if let TokenType::String(StringTokenType::String(id)) = token.kind
                && let Some(text) = self.context.literal_text_in(self.scratch, id, false)
            {
                texts.push(text);
            }
        }
        let command_line = self.context.configuration;
        let list = read_optimize_list(texts.iter().copied(), command_line, command_line);
        if list.refused.is_some() {
            self.refuse(UnsupportedAttribute::OptimizeMeaning, attribute.source);
            return;
        }
        if let Some(option) = list.ignored
            && !self.optimize_ignored
        {
            self.optimize_ignored = true;
            let message = format_in!(
                self.scratch,
                "bcc ignores '{option}' in attribute 'optimize': it compiles the function with \
                 the command line's semantics, which the option only relaxes"
            );
            self.target_warning(DiagnosticGroup::GccAttributes, message, attribute.source);
        }
    }
}
