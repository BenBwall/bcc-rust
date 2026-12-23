//! `-Wpsabi`: GCC and Clang warn where a function without AVX passes or
//! returns a vector of 32 bytes, or one without AVX512F a vector of 64 bytes,
//! since the feature would give the vector a register of its own and so
//! change how it travels. The warning is on by default, under System V
//! only, and only where code is generated. Measured with the pinned Clang
//! 23.1.5 and GCC 14 (`-c`, `-mavx2`, `-mavx512f`, `-Wno-psabi`):
//!
//! - Clang warns at each definition of a function other objects can call, for
//!   its result at the result type and for the first parameter that needs the
//!   feature at its name, and once at each direct call of such a function, at
//!   the call, for the first argument (the `...` too) that needs the feature,
//!   or else for the result, each where it reads it: "AVX vector argument of
//!   type 'T' (vector of N 'E' values) without 'avx' enabled changes the ABI".
//!   bcc spells `T` as Clang spells a vector type without its typedef name,
//!   since bcc keeps none.
//! - GCC warns once per unit for each of its four messages ("AVX vector return
//!   without AVX enabled changes the ABI", the argument's, and their AVX512F
//!   forms), at the first definition (the result at the declaration, the
//!   parameters at the function's name, `static` ones too) or call that needs
//!   it and that no system header or pragma silences, after reading the unit,
//!   its warnings for results first. Its note on the alignment change in GCC
//!   4.6 is not given, and neither are its warnings under `-fsyntax-only`,
//!   where bcc generates no code.
//!
//! A warning `-Werror` or a pragma makes an error fails the compilation
//! before any output is written.
//!
//! Clang `X86_64TargetCodeGenInfo::checkFunctionABI` and
//! `checkFunctionCallABI` (`clang/lib/CodeGen/Targets/X86.cpp`); GCC
//! `classify_argument` and `function_value_64` (`config/i386/i386.cc`);
//! System V AMD64 psABI §3.2.3.

use super::module_items::Unit;
use crate::{
    configuration::{
        DiagnosticGroup,
        RuleSet,
    },
    diagnostics::format_in,
    translation_phases::{
        Context,
        ErrorSeverity,
        SourceVectors,
        TranslationError,
        semantic_analysis::{
            FunctionRecord,
            Linkage,
            RelatedNotes,
            ReportOrder,
            SemanticError,
            SemanticErrorKind,
            TypeId,
            TypeKind,
        },
    },
};

/// Reports `warnings` as the claimed compiler orders them: Clang's where
/// they arise as it reads the unit, GCC's once it has read the unit, its
/// warnings for results before those for arguments.
pub(crate) fn report_abi_warnings(warnings: &[AbiWarning<'_>], context: &mut Context<'_>) {
    let clang = warnings.iter().filter(|warning| !warning.gcc);
    let gcc_results = warnings
        .iter()
        .filter(|warning| warning.gcc && warning.result);
    let gcc_arguments = warnings
        .iter()
        .filter(|warning| warning.gcc && !warning.result);
    for warning in clang.chain(gcc_results).chain(gcc_arguments) {
        warning.report(context);
    }
}

/// One `-Wpsabi` warning: its place and its words, under GCC's rules or
/// Clang's, and whether it is for a result.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AbiWarning<'ir> {
    pub(crate) source:  SourceVectors,
    pub(crate) message: &'ir str,
    gcc:                bool,
    result:             bool,
}

impl AbiWarning<'_> {
    /// Whether `-Werror` or a pragma makes the warning an error, which fails
    /// the compilation before any output is written, as both compilers fail
    /// it.
    pub(crate) fn is_error(self, context: &Context<'_>) -> bool {
        self.severity(context) == Some(ErrorSeverity::Error)
    }

    /// The warning's severity where it arises, unless it is silenced.
    fn severity(self, context: &Context<'_>) -> Option<ErrorSeverity> {
        let severity = context.group_severity(DiagnosticGroup::Psabi, self.source)?;
        (!context.withholds(severity, false, self.source)).then_some(severity)
    }

    /// Reports the warning unless `-Wno-psabi` or `-w` silences it.
    fn report(self, context: &mut Context<'_>) {
        let Some(severity) = self.severity(context) else {
            return;
        };
        let name = context.string_cache.intern(self.message);
        context.classified_error(
            self.source,
            TranslationError::Semantic(SemanticError {
                kind:               SemanticErrorKind::PsAbi,
                extension_severity: Some(severity),
                gcc_werror:         false,
                source_vectors:     self.source,
                name:               Some(name),
                previous:           None,
                highlights:         Default::default(),
                origin:             SourceVectors::default(),
                order:              if self.gcc {
                    ReportOrder::UnitEnd
                } else {
                    ReportOrder::AtSite
                },
                parameter:          None,
                related:            RelatedNotes::default(),
                fix_it:             None,
                function_anchor:    SourceVectors::default(),
            }),
        );
    }
}

/// Whether a value travels as an argument or as the result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Position {
    Argument,
    Result,
}

/// The feature a vector needs to travel in a register of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Feature {
    Avx,
    Avx512f,
}

