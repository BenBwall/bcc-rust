//! Constant rounding modes (`#pragma STDC FENV_ROUND`) in lowering. In the
//! scope of a pragma that names a constant mode
//! ([`FunctionLowerer::static_rounding`]), each instruction that rounds (a
//! floating `+`, `-`, `*` or `/`, and a conversion to a floating type that
//! may round), each call of libgcc's complex `*` and `/` routines
//! (`complex.rs`) and each call of a library function Clang computes in the
//! constant mode runs bracketed: the dynamic mode is read, the constant
//! mode installed, the operation run, and the dynamic mode installed again
//!
//! ```text
//! v1 = save_rounding
//! v2 = iconst.i32 2
//! set_rounding v2
//! v3 = fadd.f64 v0, v4
//! restore_rounding v1
//! ```
//!
//! as C23's own note describes the implementation with `fesetround`. Each
//! operation restores the mode before anything else runs, so every exit
//! from the scope (`goto`, `break`, `return`, `longjmp`) leaves with the
//! dynamic mode, a function the scope calls runs in it, and `fegetround`
//! reads it, as C23 requires; and a call in the scope that changes the
//! dynamic mode changes what the next bracket restores. `FE_TONEAREST` is
//! bracketed too: where `FENV_ACCESS` is on the dynamic mode may be
//! another. A nested pragma that names `FE_DYNAMIC` ends the bracketing
//! until its compound statement ends.
//!
//! Clang 23 marks the same operations with the constant mode
//! (`round.upward` on LLVM's constrained intrinsics) but never changes the
//! hardware's mode, so its code computes them in the dynamic mode unless
//! LLVM folds them; bcc installs the mode the IR claims. The calls are the
//! ones Clang turns into constrained intrinsics that take a rounding mode:
//! `fma`, `rint` and `nearbyint` always, and under `-fno-math-errno` the
//! math functions LLVM has such intrinsics for (`sqrt`, `pow`, `sin`, `exp`,
//! `lrint` and the rest of [`CLANG_ROUNDED_WITHOUT_ERRNO`]); other calls run
//! in the dynamic mode, as C23 requires of every function its table does
//! not list (`middle-end.md`, "Constant rounding modes").
//!
//! C23 (N3220): §7.6.2 paragraphs 2-5, pp. 213-214; PDF pp. 226-227.

use super::{
    FunctionLowerer,
    work::Task,
};
use crate::{
    configuration::LibraryBuiltins,
    ir::{
        InstData,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        parsing::syntax::{
            Expression,
            ExpressionType,
            Statement,
        },
        pragma_fenv::RoundingDirection,
    },
};

/// The library functions whose calls Clang 23 makes constrained
/// intrinsics with a rounding mode argument whatever `-fmath-errno` says:
/// they set no `errno`.
const CLANG_ROUNDED: &[&str] = &["fma", "rint", "nearbyint"];

