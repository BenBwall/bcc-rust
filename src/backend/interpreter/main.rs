//! Hosted main entry, with argv, its strings and an empty envp stored in
//! writable memory.
//! C99: §5.1.2.2.1 paragraphs 1-2, p. 12; PDF p. 24.

use super::{
    EntryError,
    Machine,
    ObjectKind,
    RuntimeValue,
    Trap,
    machine::HostCaller,
};
use crate::ir::{
    Align,
    Symbol,
    Type,
};

/// What decides the arguments the interpreter passes `main`.
/// C99: §5.1.2.2.1 paragraphs 1-2, p. 12; PDF p. 24.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MainParameters {
    /// The IR signature alone, for a caller without semantic facts: none,
    /// or `(i32, ptr)` for `argc` and `argv`.
    Signature,
    /// Semantic analysis's reading of the C declaration: the number of
    /// `argc`, `argv` and `envp` that `main` declares, at most three, or
    /// `None` when it declares another parameter list.
    Declared(Option<usize>),
}

impl Machine<'_, '_, '_> {
    /// Builds the arguments of C main without relaxing the explicit-argument
    /// contract of the general interpreter entry point. As a hosted
    /// implementation's startup passes `argc`, `argv` and `envp` whatever
    /// `main` declares, a `main` whose C declaration semantic analysis read
    /// receives the prefix of them it declares: none, `int argc` alone (an
    /// implementation-defined form GCC and Clang warn about and run), the
    /// standard two, or all three with an empty environment. Any other
    /// parameter list is refused.
    /// C99: §5.1.2.2.1 paragraphs 1-2, p. 12; PDF p. 24.
    pub(super) fn enter_main(&mut self, declared: MainParameters) -> Result<(), Trap> {
        let Some(Symbol::Function(func)) = self.module.symbol("main") else {
            return Err(Trap::BadEntry(EntryError::NotFound));
        };
        let params = self.module.function_signature(func).params;
        let count = match declared {
            | MainParameters::Signature if params.is_empty() => 0,
            | MainParameters::Signature if params == [Type::I32, Type::Ptr] => 2,
            | MainParameters::Declared(Some(count)) if count == params.len() && count <= 3 =>
                count,
            | MainParameters::Signature | MainParameters::Declared(_) =>
                return Err(Trap::BadEntry(EntryError::Arguments)),
        };
        if count == 0 {
            return self.enter("main", &[], HostCaller::Entry);
        }
        let allocate = |memory: &mut super::Memory<'_>, size, align| {
            memory
                .allocate(ObjectKind::Global, size, align)
                .map(RuntimeValue::Ptr)
                .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))
        };
        let mut arguments = [RuntimeValue::Int(1), RuntimeValue::NULL, RuntimeValue::NULL];
        // Memory bases are at least 16-aligned; byte alignment also permits
        // writing the individual entries without an infallible constructor.
        let align = Align::BYTE;
        if count >= 2 {
            let name = allocate(&mut self.memory, 1, Align::BYTE)?;
            let argv = allocate(&mut self.memory, 16, align)?;
            self.memory
                .store(Type::I8, RuntimeValue::Int(0), name, Align::BYTE)
                .and_then(|()| self.memory.store(Type::Ptr, name, argv, align))
                .and_then(|()| {
                    let end = self.memory.ptr_add(argv, RuntimeValue::Int(8), true);
                    self.memory.store(Type::Ptr, RuntimeValue::NULL, end, align)
                })
                .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
            arguments[1] = argv;
        }
        if count == 3 {
            let envp = allocate(&mut self.memory, 8, align)?;
            self.memory
                .store(Type::Ptr, RuntimeValue::NULL, envp, align)
                .map_err(|_| Trap::BadEntry(EntryError::GlobalTooLarge))?;
            arguments[2] = envp;
        }
        self.enter("main", &arguments[..count], HostCaller::Entry)
    }
}
