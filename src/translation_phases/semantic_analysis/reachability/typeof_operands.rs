//! The warnings about code that runs which come from a GNU `typeof`'s
//! expression operand under Clang's rules. Clang parses that operand
//! unevaluated, which drops them, but once it knows the operand's type is
//! variably modified it builds the operand again in the context around the
//! `typeof` (`TransformToPotentiallyEvaluated` in `SemaExpr.cpp`), which
//! gives them, unless that context is unevaluated too. Analysis knows the
//! type only after the operand, so each such warning waits for it here: an
//! operand of a non-variably-modified type drops it, and one of a variably
//! modified type gives it again where the `typeof` is. What makes it
//! unevaluated inside the operand, as a `sizeof` there does, still drops it,
//! but a `_Generic`'s controlling operand does not, which Clang builds again
//! as evaluated (`TransformGenericSelectionExpr` in `TreeTransform.h`).
//! C99: §6.7.5.2p5, p. 117; PDF p. 129 (variably modified types);
//! §6.5.3.4p2, p. 80; PDF p. 92. GNU extension: GCC manual, "Typeof".

use crate::{
    configuration::{
        DiagnosticGroup,
        RuleSet,
    },
    translation_phases::{
        SourceVectors,
        parsing::{
            ExtendedType,
            SyntaxOperand,
            syntax::Expression,
        },
        semantic_analysis::{
            Analyzer,
            RelatedNotes,
            SemanticErrorKind,
            Work,
        },
    },
    util::{
        bump::{
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// The `typeof` expression operands being analyzed, innermost last, with
/// the warnings that wait for their types.
pub(in crate::translation_phases::semantic_analysis) struct TypeofOperands<'tu, 's> {
    operands: ArenaVec<'s, Operand>,
    waiting:  ArenaVec<'s, Waiting<'tu>>,
}

/// What made the code unevaluated where a `typeof` operand began, which
/// tells what inside it makes a warning's code unevaluated.
#[derive(Clone, Copy)]
struct Operand {
    sizeof:               Option<usize>,
    reference_context:    Option<usize>,
    unevaluated_operands: u32,
    /// Where its warnings begin in [`TypeofOperands::waiting`].
    start:                usize,
}

/// A warning that waits for the type of the innermost `typeof` operand, as
/// [`Analyzer::warn_if_reachable`] or, if `selected`,
/// [`Analyzer::warn_if_selected`] was asked to give it.
#[derive(Clone, Copy)]
struct Waiting<'tu> {
    anchor:        &'tu Expression<'tu>,
    group:         DiagnosticGroup,
    kind:          SemanticErrorKind,
    site:          SourceVectors,
    name:          Option<StringCacheId>,
    highlights:    [SourceVectors; 2],
    related_notes: RelatedNotes,
    selected:      bool,
}

/// What happens to a warning about code that runs where analysis is now.
pub(in crate::translation_phases::semantic_analysis) enum Fate {
    Give,
    Drop,
    /// It waits for the type of the innermost `typeof` operand.
    Wait,
}

impl<'s> TypeofOperands<'_, 's> {
    pub(in crate::translation_phases::semantic_analysis) fn new(scratch: &'s Bump) -> Self {
        Self {
            operands: ArenaVec::new_in(scratch),
            waiting:  ArenaVec::new_in(scratch),
        }
    }
}

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Enters the context of the `typeof` `syntax`, whose operand's work
    /// follows. Under Clang's rules, the warnings about code that runs in an
    /// expression operand wait for its type: a continuation pushed first
    /// ([`Self::finish_typeof_operand`]) runs once the context around the
    /// `typeof` is back, and one pushed last
    /// ([`Self::begin_typeof_operand`]) once the operand's unevaluated
    /// context is entered.
    pub(in crate::translation_phases::semantic_analysis) fn enter_typeof(
        &mut self,
        syntax: &'tu ExtendedType<'tu>,
        operand_work: impl FnOnce(&mut Self),
    ) {
        let waits = self.context.configuration.compiler_identity().rules() == RuleSet::Clang
            && matches!(
                syntax,
                ExtendedType::Typeof {
                    operand: SyntaxOperand::Expression(_),
                    ..
                }
            );
        if waits {
            self.work.push(Work::TypeofOperandDone(syntax));
        }
        self.enter_reference_context(Some(syntax));
        operand_work(self);
        if waits {
            self.work.push(Work::TypeofOperandBegin);
        }
    }

    /// Starts the innermost `typeof` expression operand, whose unevaluated
    /// context is entered.
    pub(in crate::translation_phases::semantic_analysis) fn begin_typeof_operand(&mut self) {
        let state = &mut self.typeof_operands;
        state.operands.push(Operand {
            sizeof:               self.functions.sizeof,
            reference_context:    self.functions.reference_context,
            unevaluated_operands: self.unevaluated_operands - self.generic_controls,
            start:                state.waiting.len(),
        });
    }

    /// Ends the innermost `typeof` operand, whose type is known: gives its
    /// waiting warnings again here if the type is variably modified, which
    /// keeps them waiting for an enclosing `typeof` operand, and drops them
    /// otherwise.
    pub(in crate::translation_phases::semantic_analysis) fn finish_typeof_operand(
        &mut self,
        syntax: &'tu ExtendedType<'tu>,
    ) {
        let Some(operand) = self.typeof_operands.operands.pop() else {
            return;
        };
        let end = self.typeof_operands.waiting.len();
        let evaluated = self
            .typeof_sites
            .get(&std::ptr::from_ref(syntax).addr())
            .is_some_and(|site| self.types.variably_modified(site.ty));
        if evaluated {
            for index in operand.start..end {
                let warning = self.typeof_operands.waiting[index];
                self.with_related_notes(warning.related_notes, |analyzer| {
                    analyzer.with_highlights(warning.highlights, |analyzer| {
                        if warning.selected {
                            analyzer.warn_if_selected(
                                warning.anchor,
                                warning.group,
                                warning.kind,
                                warning.site,
                                warning.name,
                            );
                        } else {
                            analyzer.warn_if_reachable(
                                warning.anchor,
                                warning.group,
                                warning.kind,
                                warning.site,
                                warning.name,
                            );
                        }
                    });
                });
            }
        }
        // What an enclosing operand keeps waiting came after `end`.
        let waiting = &mut self.typeof_operands.waiting;
        waiting.copy_within(end.., operand.start);
        let kept = waiting.len() - end;
        waiting.truncate(operand.start + kept);
    }

    /// What happens to a warning about code that runs here: Clang drops it
    /// in an unevaluated operand ([`Self::clang_unevaluated`]), unless that
    /// is only the innermost `typeof` operand, whose type decides.
    pub(in crate::translation_phases::semantic_analysis) fn runtime_warning_fate(&self) -> Fate {
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang
            || !self.clang_unevaluated()
        {
            return Fate::Give;
        }
        let Some(operand) = self.typeof_operands.operands.last() else {
            return Fate::Drop;
        };
        if self.functions.sizeof != operand.sizeof
            || self.unevaluated_operands - self.generic_controls != operand.unevaluated_operands
            || self.unevaluated_operand_since(operand.reference_context)
        {
            Fate::Drop
        } else {
            Fate::Wait
        }
    }

    /// Keeps a warning for the type of the innermost `typeof` operand.
    pub(in crate::translation_phases::semantic_analysis) fn wait_for_typeof(
        &mut self,
        anchor: &'tu Expression<'tu>,
        group: DiagnosticGroup,
        kind: SemanticErrorKind,
        site: SourceVectors,
        name: Option<StringCacheId>,
        selected: bool,
    ) {
        self.typeof_operands.waiting.push(Waiting {
            anchor,
            group,
            kind,
            site,
            name,
            highlights: self.highlights,
            related_notes: self.related_notes,
            selected,
        });
    }
}
