//! The vocabulary of the per-function loop: the tasks on its work stack and
//! the operands they pass on the operand stack.
//!
//! A task that needs its children evaluated first pushes a continuation and
//! then the children, so the children run first; each child leaves one
//! [`Item`] on the operand stack. Statements leave nothing.

use super::ssa::Var;
use crate::{
    ir::{
        Align,
        Block,
        FuncId,
        StackSlot,
        Value,
    },
    translation_phases::{
        parsing::{
            declaration_syntax::{
                Declaration,
                Initializer,
            },
            syntax::{
                ConditionalExpression,
                Expression,
                Statement,
            },
        },
        semantic_analysis::TypeId,
    },
};

/// One unit of work on the function's explicit stack.
#[derive(Clone, Copy, Debug)]
pub(super) enum Task<'tu> {
    // Statements
    Statement(&'tu Statement<'tu>),
    /// Preserve the final expression's value while entering its label blocks.
    StatementValue(&'tu Statement<'tu>),
    /// Keep statement effects and label targets without reading unused values.
    StatementEffects(&'tu Statement<'tu>),
    Declaration(&'tu Declaration<'tu>),
    DeclareBinding(
        usize,
        Option<&'tu Initializer<'tu>>,
        crate::translation_phases::SourceVectors,
    ),
    FinishBound(usize),
    Sizeof(
        crate::translation_phases::semantic_analysis::SizeFormulaId,
        TypeId,
        crate::translation_phases::SourceVectors,
    ),
    CleanupNormal(&'tu Statement<'tu>),
    /// The same, keeping the stack of the block's variable length arrays:
    /// a statement expression's value of variable size is copied above
    /// them (GNU).
    CleanupKeepStack(&'tu Statement<'tu>),
    /// Emit a GNU `asm` statement whose operands are on the stack.
    Assembly(&'tu Statement<'tu>),

    /// Leave a block's debug scope for the one around it.
    RestoreDebugScope(crate::ir::DebugScope),
    /// Leave a block's constant rounding mode for the one around it
    /// (`static_rounding.rs`).
    RestoreStaticRounding(Option<crate::translation_phases::pragma_fenv::RoundingDirection>),
    /// Close a block's scope for the variables' slots and return to this
    /// one around it.
    CloseSlotScope(u32),
    /// Enter `block`: it is sealed if all its predecessors are known.
    Enter {
        block: Block,
        seal:  bool,
    },
    /// Jump from the current block to `block`, then seal it if asked.
    JumpTo {
        block: Block,
        seal:  bool,
    },
    Seal(Block),
    /// Pop the operand and return it.
    Return(&'tu Statement<'tu>),
    /// Pop a computed goto's address and branch to it.
    IndirectJump(&'tu Statement<'tu>),
    /// Pop the switch's controlling value and dispatch on it.
    Switch {
        statement: &'tu Statement<'tu>,
        exit:      Block,
    },
    /// Close a switch: jump to its exit and seal its case blocks.
    EndSwitch {
        statement: &'tu Statement<'tu>,
        exit:      Block,
    },
    /// Store the initializer value on top of the stack into an object being
    /// initialized, at `offset` bytes from its start.
    Initialize {
        object:    Object,
        offset:    u64,
        ty:        TypeId,
        bit_field: Option<BitFieldBits>,
        /// GCC's `scalar_storage_order`: the scalar's bytes are reversed.
        reverse:   bool,
    },
    /// Store the 80 value bits of a constant x87 `f80` as integers at
    /// `offset`, so that no `f80` access views the object.
    InitializeBits {
        object:      Object,
        offset:      u64,
        ty:          TypeId,
        significand: u64,
        exponent:    u16,
    },
    /// Zero omitted bytes, or only `mask` bits in a single shared byte.
    InitializeZero {
        ty:     TypeId,
        object: Object,
        offset: u64,
        size:   u64,
        mask:   u8,
    },
    /// Copy the first element of a GNU range into its `count` later ones.
    InitializeCopies {
        object: Object,
        offset: u64,
        size:   u64,
        stride: u64,
        count:  u64,
        zero:   bool,
    },
    /// Copy a string literal into a character array being initialized.
    InitializeString {
        ty:      TypeId,
        object:  Object,
        offset:  u64,
        size:    u64,
        literal: &'tu Expression<'tu>,
    },
    /// Initialize an automatic object of type `ty` from a braced list or an
    /// aggregate expression.
    InitializeAggregate {
        object:      Object,
        ty:          TypeId,
        initializer: &'tu Initializer<'tu>,
    },
    /// Preserve/reuse the once-evaluated value of a GNU range initializer.
    RememberInitializer(usize),
    ReuseInitializer(usize),
    /// Push the compound literal in `slot`, now initialized, as a place.
    PushSlot {
        slot: StackSlot,
        ty:   TypeId,
    },

    // Expressions
    /// Evaluate an expression and apply the conversions its parent recorded
    /// on it.
    Evaluate(&'tu Expression<'tu>),
    /// Preserve an aggregate argument's value before evaluating the next one.
    /// C99: §6.5.16p3, p. 91; PDF p. 103; §6.5.2.2p10, p. 72; PDF p. 84.
    SnapshotArgument(&'tu Expression<'tu>),
    /// Push the anonymous arguments a copy received, which the call whose
    /// last argument is this `__builtin_va_arg_pack ()` passes on.
    /// GNU extension: GCC manual, "Constructing Calls".
    ForwardPack(&'tu Expression<'tu>),
    /// Evaluate an expression without its conversions, leaving a place for
    /// an lvalue.
    EvaluateRaw(&'tu Expression<'tu>),
    /// Interpret an expression's retained effects-only recipe, with no item.
    BuiltinEffects(
        &'tu Expression<'tu>,
        crate::translation_phases::semantic_analysis::EffectContext,
    ),
    /// Apply the conversions recorded on an expression, from the `skip`th.
    Convert {
        expression: &'tu Expression<'tu>,
        skip:       usize,
    },
    /// Complete an operator whose operands are on the stack.
    Finish(&'tu Expression<'tu>),
    OmittedConditional {
        expression:  &'tu Expression<'tu>,
        conditional: &'tu ConditionalExpression<'tu>,
        otherwise:   Block,
        merge:       Block,
    },
    /// Complete a GNU vector builtin whose vector operands are on the
    /// stack (`vectors.rs`).
    FinishVectorBuiltin(&'tu Expression<'tu>),
    /// Complete an x86 or elementwise builtin whose operands are on the
    /// stack (`x86.rs`).
    FinishTargetBuiltin(&'tu Expression<'tu>),
    FinishBuiltin(
        &'tu Expression<'tu>,
        &'tu crate::translation_phases::semantic_analysis::BuiltinCallFacts<'tu>,
    ),
    /// Pop the static chain a `__builtin_call_with_static_chain` passes to
    /// the call, which is evaluated next (`builtins.rs`).
    StaticChain(&'tu Expression<'tu>),
    /// Copy the place on top of the stack and convert the copy, as a
    /// compound assignment or increment reads its operand.
    ReadForUpdate(&'tu Expression<'tu>),
    /// Pop an operand that is not needed.
    Discard,
    /// Round the `_Float16` excess on top of the stack (`half.rs`).
    Settle,
    /// Evaluate `expression` as a condition: branch to `then` if it is
    /// nonzero, else to `otherwise`.
    Condition {
        expression: &'tu Expression<'tu>,
        then:       Block,
        otherwise:  Block,
    },
    /// Push the value of the object a C2y selection header declares
    /// without an expression, converted to the type given.
    DeclaredValue {
        binding: usize,
        to:      Option<TypeId>,
        source:  crate::translation_phases::SourceVectors,
    },
    /// Pop an operand and branch on whether it is nonzero.
    Branch {
        then:      Block,
        otherwise: Block,
    },
    /// After the left operand of `&&` or `||`: branch to the right operand
    /// or straight to `merge` with the result.
    Logical {
        and:   bool,
        right: Block,
        merge: Block,
    },
    /// After either operand of `&&` or `||` or an arm of `?:`: pass the
    /// value to `merge`.
    JumpWithValue {
        merge: Block,
        truth: bool,
    },
    /// Continue after a value-producing merge.
    Merge {
        merge: Block,
        ty:    TypeId,
        truth: bool,
    },
    /// Evaluate the arms of a conditional once its condition has branched,
    /// each converted by the distribution of that index, if any
    /// (`saturation.rs`).
    ConditionalArms {
        conditional:  &'tu ConditionalExpression<'tu>,
        then:         Block,
        otherwise:    Block,
        merge:        Block,
        ty:           TypeId,
        distribution: Option<u32>,
    },
    /// Convert the arm of a conditional on the stack as distribution
    /// `.0` gives (`saturation.rs`).
    ConvertArm(u32),
}

