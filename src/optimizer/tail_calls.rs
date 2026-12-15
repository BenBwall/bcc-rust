//! Sibling-call marking: GCC's `-foptimize-sibling-calls`. A call that a
//! `return` of its result (or of nothing) follows at once, in a function
//! none of whose stack objects the callee could reach, gets the `tail`
//! marker ([`TailCall::Tail`]); each back end then makes it a jump that
//! reuses the caller's frame where its convention allows, and an ordinary
//! call where it does not. Nothing else changes, so a `tail` marker is
//! never wrong to ignore.
//!
//! LLVM's `tail` marker states the rule: the callee accesses no stack
//! object of the caller, none of its variable arguments and none of the
//! structures it received by value (LLVM Language Reference, "call"
//! instruction). All three are the caller's frame memory, which the callee
//! reuses. A function's calls are all left alone when:
//!
//! - an address into that memory may escape: a `stack_addr` result, a structure
//!   parameter received by value (its copy lives in the incoming argument area,
//!   which the callee's stack arguments overwrite, or in the frame), or a
//!   pointer computed from either by `ptr_add`, `subobject`, `select` or a
//!   block parameter, is used other than as the address of a load, store, copy,
//!   fill, atomic access or `va_*` operation, an operand of a comparison, or a
//!   structure argument a call copies (whose copy the callee owns);
//! - it runs `va_start`, whose `va_list` points into the variable arguments it
//!   received (System V's register save area and overflow area, Win64's home
//!   area), wherever the list is kept or copied to; GCC keeps such calls too;
//! - it allocates dynamically (`dyn_alloca`: a variable length array or
//!   `alloca`), saves or restores the stack pointer, takes its frame address,
//!   or makes an untyped call (`apply`, `apply_args`): its frame is not a fixed
//!   size, or code addresses it directly;
//! - it calls a function that may return twice (`setjmp`, or any indirect call
//!   when such a function's address escapes), whose second return finds the
//!   frame the call left (LLVM's `callsFunctionThatReturnsTwice`);
//! - it is naked, an interrupt handler, or preserves every register
//!   (`no_caller_saved_registers`), whose epilogues are not the ordinary one a
//!   sibling call shares.
//!
//! Other caller-owned memory needs no rule of its own: a nested function's
//! static chain record and a structure result's temporary object are stack
//! slots, the red zone holds only stack slots, no IR value addresses an
//! earlier call's outgoing arguments, and an argument pack
//! (`__builtin_va_arg_pack`) is expanded into the values it forwards.
//!
//! A call is left alone when its result carries another narrow-integer
//! extension than the caller's (an `unsigned char` result returned as a
//! `signed char`), which the caller would have to apply after it. A call a
//! `musttail` attribute marks keeps its marker. Self-recursive calls are
//! marked like any other; the back ends' jumps make them loops.
//!
//! GNU extension: GCC manual, "Optimize Options", `-foptimize-sibling-calls`.
//! <https://gcc.gnu.org/onlinedocs/gcc/Optimize-Options.html>

use crate::{
    ir::{
        Body,
        Entity,
        EntryConvention,
        Inst,
        InstData,
        Module,
        Opcode,
        ParamAbi,
        Signature,
        TailCall,
        Value,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// Marks the eligible calls of every defined function of `module` and
/// returns how many it marked. `scratch` holds the work, a few bytes per
/// value of a function with a candidate; the caller resets it.
pub(crate) fn mark_tail_calls(module: &mut Module<'_>, scratch: &Bump) -> usize {
    let indirect_returns_twice = module.returns_twice_escapes();
    let mut marked = 0;
    let mut functions = ArenaVec::new_in(scratch);
    functions.extend(module.functions().map(|(func, _)| func));
    for func in functions {
        let function = module.function(func);
        if !matches!(function.entry, EntryConvention::C) {
            continue;
        }
        let Some(body) = &function.body else {
            continue;
        };
        let own = module.signature(function.signature);
        let sites = candidates(module, body, own, indirect_returns_twice, scratch);
        if !sites.is_empty()
            && frame_stays_private(module, body, own, &sites, indirect_returns_twice, scratch)
        {
            marked += sites.len();
            let body = module
                .function_mut(func)
                .body
                .as_mut()
                .expect("the function has a body");
            for &site in &sites {
                body.set_tail_call(site, TailCall::Tail);
            }
        }
    }
    marked
}

/// The unmarked calls of `body` that a `return` of their result, or of
/// nothing, follows at once, whose callee cannot return twice and whose
/// result needs no extension of the caller's own.
fn candidates<'s>(
    module: &Module<'_>,
    body: &Body<'_>,
    own: Signature<'_>,
    indirect_returns_twice: bool,
    scratch: &'s Bump,
) -> ArenaVec<'s, Inst> {
    let mut sites = ArenaVec::new_in(scratch);
    for block in body.blocks() {
        let &[.., call, last] = body.block_insts(block) else {
            continue;
        };
        let InstData::Return { value } = *body.inst(last) else {
            continue;
        };
        let signature = match *body.inst(call) {
            | InstData::Call {
                func,
                tail: TailCall::None,
                ..
            } => {
                if module.returns_twice(func) {
                    continue;
                }
                module.function_signature(func)
            },
            | InstData::CallIndirect {
                sig,
                tail: TailCall::None,
                ..
            } => {
                if indirect_returns_twice {
                    continue;
                }
                module.signature(sig)
            },
            | _ => continue,
        };
        let result = body.inst_result(call);
        let returned = value.is_none() || value == result;
        let extension = value.is_none() || signature.result_extension == own.result_extension;
        if returned && extension {
            sites.push(call);
        }
    }
    sites
}

