//! Calls whose type differs from the called function's: a call through a
//! declaration without a prototype, or through a function pointer
//! converted from a known function's address (`x(0)` of `x() { ... }`,
//! which lowering calls through `func_addr @x`).
//!
//! The behaviour is undefined (C99 §6.5.2.2p6, p. 72; PDF p. 84, and
//! §6.3.2.3p8, p. 47; PDF p. 59), but programs written before prototypes
//! make such calls, and on wasm32 a `call_indirect` of the wrong type traps.
//! LLVM's WebAssembly back end, which Clang uses, calls the function
//! directly instead through a wrapper (`WebAssemblyFixFunctionBitcasts`):
//! each argument that has the parameter's type, or one of its width that
//! a bit cast converts, is passed; a missing one is undefined (zero here);
//! one too many is dropped; a missing result is undefined (zero) and an
//! unwanted one dropped; any other difference makes the wrapper trap. The
//! call here is that wrapper, inline.

use super::{
    Codegen,
    calls::registers_scalar,
    values::Repr,
};
use crate::{
    backend::wasm::{
        instr::{
            Instr,
            op,
        },
        link::Callee,
    },
    ir::{
        Extension,
        InstData,
        Signature,
        Type,
        Value,
        ValueDef,
    },
};

impl<'ir> Codegen<'_, '_, '_, 'ir, '_> {
    /// The function index and signature of the defined function whose
    /// address `callee` is, if it is one.
    pub(super) fn known_callee(&self, callee: Value) -> Option<(u32, Signature<'ir>)> {
        let ValueDef::Result(inst) = self.body.value_def(callee) else {
            return None;
        };
        let InstData::FuncAddr { func } = *self.body.inst(inst) else {
            return None;
        };
        let Callee::Function(index) = self.link.callee(self.unit, func) else {
            return None;
        };
        let (unit, func) = self.link.defined_function(index)?;
        Some((index, self.link.module(unit).function_signature(func)))
    }

    /// Calls function `index`, whose signature is `defined`, with `args`
    /// for a call of type `call`, as LLVM's wrapper would, and returns
    /// true; returns false, emitting nothing, when either signature
    /// passes something in memory (a variadic list, an `i128` or `f128`,
    /// a scalar return area), which the wrapper does not cover here.
    pub(super) fn adapted_call(
        &mut self,
        call: Signature<'_>,
        defined: Signature<'_>,
        args: &[Value],
        result: Option<Value>,
        index: u32,
    ) -> bool {
        let in_memory = |signature: Signature<'_>| {
            registers_scalar(signature).is_some()
                || matches!(signature.result, Some(Type::I128 | Type::F128))
        };
        let paired = |ty: Type| Repr::of(ty).is_none_or(|repr| repr == Repr::Pair);
        if defined.variadic
            || in_memory(call)
            || in_memory(defined)
            || defined.params.iter().any(|&ty| paired(ty))
            || args.iter().any(|&arg| paired(self.ty(arg)))
        {
            return false;
        }
        for (position, &param) in defined.params.iter().enumerate() {
            match args.get(position) {
                | Some(&arg) => {
                    self.push(arg);
                    if !self.convert(self.ty(arg), param) {
                        self.emit(Instr::Unreachable);
                        return true;
                    }
                },
                | None => self.zero(param),
            }
            if defined.param_extension(position) == Some(Extension::Sign) {
                self.sign_extend(param);
            }
        }
        self.emit(Instr::Call(index));
        match (defined.result, call.result) {
            | (Some(returned), Some(expected)) =>
                if !self.convert(returned, expected) {
                    self.emit(Instr::Unreachable);
                    return true;
                },
            | (Some(_), None) => self.emit(Instr::Drop),
            | (None, Some(expected)) => self.zero(expected),
            | (None, None) => return true,
        }
        if call.result.is_some() {
            self.store_result(result);
        }
        true
    }

    /// Converts the value of type `from` on the stack to `to` as a bit cast
    /// would, masking a narrow integer to its width; false when they differ
    /// in width or class beyond that.
    fn convert(&mut self, from: Type, to: Type) -> bool {
        let (Some(from_repr), Some(to_repr)) = (Repr::of(from), Repr::of(to)) else {
            return false;
        };
        let reinterpret = match (from_repr, to_repr) {
            | _ if from_repr == to_repr => None,
            | (Repr::I32, Repr::F32) => Some(op::F32_REINTERPRET_I32),
            | (Repr::F32, Repr::I32) => Some(op::I32_REINTERPRET_F32),
            | (Repr::I64, Repr::F64) => Some(op::F64_REINTERPRET_I64),
            | (Repr::F64, Repr::I64) => Some(op::I64_REINTERPRET_F64),
            | _ => return false,
        };
        if let Some(code) = reinterpret {
            self.num(code);
        }
        self.mask(to);
        true
    }
}