/// How expression statements are consumed while retaining their control flow.
/// C99: §6.8.1p4, p. 132; PDF p. 144.
/// GNU extension: GCC "Integer Overflow Builtins" and "Statement Exprs".
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StatementMode {
    Discard,
    Value,
    Effects,
}

/// A value on the operand stack with its C type.
#[derive(Clone, Copy, Debug)]
pub(super) struct Item {
    pub(super) operand: Operand,
    pub(super) ty:      TypeId,
}

/// What an evaluated expression is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Operand {
    Void,
    Value(Value),
    /// Immutable real/imaginary SSA values in the function scratch arena.
    Complex(u32),
    /// An `int` that is 0 or 1, still held as the `i1` of a comparison, so a
    /// condition can branch on it directly.
    Truth(Value),
    /// A `_Float16` value held as an `f32` with the range and precision it
    /// is evaluated to, not yet rounded to `_Float16`; see `half.rs`.
    Excess(Value),
    /// For Clang, a vector of `_Float16` or `__bf16` lanes evaluated in
    /// `float`: the address of an object of its `f32` lanes, 4 bytes
    /// apart, not yet rounded; see `vectors.rs`.
    VectorExcess(Value),
    /// An lvalue or function designator.
    Place(Place),
    /// A structure or union rvalue names its backing place. The alignment
    /// owner retains that place's guarantee; C conversions do not change it.
    /// C99: §6.3.2.1p2, p. 46; PDF p. 58.
    Aggregate(Value),
}

