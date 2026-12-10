//! GCC's untyped calls through LLVM: `apply_args`, `apply` and
//! `apply_return` (`__builtin_apply_args`, `__builtin_apply`,
//! `__builtin_return`). Clang has none of the three and LLVM no intrinsic
//! for them, so each is built from what LLVM IR can say, with the blocks
//! of `abi::apply`:
//!
//! - `apply_args`. LLVM IR cannot read the registers a function was entered
//!   with, so the entry block fills the argument block from what the function
//!   knows it received: each parameter that the convention passes in a register
//!   goes to that register's word ([`Assigner`](crate::abi::apply::Assigner));
//!   a variadic function first copies its `va_list`'s register save area, where
//!   LLVM keeps the registers its variadic arguments may be in, and a narrow
//!   integer is extended as it arrived. The stack arguments are where the
//!   caller left them, 16 bytes above `llvm.frameaddress(0)`, which also keeps
//!   a frame pointer; each stack parameter gets an `llvm.fake.use`, a use that
//!   keeps LLVM from having callers leave it out. A register that carried no
//!   declared parameter is zero, where GCC and the native back end save
//!   whatever the caller left in it.
//! - `apply` calls [`HELPER`], an assembly routine this module carries (`module
//!   asm`), with the callee, the block, the byte count and a result block: it
//!   copies the stack arguments, loads the six general and eight vector
//!   argument registers, sets `%al`, calls, and stores `%rax`, `%rdx`, both x87
//!   results, `%xmm0` and `%xmm1`. To LLVM it is an ordinary C function, so the
//!   caller's frame, alignment and red zone need no special care.
//! - `apply_return` is a `ret` of the function's own LLVM result type, loaded
//!   from the result block words its registers are
//!   ([`result_parts`](crate::abi::apply::result_parts)). Registers the
//!   declared result does not use are not reloaded, where GCC and the native
//!   back end reload `%rax`, `%rdx`, `%xmm0` and `%xmm1` always.
//!
//! A function with one of the three is `noinline`, and one with an
//! `apply_args` makes no tail call, as GCC marks them: the blocks live in
//! its frame and point at its caller's.
//!
//! GNU extension: GCC manual, "Constructing Calls".
//! <https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html>

use llvm_sys::LLVMOpcode;

use super::api::{
    Session,
    Ty,
    Val,
};
use crate::{
    abi::{
        apply::{
            self,
            Assigner,
            Place,
            ResultKind,
        },
        sysv::va_list,
    },
    ir::{
        Extension,
        Signature,
        Type,
    },
};

/// The symbol of [`HELPER`]: hidden and weak, in a COMDAT group section of
/// its own name, so that every object that needs it carries one and a link
/// keeps one copy of the code, as of a C++ inline function.
/// System V generic ABI, "Section Groups" (`GRP_COMDAT`).
pub(super) const HELPER_NAME: &std::ffi::CStr = c"__bcc_builtin_apply";

/// `void *__bcc_builtin_apply (void (*fn) (), void *args, size_t size,
/// void *result)` in AT&T syntax for ELF: the call GCC expands
/// `__builtin_apply` into on x86-64 (`gcc -S`), without its shadow-stack
/// and stack-probe code. `%rbx` keeps the argument block and `%r12` the
/// result block across the call; the stack arguments go to a multiple of
/// 16 bytes below a 16-byte-aligned `%rsp`.
pub(super) const HELPER: &str =
    "\t.pushsection .text.__bcc_builtin_apply,\"axG\",@progbits,__bcc_builtin_apply,comdat
