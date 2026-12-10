//! GNU global register variables (`register long x asm("r15");` at file
//! scope): the variable is the register in every function of the unit.
//!
//! [`Unit::fix_global_registers`] takes each declared variable's register
//! from the module's functions ([`crate::ir::FixedRegisters`]), used or
//! not, as GCC reserves it from the declaration alone. A read is
//! `x86.read_register` and a write `x86.write_register`, of the whole 64-bit
//! register: a narrower variable is the register's low bits, truncated when
//! read and extended when written. The intrinsics are opaque to the
//! optimizer, which keeps each one where it is, since any call may read or
//! assign the variable.
//!
//! Lowering implements the registers a call preserves in both x86-64
//! conventions and that no instruction needs, `%rbx` and `%r12` to `%r15`,
//! holding an integer or a pointer of at most 64 bits, and a read of the
//! stack pointer, as for a local register variable. It refuses the others
//! by name: GCC only warns for a register a call may change, but every
//! function of the program would have to leave it alone, the C library's
//! included.
//!
//! GNU extension: GCC manual, "Global Register Variables".
//! <https://gcc.gnu.org/onlinedocs/gcc/Global-Register-Variables.html>

use super::{
    Construct,
    FunctionLowerer,
    LoweringError,
    module_items::Unit,
    ssa::Op,
    types::{
        self,
        Repr,
    },
    work::Place,
};
use crate::{
    ir::{
        Align,
        InstData,
        InstFlags,
        Intrinsic,
        Opcode,
        Type,
        Value,
    },
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            Linkage,
            RegisterVariable,
            TypeId,
        },
    },
    util::bump::ArenaVec,
};

impl Unit<'_, '_, '_> {
    /// Fixes the register of every global register variable the unit
    /// declares, and reports each variable lowering does not implement at
    /// its declaration.
    pub(super) fn fix_global_registers(&mut self, errors: &mut ArenaVec<'_, LoweringError>) {
        for &(name, register) in self.sema.entities.global_registers {
            let Some(binding) = self
                .sema
                .bindings
                .iter()
                .find(|binding| binding.name.name == name && binding.linkage != Linkage::None)
            else {
                continue;
            };
            match self.global_register(register, binding.ty) {
                | Some(Place::Register(register)) => self.module.fix_register(register),
                | Some(_) => {},
                | None => errors.push(LoweringError::unsupported(
                    Construct::GlobalRegisterVariable,
                    binding.name.source_vectors,
                )),
            }
        }
    }

    /// Where a global register variable of type `ty` in `register` is, or
    /// `None` for one lowering refuses.
    fn global_register(&self, register: RegisterVariable, ty: TypeId) -> Option<Place> {
        if self.target.is_wasm() {
            return None;
        }
        let RegisterVariable::General(register) = register else {
            return None;
        };
        let value = match types::repr(&self.sema.types, ty).ok()? {
            | Repr::Int { ty, .. } if ty.bits() <= 64 => ty,
            | Repr::Bool => Type::I8,
            | Repr::Pointer => Type::Ptr,
            | _ => return None,
        };
        match register {
            | STACK_POINTER if matches!(value, Type::Ptr | Type::I64) => Some(Place::StackPointer),
            | 3 | 12..=15 => Some(Place::Register(register)),
            | _ => None,
        }
    }
}