/// Where an lvalue is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    Variable(Var),
    /// The stack pointer, as a GNU local or global register variable names
    /// it.
    StackPointer,
    /// A GNU global register variable: the fixed general register with
    /// this hardware encoding (`global_registers.rs`).
    Register(u8),
    Memory(Value),
    /// A scalar in memory whose bytes are stored in the order opposite the
    /// target's (`storage_order.rs`). It has no address a pointer may hold.
    Reversed(Value),
    /// A part of a volatile complex scalar in reverse order whose whole
    /// scalar is at `whole`: GCC reads both parts to read one, and writes
    /// only the part.
    ReversedPart {
        whole:     Value,
        imaginary: bool,
    },
    /// A bit-field: the address of its storage unit and where in the unit
    /// the field is.
    BitField(Value, BitField),
    Function(FuncId),
}

/// The bits a bit-field member occupies, as semantic analysis laid them out:
/// a bit offset from the member's byte offset, and a width.
/// C99: §6.7.2.1 paragraphs 3-4 and 10, pp. 101-102; PDF pp. 113-114.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct BitFieldBits {
    pub(super) bit_offset: u32,
    pub(super) width:      u32,
    /// GCC's `scalar_storage_order`: the record counts its bits from the
    /// other end of each byte (`storage_order.rs`).
    pub(super) reverse:    bool,
}

/// Where a bit-field is from its place's address: the bytes its bits touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct BitField {
    /// The number of bytes the field touches.
    pub(super) span:            u32,
    /// The field's lowest bit within the first byte.
    pub(super) shift:           u32,
    pub(super) width:           u32,
    /// Whether the field is read with sign extension.
    pub(super) signed:          bool,
    /// The alignment of the place's address.
    pub(super) align:           Align,
    /// The field's bytes are read last to first, and `shift` counts from
    /// the low end of the integer they make that way (`storage_order.rs`).
    pub(super) reverse:         bool,
    /// What GCC's access to a `volatile` field depends on, under
    /// `-fstrict-volatile-bitfields`.
    pub(super) volatile_access: Option<VolatileAccess>,
}

/// What GCC's accesses to a `volatile` bit-field depend on under
/// `-fstrict-volatile-bitfields`: `bit_fields/volatile_access.rs` makes a plan
/// of loads and stores from it. Bits count from the start of the object the
/// place is a part of, as far as constant offsets reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct VolatileAccess {
    /// The field's first bit.
    pub(super) position:     u64,
    /// The field's width in bits.
    pub(super) width:        u32,
    /// The width in bits of the field's declared type.
    pub(super) declared:     u32,
    /// The bits the object is known to be aligned to, at most a word's.
    pub(super) align:        u32,
    /// The first bit of the region a write may touch.
    pub(super) region_start: u64,
    /// The bit after the region a write may touch.
    pub(super) region_end:   u64,
}

/// An automatic object an initializer fills: a declared one, or the
/// unnamed object of a compound literal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Object {
    Local(usize),
    Slot(StackSlot),
}

/// The storage of an automatic object.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Local {
    Variable(Var),
    Slot(StackSlot),
    /// A structure or union parameter: the copy the caller passed, at the
    /// address the entry block receives.
    Address(Value),
    /// A GNU local register variable in the stack pointer, which each read
    /// takes from there. GNU extension: GCC manual, "Local Register
    /// Variables".
    StackPointer,
}

/// Where `break` and `continue` go from inside a loop or switch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct JumpTargets {
    pub(super) break_to:    Block,
    pub(super) continue_to: Option<Block>,
}
