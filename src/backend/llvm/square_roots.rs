//! GCC's SSE square roots (`__builtin_ia32_sqrtps` and its kin) outside
//! `-fsignaling-nans`: each call runs the instruction through an internal
//! `alwaysinline` helper that folds a constant operand first.
//!
//! The back end keeps the handle of each helper it creates ([`Helpers`])
//! and defines those alone, never looking one up by name: a C function may
//! claim any assembler label (`__asm__("__bcc_sqrtps")`), and LLVM then gives
//! the helper another name. The linkage is internal, not private: a
//! private symbol is written as `.L` and its name, which a C label can
//! spell too (`__asm__(".L__bcc_sqrtps")`) where LLVM never compares them,
//! while an internal one keeps the name LLVM made unique in the module.
//! Names inside file-scope `asm` are text LLVM never sees, so the helpers
//! take names the implementation reserves (`__bcc_`; C99 §7.1.3p1, p. 166;
//! PDF p. 178): only a program that already uses a reserved identifier
//! there can meet one.
//!
//! The instruction itself is side-effecting assembly, so that LLVM keeps the
//! exceptions of a lane nothing reads, as GCC does
//! ([`super::function::instruction_asm`]); LLVM can therefore neither fold
//! nor hoist it. Once LLVM has inlined the helper and propagated the
//! operand, `llvm.is.constant` tells whether the rooted lanes are constant
//! (`LangRef`, "`llvm.is.constant`"). Where every one is also non-negative
//! and not a NaN, the helper takes `llvm.sqrt`, which LLVM folds; otherwise
//! it runs the instruction, and LLVM drops the branch it does not take.
//!
//! Clang folds `llvm.sqrt` of any constant. In the default floating-point
//! environment LLVM assumes, the folded root is the instruction's, correctly
//! rounded to nearest, and no flag is observable (`LangRef`,
//! "Floating-Point Environment"); like Clang's, the fold drops the precision
//! exception of an inexact root, which GCC keeps. A negative or NaN lane
//! keeps the instruction and its invalid-operation exception. The test
//! covers the whole operand: a packed root with one lane that is variable,
//! negative or NaN runs the instruction for every lane, as GCC's does, so a
//! constant lane beside it follows MXCSR's rounding and raises its precision
//! exception, where Clang folds that lane alone. Without `FENV_ACCESS ON`
//! the flags and modes are not the program's to observe (C99 §7.6.1p2).
//! Under `-fsignaling-nans` the instruction always runs, constants
//! included, as GCC's does. Intel SDM Vol. 2B, "SQRTPS", "SQRTPD", "SQRTSS",
//! "SQRTSD".
use std::{
    cell::Cell,
    ffi::CStr,
};

use llvm_sys::LLVMRealPredicate;

use super::{
    api::{
        Linkage,
        Session,
        Ty,
        Val,
    },
    function::instruction_asm,
};
use crate::{
    ir::{
        Intrinsic,
        IntrinsicOperand,
        Type,
    },
    util::bump::Bump,
};

/// The helpers a module's functions call, by [`ROOTS`] entry, without and
/// with AVX, each created on its first call.
#[derive(Default)]
pub(super) struct Helpers<'id>([[Cell<Option<Val<'id>>>; 2]; ROOTS.len()]);

/// A call of the helper that takes the square root `intrinsic` of the one
/// vector in `operands`, created on first use and defined by [`define`]:
/// the VEX form's where the calling function has AVX. `None` for any other
/// intrinsic.
pub(super) fn call<'id>(
    api: &Session<'id>,
    helpers: &Helpers<'id>,
    intrinsic: Intrinsic,
    avx: bool,
    operands: &[Val<'id>],
) -> Option<Val<'id>> {
    let index = ROOTS.iter().position(|root| root.intrinsic == intrinsic)?;
    let ty = vector_type(api, intrinsic)?;
    let ty = api.signature(ty, &[ty], false);
    let slot = &helpers.0[index][usize::from(avx)];
    let function = slot.get().unwrap_or_else(|| {
        let function = api.function(ROOTS[index].helpers[usize::from(avx)], ty);
        slot.set(Some(function));
        function
    });
    Some(api.call(ty, function, operands))
}

