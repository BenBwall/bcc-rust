//! GNU global register variables: a file-scope `register` object whose
//! assembler label names a register, as in `register long x asm("r15");`.
//! The variable is that register in every function of the translation
//! unit, so it has no storage, no address and no initializer.
//!
//! [`Analyzer::global_register_variable`] checks one declaration as the
//! claimed compiler does and records the register by the variable's name,
//! which [`super::EntityFacts`] retains for lowering. GCC takes any register
//! a variable can live in and warns when a call may change it; the bundled
//! Clang 23 takes only the stack and frame pointers on x86-64 (`rsp`,
//! `esp`, `rbp`, `ebp`), of an integer or pointer type of the register's
//! size.
//!
//! C99: §6.9p2, p. 140; PDF p. 152 forbids `register` in an external
//! declaration, so this is an extension.
//! GNU extension: GCC manual, "Global Register Variables".
//! <https://gcc.gnu.org/onlinedocs/gcc/Global-Register-Variables.html>

use super::{
    super::{
        Analyzer,
        BindingKind,
        Linkage,
        SemanticErrorKind,
        TypeId,
        assembly::{
            RegisterName,
            register_variable,
        },
    },
    RegisterVariable,
};
use crate::{
    configuration::RuleSet,
    target::Target,
    translation_phases::{
        SourceVectors,
        parsing::{
            declaration_syntax::{
                Declarator,
                DirectDeclarator,
            },
            syntax::Identifier,
        },
    },
    util::string_cache::StringCacheId,
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Checks a file-scope `register` object declaration that may be a
    /// global register variable. `true` when it is one, valid or not, so
    /// the caller does not also report the storage class: its label names
    /// a register, or GCC has seen the variable with a register before.
    pub(in crate::translation_phases::semantic_analysis) fn global_register_variable(
        &mut self,
        declarator: Declarator<'tu>,
        name: Identifier,
        ty: TypeId,
        initialized: bool,
    ) -> bool {
        let rules = self.context.configuration.compiler_identity().rules();
        let label = declarator.kind.iter().find_map(|direct| match *direct {
            | DirectDeclarator::AsmLabel(label) => Some(label),
            | _ => None,
        });
        let Some(label) = label else {
            // GCC takes a later `register long x;` as the same variable.
            return rules == RuleSet::Gcc
                && self
                    .global_registers
                    .iter()
                    .any(|other| other.name == name.name);
        };
        let Some(text) = self.asm_label_text(label) else {
            return true;
        };
        let source = label.source_vectors;
        let avx512 = self
            .context
            .configuration
            .code_options()
            .x86_features
            .avx512();
        let register = register_variable(text, rules, avx512);
        let errors = self.hard_errors;
        let mut warnings = [None; 2];
        let variable = match (rules, register) {
            | (RuleSet::Clang, RegisterName::Invalid) => {
                self.error(
                    SemanticErrorKind::UnknownRegisterName,
                    source,
                    Some(name.name),
                    None,
                );
                return true;
            },
            | (RuleSet::Clang, _) => {
                // Clang points at the string that names the register.
                let string = label.template.map_or(source, |token| token.source_vectors);
                self.clang_global_register(text, register, (name, string), ty)
            },
            | (RuleSet::Gcc, RegisterName::Invalid) => {
                self.error(
                    SemanticErrorKind::InvalidRegisterName,
                    source,
                    Some(name.name),
                    None,
                );
                return true;
            },
            | (RuleSet::Gcc, RegisterName::Inaccessible) => {
                self.error(
                    SemanticErrorKind::InaccessibleRegister,
                    source,
                    Some(name.name),
                    None,
                );
                return true;
            },
            | (RuleSet::Gcc, RegisterName::NotGeneral) => {
                self.error(
                    SemanticErrorKind::RegisterNotGeneral,
                    source,
                    Some(name.name),
                    None,
                );
                return true;
            },
            | (RuleSet::Gcc, _) => {
                let (variable, found) =
                    self.gcc_global_register(text, register, name, ty, initialized);
                warnings = found;
                variable
            },
        };
        // GCC keeps the first register of a variable declared with two.
        if self.hard_errors == errors
            && !self
                .global_registers
                .iter()
                .any(|other| other.name == name.name)
        {
            self.global_registers.push(GlobalRegister {
                name: name.name,
                register: variable,
                warnings,
                source: name.source_vectors,
            });
        }
        true
    }

    /// Whether the binding `index` is a register variable, which has no
    /// address: a local one, or a global one under any of its declarations,
    /// `extern long x;` included.
    /// GNU extension: GCC manual, "Global Register Variables".
    pub(in crate::translation_phases::semantic_analysis) fn names_register(
        &self,
        index: usize,
    ) -> bool {
        self.register_bindings.contains_key(&index) || self.global_register_of(index).is_some()
    }

    /// The register of the global register variable the binding `index`
    /// declares, if it declares one: every linked object of a registered
    /// name is the variable, as for GCC a later `extern long x;` or
    /// `long x;` is (it reads the register, at `-O0` and `-O2`).
    pub(in crate::translation_phases::semantic_analysis) fn global_register_of(
        &self,
        index: usize,
    ) -> Option<RegisterVariable> {
        let binding = self.bindings[index];
        (binding.kind == BindingKind::Object && binding.linkage != Linkage::None)
            .then(|| {
                self.global_registers
                    .iter()
                    .find(|variable| variable.name == binding.name.name)
            })
            .flatten()
            .map(|variable| variable.register)
    }

    /// Reports GCC's warnings about the global register variable just
    /// declared, if any are left to report.
    pub(in crate::translation_phases::semantic_analysis) fn global_register_warnings(&mut self) {
        let Some(variable) = self.global_registers.last_mut() else {
            return;
        };
        let (warnings, source, name) = (variable.warnings, variable.source, variable.name);
        variable.warnings = [None; 2];
        for kind in warnings.into_iter().flatten() {
            self.error(kind, source, Some(name), None);
        }
    }

    /// GCC's checks of a global register variable in the register `text`
    /// names: no x87 stack register and no initializer. Returns the
    /// register with GCC's warnings for one a call may change and for one
    /// another variable has.
    fn gcc_global_register(
        &mut self,
        text: &str,
        register: RegisterName,
        name: Identifier,
        ty: TypeId,
        initialized: bool,
    ) -> (RegisterVariable, [Option<SemanticErrorKind>; 2]) {
        let source = name.source_vectors;
        let text = text.strip_prefix('%').unwrap_or(text);
        // GCC numbers the x87 stack 8 to 15.
        let stack = text.starts_with("st")
            || text
                .parse::<u8>()
                .is_ok_and(|number| (8..16).contains(&number));
        if stack {
            self.error(
                SemanticErrorKind::GlobalRegisterStack,
                source,
                Some(name.name),
                None,
            );
        }
        if initialized {
            self.error(
                SemanticErrorKind::GlobalRegisterInitializer,
                source,
                Some(name.name),
                None,
            );
        }
        let variable = match register {
            | RegisterName::General(register) => RegisterVariable::General(register),
            | _ => RegisterVariable::Other,
        };
        // A value wider than the register takes the next one too, which a
        // call may change after every register a call preserves but `%r12`
        // to `%r14`; lowering refuses those sizes.
        let wide = self.types.layout(ty).is_none_or(|layout| layout.size > 8);
        let preserved = match variable {
            | RegisterVariable::General(register) => self.preserved_by_calls(register) && !wide,
            | RegisterVariable::Sse { .. } | RegisterVariable::Other => false,
        };
        let clobbered = (!preserved).then_some(SemanticErrorKind::GlobalRegisterCallClobbered);
        let shared = (matches!(variable, RegisterVariable::General(_))
            && self
                .global_registers
                .iter()
                .any(|other| other.name != name.name && other.register == variable))
        .then_some(SemanticErrorKind::GlobalRegisterShared);
        (variable, [clobbered, shared])
    }

    /// Whether a call leaves the general register with this hardware
    /// encoding alone in the target's convention: the callee-saved
    /// registers, and the stack pointer. System V AMD64 psABI 1.0, Figure
    /// 3.4; Microsoft Learn, "x64 calling convention", "Caller/callee saved
    /// registers".
    fn preserved_by_calls(&self, register: u8) -> bool {
        let windows = matches!(
            self.context.configuration.target(),
            Target::WindowsGnu | Target::WindowsMsvc
        );
        matches!(register, 3 | STACK_POINTER | FRAME_POINTER | 12..=15)
            || (windows && matches!(register, 6 | 7))
    }

    /// Clang's checks: the register is one the x86-64 target never
    /// allocates, the stack or frame pointer under its 64- or 32-bit name,
    /// and the type is an integer or a pointer of the register's size.
    /// Clang ignores an initializer.
    fn clang_global_register(
        &mut self,
        text: &str,
        register: RegisterName,
        (name, string): (Identifier, SourceVectors),
        ty: TypeId,
    ) -> RegisterVariable {
        let source = name.source_vectors;
        let text = text.strip_prefix('%').unwrap_or(text);
        let size = match text {
            | "rsp" | "rbp" => Some(8),
            | "esp" | "ebp" => Some(4),
            | _ => None,
        };
        if size.is_none() {
            self.error(
                SemanticErrorKind::GlobalRegisterUnsuitable,
                string,
                Some(name.name),
                None,
            );
        }
        if self.integer_type(ty).is_none() && self.pointer_target(ty).is_none() {
            self.error(
                SemanticErrorKind::GlobalRegisterType,
                source,
                Some(name.name),
                None,
            );
        } else if let Some(size) = size
            && self
                .types
                .layout(ty)
                .is_some_and(|layout| layout.size != size)
        {
            self.error(
                SemanticErrorKind::GlobalRegisterSize,
                string,
                Some(name.name),
                None,
            );
        }
        match register {
            | RegisterName::General(register) => RegisterVariable::General(register),
            | _ => RegisterVariable::Other,
        }
    }
}

/// A global register variable the unit declares.
#[derive(Clone, Copy, Debug)]
pub(in crate::translation_phases::semantic_analysis) struct GlobalRegister {
    pub(in crate::translation_phases::semantic_analysis) name: StringCacheId,
    pub(in crate::translation_phases::semantic_analysis) register: RegisterVariable,
    /// GCC's warnings about the declaration, which
    /// [`Analyzer::global_register_warnings`] reports once the declaration
    /// is bound: a diagnostic inside it would discard its occurrence.
    warnings: [Option<SemanticErrorKind>; 2],
    source: SourceVectors,
}

/// The hardware encodings of `%rsp` and `%rbp`.
const STACK_POINTER: u8 = 4;
const FRAME_POINTER: u8 = 5;