impl FunctionLowerer<'_, '_, '_, '_, '_> {
    /// The place an identifier of a global register variable designates.
    pub(super) fn global_register_place(
        &self,
        register: RegisterVariable,
        ty: TypeId,
        source: SourceVectors,
    ) -> Result<Place, LoweringError> {
        self.unit
            .global_register(register, ty)
            .ok_or_else(|| LoweringError::unsupported(Construct::GlobalRegisterVariable, source))
    }

    /// The register a GNU local register variable shares with a global
    /// register variable of the unit, if `binding` is one: GCC keeps both
    /// in the register, so each reads what the other was assigned (GCC 13.3
    /// at `-O0` and `-O2`). One of a type the register cannot hold is
    /// refused.
    /// GNU extension: GCC manual, "Local Register Variables".
    pub(super) fn shared_register(
        &self,
        binding: usize,
        source: SourceVectors,
    ) -> Result<Option<u8>, LoweringError> {
        let Some(RegisterVariable::General(register)) =
            self.unit.sema.entities.register_variable(binding)
        else {
            return Ok(None);
        };
        if !self.unit.module.fixed_registers().contains(register) {
            return Ok(None);
        }
        let ty = self.unit.sema.bindings[binding].ty;
        match self
            .unit
            .global_register(RegisterVariable::General(register), ty)
        {
            | Some(Place::Register(register)) => Ok(Some(register)),
            | _ => Err(LoweringError::unsupported(
                Construct::SharedRegisterVariable,
                source,
            )),
        }
    }

    /// The value of a register variable of representation `representation`
    /// in the stack pointer: `%rsp` as the instruction finds it, which is
    /// no saved stack state (`stacksave` is one, and the interpreter's is
    /// a token that may be zero). WebAssembly has no such register and
    /// keeps `stacksave`.
    pub(super) fn read_stack_pointer(&mut self, representation: Repr) -> Value {
        if self.unit.target.is_wasm() {
            let pointer = self.nullary(Opcode::StackSave);
            return if representation.value_type() == Some(Type::I64) {
                self.convert(Opcode::Ptrtoint, Type::I64, pointer)
            } else {
                pointer
            };
        }
        self.read_register(STACK_POINTER, representation)
    }

    /// The value of the variable of representation `representation` in the
    /// fixed `register`: the low bits of the register.
    pub(super) fn read_register(&mut self, register: u8, representation: Repr) -> Value {
        let bits = self
            .draft
            .push(
                Op::Intrinsic(Intrinsic::ReadRegister, register, &[]),
                Some(Type::I64),
            )
            .expect("a register read has a result");
        match representation.value_type() {
            | Some(Type::Ptr) => self.convert(Opcode::Inttoptr, Type::Ptr, bits),
            | Some(ty) if ty != Type::I64 => self.convert(Opcode::Trunc, ty, bits),
            | _ => bits,
        }
    }

    /// Assigns `value`, of representation `representation`, to the variable
    /// in the fixed `register`, extended to the register by its signedness.
    pub(super) fn write_register(&mut self, register: u8, representation: Repr, value: Value) {
        let bits = match self.draft.value_type(value) {
            | Type::Ptr => self.convert(Opcode::Ptrtoint, Type::I64, value),
            | Type::I64 => value,
            | _ if representation.signed() => self.convert(Opcode::Sext, Type::I64, value),
            | _ => self.convert(Opcode::Zext, Type::I64, value),
        };
        let args = self.scratch.alloc_slice_copy(&[bits]);
        _ = self.draft.push(
            Op::Intrinsic(Intrinsic::WriteRegister, register, args),
            None,
        );
    }

    /// Carries the global register variables over a non-local goto, which
    /// `longjmp` performs (`nested.rs`): `longjmp` gives each register a
    /// call preserves the value it had at the `_setjmp`, but a jump to a
    /// label leaves the variables as the jumping function set them, as
    /// GCC's does (PR rtl-optimization/51447). The jump saves each fixed
    /// register in a word of the receiver at `receiver`, from `offset`
    /// bytes on, and the function it resumes restores them from there.
    /// GNU extension: GCC manual, "Nested Functions" and "Global Register
    /// Variables".
    pub(super) fn carry_registers(&mut self, receiver: Value, offset: u64, save: bool) {
        let fixed = self.unit.module.fixed_registers();
        for (index, register) in fixed.iter().enumerate() {
            let address = self.offset_address(receiver, offset + 8 * index as u64);
            if save {
                let bits = self
                    .draft
                    .push(
                        Op::Intrinsic(Intrinsic::ReadRegister, register, &[]),
                        Some(Type::I64),
                    )
                    .expect("a register read has a result");
                _ = self.draft.push(
                    self.memory_op(InstData::Store {
                        ty:    Type::I64,
                        flags: InstFlags::empty(),
                        align: WORD,
                        tag:   None,
                        args:  [bits, address],
                    }),
                    None,
                );
            } else {
                let bits = self.inst(
                    InstData::Load {
                        ty:    Type::I64,
                        flags: InstFlags::empty(),
                        align: WORD,
                        tag:   None,
                        addr:  address,
                    },
                    Type::I64,
                );
                let args = self.scratch.alloc_slice_copy(&[bits]);
                _ = self.draft.push(
                    Op::Intrinsic(Intrinsic::WriteRegister, register, args),
                    None,
                );
            }
        }
    }
}

/// The alignment of a saved register's word.
const WORD: Align = match Align::from_bytes(8) {
    | Some(align) => align,
    | None => Align::BYTE,
};

/// The hardware encoding of `%rsp`.
const STACK_POINTER: u8 = crate::ir::FixedRegisters::STACK_POINTER;
