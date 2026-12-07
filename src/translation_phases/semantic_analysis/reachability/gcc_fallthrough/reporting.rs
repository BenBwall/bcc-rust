//! The words for what GCC's check held for the end of the unit.
//! C99: §5.1.1.3p1, p. 11; PDF p. 23. C23: §6.7.13.6, pp. 146-147; PDF
//! pp. 159-160.

use crate::{
    configuration::DiagnosticGroup as G,
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            Analyzer,
            SemanticErrorKind,
            unused::GccLocation,
        },
    },
    util::string_cache::StringCacheId,
};

impl Analyzer<'_, '_, '_> {
    /// Reports one of the warnings [`Self::gcc_fallthrough`] held.
    pub(in crate::translation_phases::semantic_analysis) fn report_late_fallthrough(
        &mut self,
        entry: LateFallthrough,
    ) {
        match entry {
            | LateFallthrough::Falls { at, here } => {
                if self.context.gcc_fallthrough_off_in_unit() {
                    return;
                }
                let name = self
                    .context
                    .string_cache
                    .intern("this statement may fall through");
                // GCC asks where the statement is spelled.
                if self.context.spelled_in_system_header(at.caret)
                    && !self.context.configuration.system_header_warnings()
                {
                    return;
                }
                // A label a system header's macro writes is where the
                // macro is invoked, as GCC places any location in a
                // system macro
                // (`expansion_point_location_if_in_system_header`).
                let here = if self.context.in_system_macro(here) {
                    self.context.file_location(here)
                } else {
                    here
                };
                self.with_gcc_extent(at.extent, |analyzer| {
                    analyzer.group_diagnostic(
                        G::ImplicitFallthrough,
                        SemanticErrorKind::Fallthrough(G::ImplicitFallthrough),
                        at.caret,
                        Some(name),
                        Some(here),
                    );
                });
            },
            | LateFallthrough::Misplaced(site) => {
                let name = self
                    .context
                    .string_cache
                    .intern("attribute 'fallthrough' not preceding a case label or default label");
                self.group_diagnostic(
                    G::FallthroughPlacement,
                    SemanticErrorKind::Fallthrough(G::FallthroughPlacement),
                    site,
                    Some(name),
                    None,
                );
            },
        }
    }

    /// Reports the `fallthrough` statements outside every `switch`, which
    /// GCC rejects as it expands the functions, after it has lowered them
    /// all and only if nothing was an error until then; `lowered` names
    /// the functions it lowered because something uses them.
    pub(in crate::translation_phases::semantic_analysis) fn report_invalid_fallthrough(
        &mut self,
        lowered: &[StringCacheId],
    ) {
        if self.context.error_count() != 0 {
            return;
        }
        for index in 0..self.unused.late_invalid_fallthrough.len() {
            let (function, site) = self.unused.late_invalid_fallthrough[index];
            if function.is_none_or(|function| lowered.contains(&function)) {
                self.fallthrough_error(site, "invalid use of attribute 'fallthrough'");
            }
        }
    }
}

/// What GCC holds for the end of the unit.
#[derive(Clone, Copy)]
pub(in crate::translation_phases::semantic_analysis) enum LateFallthrough {
    /// The statement at `at` may fall through to the label `here`.
    Falls {
        at:   GccLocation,
        here: SourceVectors,
    },
    /// A `fallthrough` statement that precedes no `case` label.
    Misplaced(SourceVectors),
}
