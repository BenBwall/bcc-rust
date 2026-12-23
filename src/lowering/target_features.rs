//! What an x86 `target` attribute asks of the code lowering emits. Semantic
//! analysis read the attribute
//! (`semantic_analysis/attributes/function_target.rs`); the IR function carries
//! its features to the back ends (`symbols.rs`). Here lowering refuses the
//! emitted functions it cannot honor, and the calls both compilers refuse,
//! which they check only in code they emit:
//!
//! - A direct call of an `always_inline` function whose features the calling
//!   function lacks, when either has a `target` attribute: the function would
//!   be expanded into code that may not use its instructions. Clang names the
//!   first feature missing (`CodeGenFunction::checkTargetFeatures`); GCC
//!   reports that inlining failed (`ix86_can_inline_p`). Without either
//!   attribute both functions have the command line's features. Intrinsics of
//!   bcc's headers whose functions carry `target` are checked this way.
//! - A call of an x86 builtin that needs a feature the calling function lacks,
//!   which Clang names ("needs target feature"; GCC declares such a builtin
//!   only where a target enables its feature, and bcc gives GCC's words for its
//!   reading). A call the function's features allow is expanded (`x86.rs`), or
//!   refused as an unsupported builtin where lowering does not expand the
//!   builtin.
//! - A function turning off a feature every function bcc compiles uses (x87,
//!   SSE2 and their kin), or asking for general registers only.
//! - A function whose attribute turns AVX or AVX-512 on or off where bcc's own
//!   calls pass a vector of 32 bytes or more in registers, as they do under the
//!   command line's AVX: LLVM would give the function's vectors the registers
//!   its own features allow, and its callers others.
//!
//! A feature the command line lends (an ignored `-march=`'s up to SSE4.2, or
//! any of those under `cl` and TCC; `target/x86_features.rs`) is no reason to
//! refuse either of the first two calls: the calling function borrows it, and
//! its code gets it when its body is installed, so that LLVM may select the
//! instruction there and the inliner may expand the intrinsic's function into
//! it. An `always_inline` function that borrowed is expanded into its callers
//! in turn, by bcc's inliner and LLVM's, whatever the bodies' order: once
//! every body is installed, each function calling one directly borrows what
//! its code uses, as far as those calls reach, or is refused when its own
//! `target` attribute turned the feature off (`Unit::lend_through_inlining`).
//! Under GCC and Clang the whole unit has these features, so such a call
//! needs nothing of the calling function there.
//!
//! GNU extension: GCC manual, "x86 Function Attributes", `target`, and
//! "Common Function Attributes", `always_inline`. Clang extension: Clang
//! Attributes Reference, "target".

use super::{
    Construct,
    FunctionLowerer,
    LoweringError,
    LoweringErrorKind,
    module_items::{
        Unit,
        at,
    },
};
use crate::{
    builtins::{
        BuiltinFamily,
        BuiltinOperation,
    },
    ir::{
        FuncId,
        InlineControl,
    },
    target::{
        FunctionTarget,
        LentFeatures,
    },
    translation_phases::{
        SourceVectors,
        parsing::syntax::Expression,
        semantic_analysis::{
            Callee,
            Inlining,
            Linkage,
            TypeKind,
            UnsupportedAttribute,
        },
    },
    util::bump::ArenaVec,
};

