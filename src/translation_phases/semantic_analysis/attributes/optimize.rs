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
    configuration::refuses_optimize_option,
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
};

impl Analyzer<'_, '_, '_> {
    /// Applies GCC's `optimize` to `subject` under GCC's identity: an option
    /// that changes what the program means is refused by name, and the
    /// others, levels included (which leave the macros alone in an
    /// attribute), change nothing bcc must honor. Clang knows no such
    /// attribute, and its identity ignores it.
    /// GNU extension: GCC manual, "Common Function Attributes", `optimize`.
    pub(super) fn optimize_attribute(&mut self, subject: Subject, attribute: WrittenAttribute<'_>) {
        if !self.gcc_identity() || !matches!(subject, Subject::Function { .. }) {
            return;
        }
        for token in attribute.arguments.unwrap_or_default() {
            let text = match token.kind {
                | TokenType::String(StringTokenType::String(id)) =>
                    self.context.literal_text_in(self.scratch, id, false),
                // GCC reads a number as `-O` of it.
                | _ => continue,
            };
            let Some(text) = text else {
                continue;
            };
            let configuration = self.context.configuration;
            if text
                .split(',')
                .any(|option| refuses_optimize_option(option, false, configuration))
            {
                self.refuse(UnsupportedAttribute::OptimizeMeaning, attribute.source);
                return;
            }
        }
    }
}
