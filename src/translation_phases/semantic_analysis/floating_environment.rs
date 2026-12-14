//! Where the floating environment is accessible, and what that does to
//! folding. `#pragma STDC FENV_ACCESS ON` (placed by the parser,
//! `pragma_fenv.rs`) or `-frounding-math` lets the program change the
//! rounding mode and test the exception flags. There a floating constant
//! expression in a function body is evaluated at execution time, in the
//! current rounding mode and raising its exceptions then: bcc gives such an
//! expression no folded value when an operation in it is inexact or raises
//! any exception, so lowering emits the operation, as Clang's evaluator
//! fails such an operation under dynamic rounding or strict exceptions and
//! GCC's folder keeps an inexact one under `-frounding-math`. An exact
//! operation that raises nothing still folds, since its value and flags
//! are the same in every mode. A floating constant itself (`0.1`) is
//! converted during translation, to nearest, as both compilers do; the
//! initializer of an object with static or thread storage duration and an
//! expression a context requires to be constant are evaluated during
//! translation in the default modes, raising nothing.
//!
//! C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §F.7.2 paragraph 1,
//! p. 448; PDF p. 460; §F.7.3 paragraph 1, p. 449; PDF p. 461; §F.7.4
//! paragraphs 1-3, p. 449; PDF p. 461; §F.7.5 paragraph 1, p. 450; PDF
//! p. 462; §6.6 paragraph 4 footnote 98, p. 95; PDF p. 107.

use super::{
    Analyzer,
    ExpressionInfo,
    Work,
    errors::SemanticErrorKind,
};
use crate::{
    configuration::RuleSet,
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
            Statement,
        },
        pragma_fenv::FenvPlacement,
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Whether a floating operation analyzed now runs in the program's
    /// floating environment, so that one that is inexact or raises an
    /// exception keeps no folded value ([`Self::drop_dynamic_value`]): the
    /// environment is accessible here and the operation is evaluated at
    /// execution time ([`Self::translation_time`]).
    /// C99: §F.7.4 paragraph 2, p. 449; PDF p. 461.
    pub(super) fn dynamic_floating(&self) -> bool {
        self.fenv_access && (!self.translation_time() || self.runtime_array_bound())
    }

    /// Whether the expression analyzed now is an array bound in a function
    /// or in a parameter list (a definition evaluates its parameters'
    /// bounds on entry, and a prototype's bound is no constant either way)
    /// that is not the initializer of a static object: such a bound is a
    /// context [`Self::translation_time`] counts as constant, but where the
    /// environment is accessible an operation in it that is inexact or
    /// raises an exception keeps no value, so the bound is not an integer
    /// constant expression and the array has variable length, its bound
    /// evaluated at execution time, as GCC under `-frounding-math` and
    /// Clang under strict floating point make it (an object with static
    /// storage duration then may not have that type).
    /// C99: §6.7.5.2 paragraphs 2 and 4, p. 116; PDF p. 128; §F.7.4
    /// paragraph 2, p. 449; PDF p. 461.
    fn runtime_array_bound(&self) -> bool {
        self.array_bound_typing
            && !self.initializing_static()
            && (self.functions.current.is_some()
                || self.scopes[self.scope].kind == super::ScopeKind::Prototype)
    }

    /// Drops the value `info` folded for `e` when the operation `e` performs
    /// in a [`Self::dynamic_floating`] place raised an exception (`raised`,
    /// from the software floating library and the conversions that note
    /// one): inexact, overflow, underflow, invalid or division by zero. A
    /// floating constant, a name and the expressions that only pass an
    /// operand's value on keep theirs; they compute nothing.
    pub(super) fn drop_dynamic_value(
        &self,
        e: &'tu Expression<'tu>,
        info: &mut ExpressionInfo<'tu>,
        raised: bool,
    ) {
        use ExpressionType as E;
        if !raised
            || !self.dynamic_floating()
            || matches!(
                e.kind,
                E::Constant(_)
                    | E::Identifier(_)
                    | E::Parenthesized { .. }
                    | E::Generic(_)
                    | E::StringLiteral(_)
            )
        {
            return;
        }
        info.integer = None;
        info.set_floating(None);
        info.set_binary128(None);
        info.ice = false;
    }

    /// Enters the compound statement `s`, which sets the access its pragma
    /// asks for until it ends.
    pub(super) fn enter_fenv_block(&mut self, s: &'tu Statement<'tu>) {
        if let Some(&on) = self.context.fenv_blocks.get(&std::ptr::from_ref(s).addr()) {
            self.work.push(Work::RestoreFenvAccess(self.fenv_access));
            self.fenv_access = on || self.context.configuration.rounding_math();
        }
    }

    /// The access in effect at file scope for the external declaration that
    /// ends before output token `end`: `-frounding-math`, or else the last
    /// file-scope pragma before that end. A pragma misplaced inside the
    /// declaration counts from the declaration's start.
    pub(super) fn file_fenv_access(&self, end: usize) -> bool {
        if self.context.configuration.rounding_math() {
            return true;
        }
        let pragmas = &self.context.fenv_pragmas;
        pragmas[..pragmas.partition_point(|pragma| pragma.position < end)]
            .iter()
            .rev()
            .find(|pragma| pragma.placement == FenvPlacement::FileScope)
            .is_some_and(|pragma| pragma.on)
    }

    /// Refuses each `#pragma STDC FENV_ACCESS` that stands neither between
    /// external declarations (an output-token ordinal in `root_ends`, or 0)
    /// nor before the first item of a compound statement, as Clang does.
    /// GCC ignores the pragma wherever it stands.
    pub(super) fn check_fenv_placement(&mut self, root_ends: &[usize]) {
        if self.context.configuration.compiler_identity().rules() != RuleSet::Clang {
            return;
        }
        for index in 0..self.context.fenv_pragmas.len() {
            let pragma = self.context.fenv_pragmas[index];
            let misplaced = match pragma.placement {
                | FenvPlacement::BlockStart => false,
                | FenvPlacement::BlockMisplaced => true,
                | FenvPlacement::FileScope =>
                    pragma.position != 0 && root_ends.binary_search(&pragma.position).is_err(),
            };
            if misplaced {
                self.error(
                    SemanticErrorKind::MisplacedFenvAccess,
                    pragma.source,
                    None,
                    None,
                );
            }
        }
    }
}
