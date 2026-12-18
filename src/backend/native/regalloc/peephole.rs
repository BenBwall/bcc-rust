//! Peepholes on the allocated function, where registers are known: a copy
//! followed by an addition to the copy becomes one `lea`, an addition to
//! the result of a `lea` folds into it, and a copy straight back after a
//! copy goes.
//!
//! Coalescing already turns `mov d, a; add d, b` into one `add` when `a`
//! dies there; when `a` lives on, the copy stays, and a three-operand `lea`
//! does both. An `add` sets the flags and a `lea` does not, so a pair is
//! combined only where no later instruction reads the flags before another
//! one sets them. A 32-bit `add` also clears the upper half of its register,
//! which a 64-bit `lea` does not; a 32-bit addition computes a value of at
//! most 32 bits, whose upper bits are unspecified (see "Narrow integer
//! representation" in `docs/design/native-backend.md`), and an `i1` sum is
//! masked with `andl $1` right after, so that half is never read.

use crate::backend::native::mir::{
    AluOp,
    Base,
    Index,
    MFunction,
    MInst,
    Mem,
    Operand,
    Width,
};

/// Combines the copy-and-add and `lea`-and-add pairs of `func` and deletes
/// copies back. Each block is compacted in place in one pass: the kept
/// instructions are `insts[..kept]`, and each next one is tried against the
/// last of them, so a long block costs its length, not a shift of its rest
/// for every instruction removed.
pub(super) fn combine(func: &mut MFunction<'_>) {
    for block in &mut func.blocks {
        let tracked = !block.sources.is_empty();
        let mut kept = 0_usize;
        for read in 0..block.insts.len() {
            let next = block.insts[read];
            if let Some(last) = kept.checked_sub(1) {
                if copies_back(block.insts[last], next) {
                    continue;
                }
                if let Some(lea) = combined(block.insts[last], next)
                    && !flags_read_after(&block.insts[read + 1..])
                {
                    block.insts[last] = lea;
                    // The `lea` is the addition, whatever the copy before it
                    // was for.
                    if tracked {
                        block.sources[last] = block.sources[read];
                    }
                    // The `lea` may combine with the next addition too.
                    continue;
                }
            }
            block.insts[kept] = next;
            if tracked {
                block.sources[kept] = block.sources[read];
            }
            kept += 1;
        }
        block.insts.truncate(kept);
        if tracked {
            block.sources.truncate(kept);
        }
    }
}

/// The `lea` that does what `first` and then `second` do, if there is one.
fn combined(first: MInst, second: MInst) -> Option<MInst> {
    let MInst::Alu {
        op: op @ (AluOp::Add | AluOp::Sub),
        width: Width::B32 | Width::B64,
        dst,
        src,
    } = second
    else {
        return None;
    };
    let addr = match first {
        | MInst::Mov {
            width: Width::B64,
            dst: copy,
            src: Operand::Reg(from),
        } if copy == dst && from != dst => Mem::new(Base::Reg(from), 0),
        // A GOT entry's operand has no displacement to fold into.
        | MInst::Lea { dst: result, addr }
            if result == dst && !matches!(addr.base, Base::Got(_) | Base::GotTpoff(_)) =>
            addr,
        | _ => return None,
    };
    let addr = match (op, src) {
        | (AluOp::Add, Operand::Imm(imm)) => Mem {
            disp: addr.disp.checked_add(imm)?,
            ..addr
        },
        | (AluOp::Sub, Operand::Imm(imm)) => Mem {
            disp: addr.disp.checked_sub(imm)?,
            ..addr
        },
        | (AluOp::Add, Operand::Reg(reg))
            if reg != dst && addr.index.is_none() && matches!(addr.base, Base::Reg(_)) =>
            Mem {
                index: Some(Index { reg, scale: 1 }),
                ..addr
            },
        | _ => return None,
    };
    Some(MInst::Lea { dst, addr })
}

/// Whether `second` copies back what `first` copied: `mov b, a; mov a, b`.
fn copies_back(first: MInst, second: MInst) -> bool {
    match (first, second) {
        | (
            MInst::Mov {
                width: Width::B64,
                dst,
                src: Operand::Reg(src),
            },
            MInst::Mov {
                width: Width::B64,
                dst: back,
                src: Operand::Reg(from),
            },
        )
        | (
            MInst::XMov {
                width: Width::B64,
                dst,
                src: Operand::Reg(src),
            },
            MInst::XMov {
                width: Width::B64,
                dst: back,
                src: Operand::Reg(from),
            },
        ) => back == src && from == dst,
        | _ => false,
    }
}

/// Whether an instruction of `rest` reads the flags before one overwrites
/// them. Flags never live across blocks.
fn flags_read_after(rest: &[MInst]) -> bool {
    for inst in rest {
        let (reads, writes) = inst.flags();
        if reads {
            return true;
        }
        if writes {
            return false;
        }
    }
    false
}