impl Unit<'_, '_, '_> {
    /// Refuses the definition of function `binding` when its `target`
    /// attribute asks what bcc cannot compile, at its name.
    pub(super) fn check_function_target(&self, binding: usize) -> Result<(), LoweringError> {
        let source = self.sema.bindings[binding].name.source_vectors;
        let Some(target) = self.code_target(binding) else {
            return Ok(());
        };
        if target.refused() {
            return Err(LoweringError::unsupported(
                Construct::Attribute(UnsupportedAttribute::TargetBaseline),
                source,
            ));
        }
        if target.x87_math() {
            return Err(LoweringError::unsupported(
                Construct::Attribute(UnsupportedAttribute::TargetX87Math),
                source,
            ));
        }
        if target.without_evex512() {
            return Err(LoweringError::unsupported(
                Construct::Attribute(UnsupportedAttribute::TargetNoEvex512),
                source,
            ));
        }
        // Another object can reach an external function, whose refusal
        // `check_foreign_vectors` gives. An internal one that changes only
        // AVX512F has only direct callers, which `check_call_features`
        // refuses where they lack its features, or passes its vectors as its
        // compiler does (`Unit::function_vectors`).
        let threshold = match self.target_vector_threshold(binding) {
            | Some(64) if !self.reached_elsewhere(binding) || self.own_vectors(binding) => None,
            | threshold => threshold,
        };
        if self.sema.bindings[binding].linkage == Linkage::Internal
            && self.moves_vector_registers(binding)
            && let Some(threshold) = threshold
        {
            let TypeKind::Function {
                result, parameters, ..
            } = self.sema.types.kind(self.sema.bindings[binding].ty)
            else {
                return Ok(());
            };
            for ty in parameters.iter().copied().chain([result]) {
                if super::wide_vectors::widest_vector(&self.sema.types, ty)
                    .map_err(|kind| at(kind, source))?
                    >= threshold
                {
                    return Err(LoweringError::unsupported(
                        Construct::TargetVectorRegisters,
                        source,
                    ));
                }
            }
        }
        Ok(())
    }

    /// Whether function `binding`'s `target` attribute changes the registers
    /// its vectors of 32 bytes and more travel in, in the code LLVM writes
    /// for it, from those bcc's calls use: the command line has AVX, which
    /// gives such vectors registers, and the attribute turns AVX off or
    /// AVX-512 on.
    pub(super) fn moves_vector_registers(&self, binding: usize) -> bool {
        self.context.configuration.code_options().x86_features.avx()
            && self.target_vector_abi(binding)
    }

    /// [`Self::moves_vector_registers`] for the code of function `binding`'s
    /// body being lowered, a version's or a clone's own included
    /// ([`Self::code_target`]).
    pub(super) fn body_moves_vector_registers(&self, binding: usize) -> bool {
        self.context.configuration.code_options().x86_features.avx()
            && self.vector_abi_under(self.code_target(binding))
    }

    /// Function `binding`'s `target` attribute, read over the command line.
    /// A multiversioned function has none of its own: calls reach its
    /// versions through the resolver, and Clang passes their arguments as
    /// the unit's features have them; a version's body has its version's
    /// features ([`Self::code_target`]).
    pub(super) fn attribute_target(&self, binding: usize) -> Option<&FunctionTarget> {
        if self.target_versions(binding).is_some() {
            return None;
        }
        self.sema
            .entity_attributes(binding)
            .and_then(|attributes| attributes.target)
    }
}

impl<'tu> FunctionLowerer<'_, '_, 'tu, '_, '_> {
    /// Refuses a call `e` of an x86 builtin that needs a feature this
    /// function lacks, or borrows the feature when the command line lends it.
    pub(super) fn check_builtin_features(
        &mut self,
        e: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let unit = &*self.unit;
        let Some(Callee::Builtin {
            binding: Some(binding),
            ..
        }) = unit.sema.call_facts(e).map(|call| call.callee)
        else {
            return Ok(());
        };
        let Some(descriptor) = unit.sema.bindings[binding].origin.descriptor() else {
            return Ok(());
        };
        if descriptor.operation != BuiltinOperation::Family(BuiltinFamily::X86) {
            return Ok(());
        }
        let command_line;
        let target = match self
            .record
            .binding
            .and_then(|caller| unit.code_target(caller))
        {
            | Some(target) => target,
            | None => {
                command_line = unit
                    .context
                    .configuration
                    .code_options()
                    .x86_features
                    .target_attribute("");
                &command_line
            },
        };
        match target.builtin_feature(descriptor.spelling) {
            | Err(feature) => Err(at(
                LoweringErrorKind::BuiltinFeature {
                    builtin: descriptor.spelling,
                    feature,
                },
                e.source_vectors,
            )),
            | Ok(lent) => {
                self.borrowed = self.borrowed.and(lent);
                Ok(())
            },
        }
    }

