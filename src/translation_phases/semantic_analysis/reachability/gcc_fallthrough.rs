//! GCC's `-Wimplicit-fallthrough` and its check of where a `fallthrough`
//! statement stands. GCC asks neither question of a control-flow graph: as
//! it gimplifies a `switch`, it reads the flat statement sequence the body
//! became, and at each label looks at the statement left just before it.
//! So the answers follow the shape of GCC's lowering, which this module
//! reproduces as far as the check reads it ([`sequence::Gimple`]):
//!
//! ```c
//! case 1: g(1);                 /* call, label: "may fall through"       */
//! case 2: if (c) return;        /* `if (c) goto T; else goto F; T: return;
//!                                  F:`: F is a label the `if` falls to   */
//! case 3: while (c) g(3);       /* `goto C; B: g(3); C: if (c) goto B;
//!                                  else goto E; E:`: E likewise          */
//! case 4: for (;;) g(4);        /* ends in `goto`: quiet                 */
//! case 5: g(5); /* FALLTHRU */  /* the comment marks the next label      */
//! case 6: g(6); break;
//! }
//! ```
//!
//! A label warns when the statement before it may fall through, or is the
//! false label of a condition; never when the label's own statements begin
//! with a jump, or when a comment or a `fallthrough` statement precedes it.
//! Code that cannot run counts like any other, but a constant condition is
//! folded first, as GCC's front end folds it. The lowering is GCC 14's at
//! `-O0`.
//!
//! A label warns only where that answer is certain. Where the lowering
//! approximates a step of GCC's (folding beyond integer constant
//! expressions, the operands of a conditional expression statement, a call
//! that does not return inside an expression, a `const` or `pure` call, a
//! statement expression, the `break` GCC drops), it notes where the step's
//! statements end ([`Lowering::approximate`]), and a label after it stays
//! quiet unless plain statements follow: bcc may miss a warning GCC gives,
//! but gives none GCC would not, which would fail a `-Wextra -Werror` build.
//!
//! Read [`Analyzer::gcc_fallthrough`] first, then `lowering.rs` for the
//! statements and `checking.rs` for what is asked of them.
//!
//! Files by role:
//! - Lowering: `lowering.rs` appends GCC's statements for each statement and
//!   declaration, with the scopes GCC ends in a `finally`; `expressions.rs`
//!   those of an expression statement, after the folding GCC's front end does;
//!   `objects.rs` says which objects GCC keeps in registers, and so whether a
//!   call's value is stored by the call itself; `operands.rs` which operands
//!   folding takes for one, and what an expression evaluated for nothing
//!   leaves; `sequence.rs` holds the statements and the questions `gimple.cc`
//!   asks of them.
//! - Checking: `checking.rs` reads a `switch` body's labels and takes out its
//!   `fallthrough` statements.
//! - Reporting: `emission.rs` says which functions GCC lowers, and in what
//!   order; `reporting.rs` words what was held for the end of the unit.
//!
//! GCC: `warn_implicit_fallthrough_r`, `collect_fallthrough_labels`,
//! `should_warn_for_implicit_fallthrough`, `expand_FALLTHROUGH_r`,
//! `gimplify_cond_expr` and `shortcut_cond_expr` in `gimplify.cc`;
//! `genericize_c_loop` in `c-gimplify.cc`.
//! C99: §6.8.4.2, pp. 134-135; PDF pp. 146-147; §5.1.1.3p1, p. 11; PDF
//! p. 23. C23: §6.7.13.6, pp. 146-147; PDF pp. 159-160.

// Lowering.
mod expressions;
mod lowering;
mod objects;
mod operands;
mod sequence;

// Checking.
mod checking;

// Reporting.
mod emission;
mod reporting;

use emission::Emission;
pub(in crate::translation_phases::semantic_analysis) use emission::{
    EmittedFunction,
    HeldFunction,
};
pub(in crate::translation_phases::semantic_analysis) use reporting::LateFallthrough;
use rustc_hash::FxBuildHasher;
use sequence::{
    Gimple,
    Switch,
};

