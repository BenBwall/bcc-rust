//! The x86 builtins GCC has declared so far in the translation unit
//! ([`Context::gcc_declared_isa`]), which the GCC identity's
//! `__has_builtin` and calls of builtins read.
//! GNU extension: GCC manual, "x86 Built-in Functions".

use super::Context;
use crate::{
    configuration::CompilerIdentity,
    target::DeclaredIsa,
};

impl Context<'_> {
    /// Starts the record at the command line's extensions, under the GCC
    /// identity on an x86 target; the other identities keep none.
    pub(crate) fn start_gcc_declared_isa(&mut self) {
        let configuration = self.configuration;
        if configuration.compiler_identity() == CompilerIdentity::Gcc
            && !configuration.target().is_wasm()
        {
            let features = configuration.code_options().x86_features;
            self.gcc_declared_isa
                .push((0, DeclaredIsa::of_command_line(features)));
        }
    }

    /// Adds the extensions `more` enables from the next output token on.
    pub(crate) fn declare_gcc_isa(&mut self, more: DeclaredIsa) {
        let Some(&(_, declared)) = self.gcc_declared_isa.last() else {
            return;
        };
        let grown = declared.union(more);
        if grown != declared {
            let position = self.preprocessed_tokens;
            self.gcc_declared_isa.push((position, grown));
        }
    }

    /// Whether GCC has declared the builtin `name` for the output token of
    /// ordinal `position`. Every builtin is declared outside the GCC
    /// identity.
    pub(crate) fn gcc_declares_builtin(&self, name: &str, position: usize) -> bool {
        let records = &self.gcc_declared_isa;
        let index = records.partition_point(|&(from, _)| from <= position);
        match index.checked_sub(1) {
            | Some(index) => records[index].1.declares(name),
            | None => records.is_empty() || DeclaredIsa::default().declares(name),
        }
    }

    /// Whether GCC has declared the builtin `name` by now, as the
    /// preprocessor reads it.
    pub(crate) fn gcc_declares_builtin_now(&self, name: &str) -> bool {
        self.gcc_declares_builtin(name, self.preprocessed_tokens)
    }
}