/// Defines each helper the module's functions call, after their bodies.
pub(super) fn define<'id>(api: &Session<'id>, arena: &Bump, helpers: &Helpers<'id>) {
    for (root, slots) in ROOTS.iter().zip(&helpers.0) {
        for (avx, slot) in [false, true].into_iter().zip(slots) {
            if let Some(function) = slot.get() {
                define_helper(api, arena, root, avx, function);
            }
        }
    }
}

/// One of GCC's square roots, with the names its helpers ask for, without
/// and with AVX; LLVM renames a helper whose name a C function holds.
struct Root {
    intrinsic: Intrinsic,
    mnemonic:  &'static str,
    /// `sqrtss` and `sqrtsd` root lane 0 alone and keep the other lanes.
    scalar:    bool,
    helpers:   [&'static CStr; 2],
}

const ROOTS: [Root; 4] = [
    Root {
        intrinsic: Intrinsic::SqrtPsStrict,
        mnemonic:  "sqrtps",
        scalar:    false,
        helpers:   [c"__bcc_sqrtps", c"__bcc_vsqrtps"],
    },
    Root {
        intrinsic: Intrinsic::SqrtPdStrict,
        mnemonic:  "sqrtpd",
        scalar:    false,
        helpers:   [c"__bcc_sqrtpd", c"__bcc_vsqrtpd"],
    },
    Root {
        intrinsic: Intrinsic::SqrtSsStrict,
        mnemonic:  "sqrtss",
        scalar:    true,
        helpers:   [c"__bcc_sqrtss", c"__bcc_vsqrtss"],
    },
    Root {
        intrinsic: Intrinsic::SqrtSdStrict,
        mnemonic:  "sqrtsd",
        scalar:    true,
        helpers:   [c"__bcc_sqrtsd", c"__bcc_vsqrtsd"],
    },
];

/// The body of the helper `function`: `llvm.sqrt` where the rooted lanes
/// are constant, non-negative and not NaN, else the instruction.
fn define_helper<'id>(
    api: &Session<'id>,
    arena: &Bump,
    root: &Root,
    avx: bool,
    function: Val<'id>,
) {
    let Some(IntrinsicOperand::Vector(lane, count)) = root.intrinsic.signature().result else {
        return;
    };
    api.linkage(function, Linkage::Internal);
    let attributes = [
        api.indexed_attribute(u32::MAX, "alwaysinline", 0, None),
        api.indexed_attribute(u32::MAX, "nounwind", 0, None),
    ];
    api.add_attributes(function, &attributes, false);
    let entry = api.block(function, c"entry");
    let check = api.block(function, c"check");
    let fold = api.block(function, c"fold");
    let run = api.block(function, c"run");
    let operand = api.param(function, 0);
    let call = |name: &str, ty, args: &[Val<'id>]| {
        let (intrinsic, signature) = api.intrinsic(name, &[ty]);
        api.call(signature, intrinsic, args)
    };
    api.position(entry);
    let zero = api.bits(Type::I32, 0);
    let (rooted, ty) = if root.scalar {
        (api.extract_element(operand, zero), api.ty(lane))
    } else {
        (operand, api.vector(api.ty(lane), u32::from(count)))
    };
    let constant = call("llvm.is.constant", ty, &[rooted]);
    _ = api.branch(constant, check, run);
    api.position(check);
    // Ordered: false for a NaN; true for -0, whose root is -0.
    let mut foldable = api.fcmp(LLVMRealPredicate::LLVMRealOGE, rooted, api.null(ty));
    if !root.scalar {
        let mask = api.vector(api.ty(Type::I1), u32::from(count));
        foldable = call("llvm.vector.reduce.and", mask, &[foldable]);
    }
    _ = api.branch(foldable, fold, run);
    api.position(fold);
    let mut folded = call("llvm.sqrt", ty, &[rooted]);
    if root.scalar {
        folded = api.insert_element(operand, folded, zero);
    }
    _ = api.ret(folded);
    api.position(run);
    let assembled = instruction_asm(api, arena, root.intrinsic, root.mnemonic, avx, &[operand]);
    _ = api.ret(assembled);
}

/// The LLVM type of the square root `intrinsic`'s operand and result.
fn vector_type<'id>(api: &Session<'id>, intrinsic: Intrinsic) -> Option<Ty<'id>> {
    match intrinsic.signature().result {
        | Some(IntrinsicOperand::Vector(lane, count)) =>
            Some(api.vector(api.ty(lane), u32::from(count))),
        | _ => None,
    }
}
