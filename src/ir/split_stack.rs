//! Which functions check the stack limit under `-fsplit-stack`, and which
//! no back end can give split stacks.
//!
//! Under the option each function's prologue compares the stack pointer,
//! less its frame, with the limit the run time keeps for the thread, and
//! calls libgcc's `__morestack` for a new stack segment when the frame would
//! not fit; the function then runs on that segment and returns through
//! `__morestack`, which releases it. A function that may run without such a
//! check on a segment would overflow it and silently corrupt memory, so a
//! function the check cannot be given is refused by name, on both back ends,
//! rather than compiled without one.
//! GNU extension: GCC manual, "Code Gen Options", `-fsplit-stack`, and
//! "Common Function Attributes", `no_split_stack`; GCC wiki, "SplitStacks"
//! (<https://gcc.gnu.org/wiki/SplitStacks>).

use super::{
    Body,
    EntryConvention,
    Function,
    Opcode,
};

/// Whether `function`, defined by `body`, checks the stack limit under
/// `-fsplit-stack`, or why it cannot run on split stacks.
///
/// Every function checks, except one with `no_split_stack` and a naked one,
/// whose assembly body has no prologue and runs on whatever stack it is
/// entered on, as LLVM writes it (GCC puts a check before the body, whose
/// `ret` then cannot leave through `__morestack`). Both are code compiled
/// without split stacks for the linker's purposes: the unit says it holds
/// such code (`.note.GNU-no-split-stack`), so that a call from split-stack
/// code to it is not taken for one into another unit's.
///
/// Refused on every back end:
///
/// - an interrupt handler, and a function that preserves every register
///   (`no_caller_saved_registers`): the check writes `%r10` and `%r11`, and
///   `__morestack` more, before the prologue could save them. GCC 13 and LLVM
///   23 both write the check there anyway, corrupting the interrupted code's
///   registers;
/// - `__builtin_apply`, whose block of stack arguments must be at the stack
///   pointer the call runs with, which a dynamic allocation on another segment
///   is not.
pub(crate) fn split_stack(
    function: &Function<'_>,
    body: &Body<'_>,
) -> Result<bool, SplitStackRefusal> {
    match function.entry {
        | EntryConvention::Interrupt => return Err(SplitStackRefusal::Handler),
        | EntryConvention::PreserveRegisters => return Err(SplitStackRefusal::PreservedRegisters),
        | EntryConvention::Naked => return Ok(false),
        | EntryConvention::C => {},
    }
    if function.no_split_stack {
        return Ok(false);
    }
    if body.uses_opcode(&[Opcode::Apply]) {
        return Err(SplitStackRefusal::UntypedCall);
    }
    Ok(true)
}

/// Why a function cannot run on split stacks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SplitStackRefusal {
    /// An interrupt or exception handler.
    Handler,
    /// A function with `no_caller_saved_registers`.
    PreservedRegisters,
    /// A function that calls `__builtin_apply`.
    UntypedCall,
    /// A variadic function, on the LLVM back end: LLVM 23 has no split-stack
    /// prologue for one ("Segmented stacks do not support vararg
    /// functions").
    Variadic,
    /// A nested function that reads its variable arguments, on the native
    /// back end: its static chain waits in `%rax` across `__morestack`,
    /// where `%al` holds the count of vector registers `va_start` saves.
    NestedVariadic,
    /// A dynamic allocation aligned to this many bytes, on the LLVM back
    /// end, which hands out `__morestack_allocate_stack_space`'s block,
    /// aligned to 16 bytes, unrounded.
    AlignedAllocation(u64),
}

impl core::fmt::Display for SplitStackRefusal {
    /// What the refused function is, for a diagnostic.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match *self {
            | Self::Handler => f.write_str(
                "an interrupt handler, whose registers the stack-limit check would change before \
                 saving them",
            ),
            | Self::PreservedRegisters => f.write_str(
                "a function with no_caller_saved_registers, whose %r10 and %r11 the stack-limit \
                 check would change before saving them",
            ),
            | Self::UntypedCall => f.write_str(
                "a function that calls __builtin_apply, whose stack arguments must be on the \
                 stack the call runs on",
            ),
            | Self::Variadic =>
                f.write_str("a variadic function, which LLVM 23 cannot give a stack-limit check"),
            | Self::NestedVariadic => f.write_str(
                "a nested function that reads variable arguments, whose static chain and %al \
                 would both need %rax across __morestack",
            ),
            | Self::AlignedAllocation(align) => write!(
                f,
                "a dynamic allocation aligned to {align} bytes, which LLVM places unaligned when \
                 the stack segment is full"
            ),
        }
    }
}