impl Unit<'_, '_, '_> {
    /// Warns for the vectors definition `record` passes and returns without
    /// the feature that would change how they travel.
    pub(super) fn warn_definition(&mut self, record: &FunctionRecord<'_>) {
        let Some(binding) = record.binding else {
            return;
        };
        if !self.warns_psabi() {
            return;
        }
        let gcc = self.rules() == RuleSet::Gcc;
        if !gcc && self.sema.bindings[binding].linkage == Linkage::Internal {
            return;
        }
        let features = self.checked_vector_features(Some(binding));
        let name = self.sema.bindings[binding].name.source_vectors;
        let result_at = if gcc {
            record.syntax.source_vectors
        } else {
            record.syntax.declaration_specifiers.source_vectors
        };
        self.warn(record.result, Position::Result, features, result_at);
        // Clang warns for the first parameter that needs the feature.
        for parameter in record.parameter_facts {
            let at = match parameter.body_binding {
                | Some(body) if !gcc => self.sema.bindings[body].name.source_vectors,
                | _ => name,
            };
            let needed = self.needed(parameter.declared, features).is_some();
            self.warn(parameter.declared, Position::Argument, features, at);
            if needed && !gcc {
                break;
            }
        }
    }

    /// Warns for the vectors a call from function `from` (none for a
    /// file's initializer) to `to` (none through a pointer) passes as
    /// `arguments` and returns as `result`, at the call's `source`.
    pub(super) fn warn_call(
        &mut self,
        from: Option<usize>,
        to: Option<usize>,
        arguments: impl Iterator<Item = TypeId>,
        result: TypeId,
        source: SourceVectors,
    ) {
        if !self.warns_psabi() {
            return;
        }
        let features = self.checked_vector_features(from);
        if self.rules() == RuleSet::Gcc {
            self.warn(result, Position::Result, features, source);
            for ty in arguments {
                self.warn(ty, Position::Argument, features, source);
            }
            return;
        }
        if to.is_none_or(|to| self.sema.bindings[to].linkage == Linkage::Internal) {
            return;
        }
        let first = arguments
            .map(|ty| (ty, Position::Argument))
            .chain([(result, Position::Result)])
            .find(|&(ty, _)| self.needed(ty, features).is_some());
        if let Some((ty, position)) = first {
            self.warn(ty, position, features, source);
        }
    }

    /// Whether this unit's convention has the warning: System V's, where
    /// the features move vectors to other registers.
    fn warns_psabi(&self) -> bool {
        crate::abi::Convention::of(self.target) == crate::abi::Convention::SystemV
    }

    /// Warns for a vector of type `ty` in `position` of a function whose
    /// AVX and AVX512F are `features`, at `source`, as the claimed compiler
    /// does: Clang each time, GCC once per unit for each message, which a
    /// warning a system header or a pragma silences does not use up.
    fn warn(
        &mut self,
        ty: TypeId,
        position: Position,
        features: (bool, bool),
        source: SourceVectors,
    ) {
        let Some(feature) = self.needed(ty, features) else {
            return;
        };
        let gcc = self.rules() == RuleSet::Gcc;
        let message = if gcc {
            let silenced = self
                .context
                .group_severity(DiagnosticGroup::Psabi, source)
                .is_none_or(|severity| self.context.withholds(severity, false, source));
            if silenced {
                return;
            }
            let bit = 1
                << (2 * u8::from(feature == Feature::Avx512f)
                    + u8::from(position == Position::Result));
            if self.gcc_psabi_warned & bit != 0 {
                return;
            }
            self.gcc_psabi_warned |= bit;
            let (name, what) = match (feature, position) {
                | (Feature::Avx, Position::Argument) => ("AVX", "argument"),
                | (Feature::Avx, Position::Result) => ("AVX", "return"),
                | (Feature::Avx512f, Position::Argument) => ("AVX512F", "argument"),
                | (Feature::Avx512f, Position::Result) => ("AVX512F", "return"),
            };
            format_in!(
                self.abi_arena,
                "{name} vector {what} without {name} enabled changes the ABI"
            )
        } else {
            let Some((count, element)) = self.lanes(ty) else {
                return;
            };
            format_in!(
                self.abi_arena,
                "AVX vector {} of type '__attribute__((__vector_size__({count} * \
                 sizeof({element})))) {element}' (vector of {count} '{element}' values) without \
                 '{}' enabled changes the ABI",
                if position == Position::Argument {
                    "argument"
                } else {
                    "return"
                },
                if feature == Feature::Avx {
                    "avx"
                } else {
                    "avx512f"
                },
            )
        };
        self.abi_warnings.push(AbiWarning {
            source,
            message,
            gcc,
            result: position == Position::Result,
        });
    }

    /// The feature a vector of type `ty` needs in a function whose AVX and
    /// AVX512F are `features`, if it lacks it: GCC warns for 32 and 64
    /// bytes, which its features move to YMM and ZMM registers, and Clang for
    /// any vector wider than an XMM or YMM register.
    fn needed(&self, ty: TypeId, (avx, avx512): (bool, bool)) -> Option<Feature> {
        let types = &self.sema.types;
        let TypeKind::Vector { .. } = types.kind(ty) else {
            return None;
        };
        let size = types.layout(ty)?.size;
        let gcc = self.rules() == RuleSet::Gcc;
        if (if gcc { size == 64 } else { size > 32 }) && !avx512 {
            Some(Feature::Avx512f)
        } else if (if gcc { size == 32 } else { size > 16 }) && !avx {
            Some(Feature::Avx)
        } else {
            None
        }
    }

    /// The lane count and Clang's spelling of the lane type of vector `ty`.
    fn lanes(&self, ty: TypeId) -> Option<(u64, &'static str)> {
        let types = &self.sema.types;
        let TypeKind::Vector { element, count, .. } = types.kind(ty) else {
            return None;
        };
        match types.kind(element) {
            | TypeKind::Scalar(scalar) => Some((count, scalar.spelling())),
            | _ => None,
        }
    }
}