/// The ones it makes such intrinsics only under `-fno-math-errno`.
const CLANG_ROUNDED_WITHOUT_ERRNO: &[&str] = &[
    "sqrt", "pow", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh",
    "exp", "exp2", "log", "log10", "log2", "lrint", "llrint",
];

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// Enters the compound statement `s`, which sets the rounding direction
    /// its `FENV_ROUND` pragma names until it ends.
    pub(super) fn enter_static_rounding(&mut self, s: &Statement<'_>) {
        let Some(direction) = self
            .unit
            .context
            .fenv_blocks
            .get(&std::ptr::from_ref(s).addr())
            .and_then(|block| block.round)
        else {
            return;
        };
        self.tasks
            .push(Task::RestoreStaticRounding(self.static_rounding));
        self.static_rounding = direction.constant();
    }

    /// The `FLT_ROUNDS` number of the constant mode `inst` runs in, if it is
    /// an instruction that rounds in the scope of one.
    pub(super) fn constant_mode_of(&self, inst: &InstData) -> Option<u8> {
        let mode = self.static_rounding?.flt_rounds()?;
        let rounds = match *inst {
            | InstData::Binary { opcode, ty, .. } =>
                ty.is_float()
                    && matches!(
                        opcode,
                        Opcode::Fadd | Opcode::Fsub | Opcode::Fmul | Opcode::Fdiv
                    ),
            | InstData::Unary { opcode, .. } =>
                matches!(opcode, Opcode::Fptrunc | Opcode::Sitofp | Opcode::Uitofp),
            | _ => false,
        };
        rounds.then_some(mode)
    }

    /// Installs constant mode `mode` and returns the dynamic mode it
    /// replaced, for [`Self::restore_rounding`].
    pub(super) fn install_rounding(&mut self, mode: u8) -> Value {
        let saved = self.nullary_unbracketed(Opcode::SaveRounding, Type::I32);
        let mode = self.iconst(Type::I32, i128::from(mode));
        self.set_rounding(mode);
        saved
    }

    /// Installs the dynamic state `saved` again.
    pub(super) fn restore_rounding(&mut self, saved: Value) {
        _ = self.draft.push(
            super::ssa::Op::Inst(InstData::Unary {
                opcode: Opcode::RestoreRounding,
                ty:     Type::I32,
                arg:    saved,
            }),
            None,
        );
    }

    fn set_rounding(&mut self, mode: Value) {
        _ = self.draft.push(
            super::ssa::Op::Inst(InstData::Unary {
                opcode: Opcode::SetRounding,
                ty:     Type::I32,
                arg:    mode,
            }),
            None,
        );
    }

    fn nullary_unbracketed(&mut self, opcode: Opcode, ty: Type) -> Value {
        self.draft
            .push(
                super::ssa::Op::Inst(InstData::Nullary { opcode, ty }),
                Some(ty),
            )
            .expect("the instruction has a result")
    }

    /// The constant mode a call of the function `binding`, whose callee is
    /// `callee`, runs in: in the scope of one, a library function that
    /// Clang computes in it, called by its standard name or its
    /// `__builtin_` spelling.
    pub(super) fn constant_mode_of_call(
        &self,
        binding: usize,
        callee: &Expression<'_>,
    ) -> Option<u8> {
        let mode = self.static_rounding?.flt_rounds()?;
        let data = self.unit.sema.bindings[binding];
        let mut callee = callee;
        while let ExpressionType::Parenthesized { expression } = callee.kind {
            callee = expression;
        }
        let ExpressionType::Identifier(name) = callee.kind else {
            return None;
        };
        let spelled = self
            .unit
            .context
            .string_cache
            .at(name.name)
            .trim_end_matches('\0');
        let (builtin, name) = match spelled.strip_prefix("__builtin_") {
            | Some(name) => (true, name),
            | None => (false, spelled),
        };
        let base = ["f", "l", ""].into_iter().find_map(|suffix| {
            let base = name.strip_suffix(suffix)?;
            (CLANG_ROUNDED.contains(&base) || CLANG_ROUNDED_WITHOUT_ERRNO.contains(&base))
                .then_some(base)
        })?;
        // The C library's function itself: by its own symbol (an `__asm__`
        // label naming another one makes the program's function of it, as
        // Clang 23 calls `@own` plainly), not defined in this unit, and a
        // builtin by the options. The bracket installs the mode for the
        // callee alone, so a function that could jump out of it (`longjmp`)
        // must not be one of the program's (C23 §7.6.2p4: any other
        // function sees the dynamic mode).
        let symbol_of = |binding| {
            self.unit
                .sema
                .symbol_name(binding, self.unit.context)
                .map(|symbol| symbol.trim_end_matches('\0'))
        };
        let own = match symbol_of(binding) {
            | Some(symbol) =>
                (symbol != name && symbol != spelled)
                    || self.unit.sema.functions.iter().any(|record| {
                        record
                            .binding
                            .is_some_and(|defined| symbol_of(defined) == Some(symbol))
                    }),
            | None => !builtin,
        };
        let library = !own
            && data.linkage == crate::translation_phases::semantic_analysis::Linkage::External
            && (builtin
                || match self.unit.module.library_builtins() {
                    | LibraryBuiltins::All => true,
                    | LibraryBuiltins::None => false,
                    | LibraryBuiltins::Except(names) => !names.contains(&name),
                });
        let rounded = CLANG_ROUNDED.contains(&base)
            || self.unit.module.fast_math().no_math_errno
                && CLANG_ROUNDED_WITHOUT_ERRNO.contains(&base);
        (library && rounded).then_some(mode)
    }
}

/// The direction a function definition starts in: the file-scope one
/// semantic analysis recorded for it, if any.
pub(super) fn function_rounding(
    context: &crate::translation_phases::Context<'_>,
    definition: usize,
) -> Option<RoundingDirection> {
    context
        .fenv_functions
        .get(&definition)
        .and_then(|direction| direction.constant())
}