/// Whether nothing in `body` lets the callee of a call of `sites` reach its
/// frame: no stack object's address escapes, no site hands one on but as a
/// structure argument it copies, its frame has a fixed size that no code
/// addresses directly, and no call returns twice (see the module
/// documentation).
fn frame_stays_private(
    module: &Module<'_>,
    body: &Body<'_>,
    own: Signature<'_>,
    sites: &[Inst],
    indirect_returns_twice: bool,
    scratch: &Bump,
) -> bool {
    // Every value that may point into the frame.
    let mut frame = ArenaVec::with_capacity_in(body.value_count(), scratch);
    frame.resize(body.value_count(), false);
    let mut any = false;
    // A structure the function receives by value is its own copy, which
    // the back ends keep in its incoming argument area or its frame: the
    // callee's stack arguments overwrite the first, and the second goes.
    if let Some(entry) = body.entry_block() {
        for (index, &param) in body.block_params(entry).iter().enumerate() {
            if matches!(aggregate(own, index), Some(true)) {
                frame[param.index()] = true;
                any = true;
            }
        }
    }
    for block in body.blocks() {
        for &inst in body.block_insts(block) {
            match *body.inst(inst) {
                | InstData::StackAddr { .. } =>
                    if let Some(result) = body.inst_result(inst) {
                        frame[result.index()] = true;
                        any = true;
                    },
                // A frame of no fixed size; and a `va_list`, which points
                // into the variable arguments the function received (System
                // V's register save area, Win64's home area), which its
                // callee's frame takes over: GCC keeps such calls too.
                | InstData::DynAlloca { .. }
                | InstData::Apply { .. }
                | InstData::Unary {
                    opcode: Opcode::VaStart,
                    ..
                } => return false,
                | InstData::Nullary { opcode, .. } | InstData::Unary { opcode, .. }
                    if matches!(
                        opcode,
                        Opcode::StackSave
                            | Opcode::StackRestore
                            | Opcode::FrameAddress
                            | Opcode::ApplyArgs
                            | Opcode::SjljSetjmp
                    ) =>
                    return false,
                | InstData::Call { func, .. } if module.returns_twice(func) => return false,
                | InstData::CallIndirect { .. } if indirect_returns_twice => return false,
                | _ => {},
            }
        }
    }
    if !any {
        return true;
    }
    // Pointers computed from frame pointers, to a fixed point: block
    // parameters may receive them from later blocks.
    let mut changed = true;
    while changed {
        changed = false;
        for block in body.blocks() {
            for &inst in body.block_insts(block) {
                let derived = match *body.inst(inst) {
                    | InstData::Binary {
                        opcode: Opcode::PtrAdd | Opcode::Subobject | Opcode::Allocated,
                        args: [base, _],
                        ..
                    } => frame[base.index()],
                    | InstData::Select {
                        args: [_, a, b], ..
                    } => frame[a.index()] || frame[b.index()],
                    | _ => false,
                };
                if derived
                    && let Some(result) = body.inst_result(inst)
                    && !frame[result.index()]
                {
                    frame[result.index()] = true;
                    changed = true;
                }
                body.visit_destinations(inst, |edge| {
                    let (target, args) = body.block_call(edge);
                    for (&param, &arg) in body.block_params(target).iter().zip(args) {
                        if frame[arg.index()] && !frame[param.index()] {
                            frame[param.index()] = true;
                            changed = true;
                        }
                    }
                });
            }
        }
    }
    for block in body.blocks() {
        for &inst in body.block_insts(block) {
            if escapes(module, body, inst, &frame) {
                return false;
            }
        }
    }
    // The object a site's structure result goes to must outlive the frame.
    sites.iter().all(|&site| {
        let mut reaches = false;
        body.visit_operands(site, |value| reaches |= frame[value.index()]);
        let (signature, args) = match *body.inst(site) {
            | InstData::Call { func, args, .. } =>
                (module.function_signature(func), body.value_list(args)),
            | InstData::CallIndirect { sig, args, .. } =>
                (module.signature(sig), &body.value_list(args)[1..]),
            | _ => return false,
        };
        !reaches
            || !args.iter().enumerate().any(|(index, &value)| {
                frame[value.index()] && !matches!(aggregate(signature, index), Some(true))
            })
    })
}