\t.weak\t__bcc_builtin_apply
\t.hidden\t__bcc_builtin_apply
\t.type\t__bcc_builtin_apply,@function
\t.p2align\t4
__bcc_builtin_apply:
\t.cfi_startproc
\tpushq\t%rbp
\t.cfi_def_cfa_offset 16
\t.cfi_offset %rbp, -16
\tmovq\t%rsp, %rbp
\t.cfi_def_cfa_register %rbp
\tpushq\t%rbx
\tpushq\t%r12
\t.cfi_offset %rbx, -24
\t.cfi_offset %r12, -32
\tmovq\t%rdi, %r11
\tmovq\t%rsi, %rbx
\tmovq\t%rcx, %r12
\tmovq\t%rdx, %rcx
\taddq\t$15, %rdx
\tandq\t$-16, %rdx
\tsubq\t%rdx, %rsp
\tmovq\t%rsp, %rdi
\tmovq\t(%rbx), %rsi
\trep movsb
\tmovups\t48(%rbx), %xmm0
\tmovups\t64(%rbx), %xmm1
\tmovups\t80(%rbx), %xmm2
\tmovups\t96(%rbx), %xmm3
\tmovups\t112(%rbx), %xmm4
\tmovups\t128(%rbx), %xmm5
\tmovups\t144(%rbx), %xmm6
\tmovups\t160(%rbx), %xmm7
\tmovq\t40(%rbx), %rdi
\tmovq\t32(%rbx), %rsi
\tmovq\t16(%rbx), %rdx
\tmovq\t24(%rbx), %rcx
\tmovq\t176(%rbx), %r8
\tmovq\t184(%rbx), %r9
\tmovl\t$8, %eax
\tcallq\t*%r11
\tmovq\t%rax, (%r12)
\tmovq\t%rdx, 8(%r12)
\tmovq\t%rsi, 16(%r12)
\tmovq\t%rdi, 24(%r12)
\tfstpt\t32(%r12)
\tfstpt\t48(%r12)
\tmovups\t%xmm0, 64(%r12)
\tmovups\t%xmm1, 80(%r12)
\tmovq\t%r12, %rax
\tleaq\t-16(%rbp), %rsp
\tpopq\t%r12
\tpopq\t%rbx
\tpopq\t%rbp
\t.cfi_def_cfa %rsp, 8
\tretq
\t.cfi_endproc
\t.size\t__bcc_builtin_apply, .-__bcc_builtin_apply
\t.popsection
";

/// A block of `size` bytes in the entry block, aligned to 16.
pub(super) fn block<'id>(api: &Session<'id>, size: u32) -> Val<'id> {
    let block = api.alloca(api.array(api.ty(Type::I8), u64::from(size)));
    api.alignment(block, u64::from(apply::BLOCK_ALIGN));
    block
}

fn word<'id>(api: &Session<'id>, block: Val<'id>, offset: u64) -> Val<'id> {
    if offset == 0 {
        block
    } else {
        api.gep(block, api.bits(Type::I64, u128::from(offset)), true)
    }
}

fn store<'id>(api: &Session<'id>, value: Val<'id>, block: Val<'id>, offset: u32) {
    let store = api.store(value, word(api, block, u64::from(offset)));
    api.alignment(store, 8);
}