    /// Refuses a direct call of `always_inline` function `inlined` whose
    /// features this function lacks, as both compilers do, when either has a
    /// `target` attribute, or borrows those the command line lends.
    pub(super) fn check_inlined_features(
        &mut self,
        inlined: usize,
        source: SourceVectors,
    ) -> Result<(), LoweringError> {
        let unit = &*self.unit;
        if unit
            .sema
            .entity_attributes(inlined)
            .is_none_or(|attributes| attributes.inlining != Inlining::Always)
        {
            return Ok(());
        }
        let calling = self.record.binding;
        let inlined_target = unit.attribute_target(inlined);
        let calling_target = calling.and_then(|binding| unit.code_target(binding));
        if inlined_target.is_none() && calling_target.is_none() {
            return Ok(());
        }
        let command_line = unit
            .context
            .configuration
            .code_options()
            .x86_features
            .target_attribute("");
        let features = calling_target
            .unwrap_or(&command_line)
            .callee_features(inlined_target.unwrap_or(&command_line));
        match (features, calling) {
            | (Err(feature), Some(calling)) => Err(at(
                LoweringErrorKind::TargetFeature {
                    inlined: unit.sema.bindings[inlined].name.name,
                    calling: unit.sema.bindings[calling].name.name,
                    feature,
                },
                source,
            )),
            | (Ok(lent), _) => {
                self.borrowed = self.borrowed.and(lent);
                Ok(())
            },
            | (Err(_), None) => Ok(()),
        }
    }
}

/// A direct call of an `always_inline` function, which both inliners expand
/// whatever features its code borrowed.
#[derive(Debug, Clone, Copy)]
pub(super) struct InlinedCall {
    /// The function called and the binding it defines.
    callee:  FuncId,
    inlined: usize,
    source:  SourceVectors,
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// Keeps a direct call of function `func`, which defines `inlined`, for
    /// [`Unit::lend_through_inlining`] when it is `always_inline` and the
    /// command line lends features.
    pub(super) fn note_inlined_call(
        &mut self,
        func: FuncId,
        inlined: usize,
        source: SourceVectors,
    ) {
        if self.unit.module.function(func).inlining == InlineControl::Always
            && self
                .unit
                .context
                .configuration
                .code_options()
                .x86_features
                .lends()
        {
            self.inlined_calls.push(InlinedCall {
                callee: func,
                inlined,
                source,
            });
        }
    }
}

impl Unit<'_, '_, '_> {
    /// Gives each function that calls an `always_inline` function directly
    /// the features that function's code borrowed, until no call adds one,
    /// so that expanding it keeps its instructions in code allowed them.
    /// A function whose `target` attribute turned such a feature off is
    /// refused at the call, as both compilers refuse to inline there.
    /// GNU extension: GCC manual, "Common Function Attributes",
    /// `always_inline`.
    pub(super) fn lend_through_inlining(&mut self, errors: &mut ArenaVec<'_, LoweringError>) {
        let command_line = self
            .context
            .configuration
            .code_options()
            .x86_features
            .target_attribute("");
        let mut calls = std::mem::replace(&mut self.inlined_calls, ArenaVec::new_in(self.tables));
        let mut changed = true;
        while changed {
            changed = false;
            let mut index = 0;
            while let Some(&(caller, calling, call)) = calls.get(index) {
                let code = |func: FuncId| {
                    self.module
                        .function(func)
                        .target
                        .unwrap_or(command_line.code())
                };
                let (own, expanded) = (code(caller), code(call.callee));
                if own.includes(&expanded) {
                    index += 1;
                    continue;
                }
                // A version's or clone's body has its own features, which
                // its function's binding does not carry.
                let target = self
                    .clone_bodies
                    .get(&caller)
                    .map_or_else(
                        || calling.and_then(|binding| self.attribute_target(binding)),
                        |body| body.target,
                    )
                    .unwrap_or(&command_line);
                match (target.inlined_code(&expanded), calling) {
                    | (Ok(lent), _) => {
                        self.module.function_mut(caller).target = Some(own.with(lent));
                        changed = true;
                        index += 1;
                    },
                    | (Err(feature), Some(calling)) => {
                        errors.push(at(
                            LoweringErrorKind::TargetFeature {
                                inlined: self.sema.bindings[call.inlined].name.name,
                                calling: self.sema.bindings[calling].name.name,
                                feature,
                            },
                            call.source,
                        ));
                        _ = calls.remove(index);
                    },
                    | (Err(_), None) => _ = calls.remove(index),
                }
            }
        }
    }

    /// Gives function `func`, whose body was just installed, the features
    /// it borrowed for its own code: its `target` attribute's, or the
    /// command line's, with `lent` on.
    pub(super) fn lend_features(&mut self, func: FuncId, lent: LentFeatures) {
        if lent.is_empty() {
            return;
        }
        let command_line = self
            .context
            .configuration
            .code_options()
            .x86_features
            .target_attribute("")
            .code();
        let function = self.module.function_mut(func);
        function.target = Some(function.target.unwrap_or(command_line).with(lent));
    }
}
