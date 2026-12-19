//! Calls whose type differs from the called function's: a call through a
//! declaration without a prototype, through a function pointer converted
//! from a known function's address (`x(0)` of `x() { ... }`, which lowering
//! calls through `func_addr @x`), or from one unit to a definition of
//! another unit whose type differs (a program's own `malloc` called by the
//! bundled C library).
//!
//! The behaviour is undefined (C99 §6.5.2.2p6, p. 72; PDF p. 84, and
//! §6.3.2.3p8, p. 47; PDF p. 59), but programs written before prototypes
//! make such calls, and a `call` or `call_indirect` of the wrong type makes
//! the module invalid or traps. LLVM's WebAssembly back end, which Clang
//! uses, calls such a function through a wrapper
//! (`WebAssemblyFixFunctionBitcasts`), and wasm-ld, linking a definition
//! whose type differs from a caller's declaration, through a stub that
//! traps. The call here is the wrapper, inline:
//!
//! - each argument whose IR type and extension are the parameter's is passed,
//!   `i128` and `f128` included; one too many is dropped, a missing one is
//!   undefined (zero here), and for a variadic definition the arguments after
//!   its fixed parameters are its variadic ones;
//! - a missing result is undefined (zero) and an unwanted one dropped;
//! - any other difference (an argument or result of another type, whatever its
//!   width) traps before the call, as the wrapper's `unreachable` does, so the
//!   callee's effects do not happen.
//!
//! Where bcc differs from Clang 23
//! (`docs/research/wasm-arm-triage-2026-12-19.md`, "Call adapter"): Clang's
//! wrapper converts nothing between an integer and a floating parameter of one
//! width either, but reaches the function through `call_indirect`, so it traps
//! for the signature rather than at `unreachable`; and a call through a
//! variadic type of a definition that is not variadic passes the call's
//! arguments as the definition's parameters here, where Clang's code passes the
//! variadic buffer.

use super::{
    Codegen,
    calls::{
        Target,
        registers_scalar,
    },
};
use crate::{
    backend::wasm::{
        instr::Instr,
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
    /// for a call of type `call`, as LLVM's wrapper would (see the module
    /// documentation), trapping where the wrapper traps.
    pub(super) fn adapted_call(
        &mut self,
        call: Signature<'_>,
        defined: Signature<'_>,
        args: &[Value],
        result: Option<Value>,
        index: u32,
    ) {
        let fixed = defined.fixed_count();
        let params = &defined.params[..fixed];
        // A narrow parameter is an `i32` after ABI lowering, with the
        // extension of its C type; LLVM's wrapper still sees the narrow type
        // and traps for an `int` argument, so the extensions must agree too.
        let extension = |position: usize| {
            (position < call.fixed_count()).then(|| call.param_extension(position))
        };
        // A pointer is an `i32` on wasm32, so an `int` passed for one (`0`
        // in a K&R call, `20001101.c`) is its bits, as Clang passes them.
        let same = |arg: Type, param: Type| {
            arg == param
                || matches!(
                    (arg, param),
                    (Type::I32, Type::Ptr) | (Type::Ptr, Type::I32)
                )
        };
        let matching = args
            .iter()
            .zip(params)
            .enumerate()
            .all(|(position, (&arg, &param))| {
                same(self.ty(arg), param)
                    && extension(position).flatten() == defined.param_extension(position)
            });
        // Every parameter has its argument and the results agree: the call
        // is the definition's own, with the extra arguments dropped or, for
        // a variadic definition, passed as its variadic arguments.
        if matching
            && args.len() >= fixed
            && (call.result == defined.result
                || call
                    .result
                    .zip(defined.result)
                    .is_some_and(|(a, b)| same(a, b)))
        {
            let args = if defined.variadic {
                args
            } else {
                &args[..fixed]
            };
            self.call_sequence(defined, args, result, Target::Direct(index), None);
            return;
        }
        let compatible_result = match (defined.result, call.result) {
            | (Some(returned), Some(expected)) => same(returned, expected),
            | _ => true,
        };
        // The call's own arguments are values here, so only how either
        // side returns its result, and the definition's variadic list,
        // could need memory, which the wrapper made here has none of.
        let in_memory = |signature: Signature<'_>| {
            registers_scalar(signature).is_some()
                || matches!(signature.result, Some(Type::I128 | Type::F128))
        };
        if !matching
            || !compatible_result
            || defined.variadic
            || in_memory(defined)
            || in_memory(call)
        {
            self.emit(Instr::Unreachable);
            return;
        }
        // Fewer arguments than parameters, or a result one side lacks.
        for (position, &param) in params.iter().enumerate() {
            match args.get(position) {
                | Some(&arg) => self.push(arg),
                | None => self.zero(param),
            }
            if defined.param_extension(position) == Some(Extension::Sign) {
                self.sign_extend(param);
            }
        }
        self.emit(Instr::Call(index));
        match (defined.result, call.result) {
            // Not an `i128` or `f128`, which `in_memory` returns through
            // memory: one value.
            | (Some(_), None) => self.emit(Instr::Drop),
            | (None, Some(expected)) => {
                self.zero(expected);
                self.store_result(result);
            },
            | (Some(returned), Some(_)) => {
                self.mask(returned);
                self.store_result(result);
            },
            | (None, None) => {},
        }
    }
}