/// Fills the argument block of the function being built, in its entry
/// block: `params` are the LLVM values of the signature's parameters, in
/// its order, `None` for one that is not passed.
pub(super) fn save_arguments<'id>(
    api: &Session<'id>,
    signature: Signature<'_>,
    params: impl Iterator<Item = Option<Val<'id>>>,
) -> Val<'id> {
    let ptr = api.ty(Type::Ptr);
    let block = block(api, apply::ARGS_SIZE);
    let zero = api.null(api.array(api.ty(Type::I8), u64::from(apply::ARGS_SIZE)));
    let cleared = api.store(zero, block);
    api.alignment(cleared, u64::from(apply::BLOCK_ALIGN));
    let call = |name: &str, args: &[Val<'id>]| {
        let (function, ty) = api.intrinsic(name, &[ptr]);
        api.call(ty, function, args)
    };
    if signature.variadic {
        // psABI §3.5.7: the register save area holds the six general
        // registers, then the eight vector registers.
        let list = api.alloca(api.array(api.ty(Type::I8), va_list::SIZE));
        api.alignment(list, 8);
        _ = call("llvm.va_start", &[list]);
        let save = api.load(ptr, word(api, list, va_list::REG_SAVE_AREA));
        api.alignment(save, 8);
        for (index, offset) in (0..).zip(apply::ARGS_GP) {
            let register = api.load(api.ty(Type::I64), word(api, save, 8 * index));
            api.alignment(register, 8);
            store(api, register, block, offset);
        }
        let (copy, ty) = api.intrinsic("llvm.memcpy", &[ptr, ptr, api.ty(Type::I64)]);
        let vectors = u128::from(va_list::SAVE_AREA_SIZE - va_list::GP_AREA_SIZE);
        _ = api.call(
            ty,
            copy,
            &[
                word(api, block, u64::from(apply::ARGS_SSE)),
                word(api, save, va_list::GP_AREA_SIZE),
                api.bits(Type::I64, vectors),
                api.bits(Type::I1, 0),
            ],
        );
        _ = call("llvm.va_end", &[list]);
    }
    // The named parameters, which LLVM's save area leaves out: it stores
    // only the registers the variadic arguments may be in.
    let mut assigner = Assigner::default();
    for (index, param) in params.enumerate() {
        let place = assigner.param(signature, index);
        let Some(param) = param else { continue };
        match place {
            // A narrow integer arrives extended to 32 bits, which a callee
            // of the same type relies on.
            | Place::Block(offset) => {
                let extended = match signature.param_extension(index) {
                    | Some(Extension::Sign) =>
                        api.cast(LLVMOpcode::LLVMSExt, param, api.ty(Type::I32)),
                    | Some(Extension::Zero) =>
                        api.cast(LLVMOpcode::LLVMZExt, param, api.ty(Type::I32)),
                    | _ => param,
                };
                store(api, extended, block, offset);
            },
            | Place::Pair(low, high) => {
                let wide = api.ty(Type::I64);
                let upper = api.binary(LLVMOpcode::LLVMLShr, param, api.bits(Type::I128, 64));
                let lower = api.cast(LLVMOpcode::LLVMTrunc, param, wide);
                store(api, lower, block, low);
                let upper = api.cast(LLVMOpcode::LLVMTrunc, upper, wide);
                store(api, upper, block, high);
            },
            // Where the caller left them, above the frame address, which
            // LLVM cannot see the routine read: with no use, its
            // interprocedural passes would call the parameter dead and
            // have the callers pass nothing there. `llvm.fake.use` is a
            // use they keep and no code. (A store into an `alloca` is not
            // the way: LLVM's argument copy elision makes the incoming
            // slot that `alloca`'s storage, and a second store then writes
            // over the argument.)
            | Place::Stack(_) | Place::Memory(..) => {
                let (function, ty) = api.intrinsic("llvm.fake.use", &[]);
                _ = api.call(ty, function, &[param]);
            },
            | Place::Absent => {},
        }
    }
    // The return address and the saved frame pointer lie between the frame
    // address and the first stack argument.
    let frame = call("llvm.frameaddress", &[api.bits(Type::I32, 0)]);
    store(api, word(api, frame, 16), block, apply::ARG_POINTER);
    block
}

/// The value `apply_return` returns from a function of `signature` whose
/// LLVM result type is `result`, loaded from the result block `block`;
/// `None` for a function that returns nothing in LLVM's eyes (`void`, and
/// `sret`, whose pointer LLVM returns itself).
pub(super) fn result<'id>(
    api: &Session<'id>,
    signature: Signature<'_>,
    result: Option<Ty<'id>>,
    part_type: impl Fn(Type) -> Ty<'id>,
    block: Val<'id>,
) -> Option<Val<'id>> {
    let (parts, kind) = apply::result_parts(signature);
    let load = |ty: Ty<'id>, offset: u32| {
        let value = api.load(ty, word(api, block, u64::from(offset)));
        api.alignment(value, 8);
        value
    };
    match kind {
        | ResultKind::None | ResultKind::Memory => None,
        // `%rax` and `%rdx` are neighbours in the block.
        | ResultKind::Scalar(ty @ Type::I128) => Some(load(api.ty(ty), apply::RESULT_RAX)),
        | ResultKind::Scalar(ty) => parts[0].map(|part| load(api.ty(ty), part.word)),
        | ResultKind::Area => {
            let result = result?;
            let Some(crate::ir::ParamAbi::Registers(registers)) = signature.result_param() else {
                return None;
            };
            // A vector wider than two registers has no words of its own.
            if registers.whole != 0 {
                return Some(api.poison(result));
            }
            if registers.second.is_none() {
                return parts[0].map(|part| load(result, part.word));
            }
            let mut value = api.poison(result);
            for (index, part) in (0..).zip(parts.into_iter().flatten()) {
                value = api.insert_value(value, load(part_type(part.ty), part.word), index);
            }
            Some(value)
        },
    }
}