use super::{
    Analyzer,
    fallthrough::FunctionMarks,
};
use crate::{
    translation_phases::{
        SourceVectors,
        parsing::syntax::Statement,
        semantic_analysis::unused::GccLocation,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Checks each `switch` of the function body `body`, innermost first,
    /// as GCC gimplifies them, and holds what it finds for the end of the
    /// unit, where GCC lowers the functions; `binding` is the function's.
    pub(super) fn gcc_fallthrough(
        &mut self,
        binding: Option<usize>,
        body: &'tu Statement<'tu>,
        marks: FunctionMarks,
    ) {
        // `-fsyntax-only` gimplifies nothing.
        if self.context.configuration.syntax_only() {
            return;
        }
        let emission = self.gcc_emission(binding);
        if emission == Emission::Never {
            return;
        }
        let held = self.unused.late_return_flow.len();
        let invalid = self.unused.late_invalid_fallthrough.len();
        let mut lowering = Lowering {
            sequence:              ArenaVec::new_in(self.scratch),
            labels:                0,
            breaks:                ArenaVec::new_in(self.scratch),
            continues:             ArenaVec::new_in(self.scratch),
            switches:              ArenaVec::new_in(self.scratch),
            function:              binding,
            bindings:              None,
            declared:              lowering::Declared::default(),
            statement_expressions: marks.statement_expression(),
            folded:                ArenaMap::with_hasher_in(FxBuildHasher, self.scratch),
            generic_falls:         ArenaMap::with_hasher_in(FxBuildHasher, self.scratch),
            scope_ends:            ArenaMap::with_hasher_in(FxBuildHasher, self.scratch),
            approximated:          ArenaVec::new_in(self.scratch),
            approximated_starts:   ArenaVec::new_in(self.scratch),
        };
        self.gcc_lower(&mut lowering, body);
        // What is left outside every `switch` reaches GCC's expansion,
        // which rejects it.
        let function = match (emission, binding) {
            | (Emission::Always, _) | (_, None) => None,
            | (_, Some(binding)) => Some((self.function_identity(binding), binding)),
        };
        let identity = function.map(|(identity, _)| identity);
        for index in 0..lowering.sequence.len() {
            if let Gimple::Fallthrough { at } = lowering.sequence[index] {
                self.unused.late_invalid_fallthrough.push((identity, at));
            }
        }
        // A function GCC may not lower keeps its warnings apart until the
        // unit's end says whether it does.
        if let Some((identity, binding)) = function
            && (self.unused.late_return_flow.len() != held
                || self.unused.late_invalid_fallthrough.len() != invalid)
        {
            let start = self.unused.late_when_used_entries.len();
            for index in held..self.unused.late_return_flow.len() {
                let entry = self.unused.late_return_flow[index];
                self.unused.late_when_used_entries.push(entry);
            }
            self.unused.late_return_flow.truncate(held);
            let end = self.unused.late_when_used_entries.len();
            self.unused.late_when_used.push(HeldFunction {
                identity,
                binding,
                emission,
                entries: start..end,
            });
        }
    }
}

/// The sequence being built.
struct Lowering<'s> {
    sequence:              ArenaVec<'s, Gimple>,
    labels:                u32,
    /// The label a `break` jumps to, innermost last, whether one does, and
    /// the statement it leaves, by identity, which a C2y named `break`
    /// names.
    breaks:                ArenaVec<'s, (u32, bool, usize)>,
    continues:             ArenaVec<'s, (u32, bool, usize)>,
    switches:              ArenaVec<'s, Switch>,
    /// The function's binding, after which its own declarations' come.
    function:              Option<usize>,
    /// Those bindings by where each name is declared, once one is asked
    /// for.
    bindings:              Option<ArenaMap<'s, SourceVectors, usize>>,
    /// What the declaration a label stands before says of its scope.
    declared:              lowering::Declared,
    /// Whether the function has a statement expression to look for in
    /// its expressions.
    statement_expressions: bool,
    /// What folding made of each `&&` and `||` it was asked about, by the
    /// expression's address.
    folded:                ArenaMap<'s, usize, expressions::Folded>,
    /// Whether each block lowered so far may fall through as GCC's front
    /// end asks it (`block_may_fallthru`), by the block's address.
    generic_falls:         ArenaMap<'s, usize, bool>,
    /// What ends each closed scope, by its index ([`Lowering::close`]).
    scope_ends:            ArenaMap<'s, usize, Option<(sequence::Previous, Option<GccLocation>)>>,
    /// Where the sequence reached when its statements came to depend on a
    /// step of GCC's that the lowering only approximates, in order
    /// ([`Lowering::approximate`]).
    approximated:          ArenaVec<'s, usize>,
    /// Those of [`Self::approximated`] where the approximated statements
    /// begin, which GCC may begin with a jump or leave out
    /// ([`Lowering::approximate_start`]).
    approximated_starts:   ArenaVec<'s, usize>,
}