/// Whether fixed parameter `index` of `signature` is a structure argument
/// the call copies (`Some(true)`) or the object a structure result goes to
/// (`Some(false)`); `None` for any other. A variadic structure is read
/// through `va_arg`, which may find the caller's copy, so it is none.
fn aggregate(signature: Signature<'_>, index: usize) -> Option<bool> {
    match signature
        .param_abi(index)
        .filter(|_| index < signature.fixed_count())
    {
        | Some(ParamAbi::Aggregate(_)) => Some(true),
        | Some(ParamAbi::Result(_)) => Some(false),
        | _ => None,
    }
}

/// Whether `inst` lets a value of `frame` escape: uses it other than as an
/// address, a compared operand, the base of more pointer arithmetic, or a
/// structure argument the call copies.
fn escapes(module: &Module<'_>, body: &Body<'_>, inst: Inst, frame: &[bool]) -> bool {
    let is_frame = |value: Value| frame[value.index()];
    match *body.inst(inst) {
        | InstData::Load { .. }
        | InstData::IntCompare { .. }
        | InstData::ObjectSize { .. }
        | InstData::VaArgAggregate { .. }
        | InstData::Binary {
            opcode: Opcode::VaCopy,
            ..
        }
        | InstData::Unary {
            opcode: Opcode::VaStart | Opcode::VaEnd | Opcode::VaArg,
            ..
        }
        | InstData::Select { .. }
        // Edges pass pointers on to block parameters, which carry them.
        | InstData::Jump { .. }
        | InstData::Switch { .. }
        | InstData::Try { .. }
        | InstData::IndirectBr { .. } => false,
        | InstData::Store {
            args: [value, _], ..
        } => is_frame(value),
        | InstData::MemoryRange {
            args: [_, _, size], ..
        } => is_frame(size),
        | InstData::Binary {
            opcode: Opcode::PtrAdd | Opcode::Subobject | Opcode::Allocated,
            args: [_, offset],
            ..
        } => is_frame(offset),
        // The address first, then the stored and expected values, which a
        // frame pointer must not be (nor a byte buffer, conservatively).
        | InstData::Atomic { args, .. } => body
            .value_list(args)
            .iter()
            .skip(1)
            .any(|&value| is_frame(value)),
        | InstData::Call { func, args, .. } => call_escapes(
            module.function_signature(func),
            body.value_list(args),
            &is_frame,
        ),
        | InstData::CallIndirect { sig, args, .. } => {
            let values = body.value_list(args);
            is_frame(values[0]) || call_escapes(module.signature(sig), &values[1..], &is_frame)
        },
        | InstData::Brif { cond, .. } => is_frame(cond),
        | _ => {
            let mut escaped = false;
            body.visit_operands(inst, |value| escaped |= is_frame(value));
            escaped
        },
    }
}

/// Whether a call with `signature` passes a frame pointer other than as a
/// structure argument it copies or the object that receives its structure
/// result, which the callee is done with when it returns.
fn call_escapes(
    signature: Signature<'_>,
    args: &[Value],
    is_frame: &impl Fn(Value) -> bool,
) -> bool {
    args.iter()
        .enumerate()
        .any(|(index, &value)| is_frame(value) && aggregate(signature, index).is_none())
}
