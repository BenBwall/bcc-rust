//! GCC's SSE square roots (`__builtin_ia32_sqrtps` and its kin) outside
//! `-fsignaling-nans`: each call runs the instruction through an internal
//! `alwaysinline` helper that folds a constant operand first.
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
//! Those are the roots LLVM folded when bcc's headers took them through
//! libm's `sqrtf` and `sqrt`, which set `errno` for a negative operand
//! alone, and Clang folds `llvm.sqrt` of any constant. In the default
//! floating-point environment LLVM assumes, the folded root is the
//! instruction's, correctly rounded to nearest, and no flag is observable
//! (`LangRef`, "Floating-Point Environment"); like those, the fold drops the
//! precision exception of an inexact root, which GCC keeps. A negative or
//! NaN lane keeps the instruction and its invalid-operation exception.
//! Under `-fsignaling-nans` the instruction always runs, as `sqrtf` was
//! never folded there. Intel SDM Vol. 2B, "SQRTPS", "SQRTPD", "SQRTSS",
//! "SQRTSD".
use std::ffi::CStr;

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

/// A call of the helper that takes the square root `intrinsic` of the one
/// vector in `operands`, declared on first use and defined by [`define`]:
/// the VEX form's where the calling function has AVX. `None` for any other
/// intrinsic.
pub(super) fn call<'id>(
    api: &Session<'id>,
    intrinsic: Intrinsic,
    avx: bool,
    operands: &[Val<'id>],
) -> Option<Val<'id>> {
    let root = ROOTS.iter().find(|root| root.intrinsic == intrinsic)?;
    let name = root.helpers[usize::from(avx)];
    let ty = vector_type(api, intrinsic)?;
    let ty = api.signature(ty, &[ty], false);
    let function = api
        .named_function(name)
        .unwrap_or_else(|| api.function(name, ty));
    Some(api.call(ty, function, operands))
}

/// Defines each helper the module's functions call, after their bodies.
pub(super) fn define(api: &Session<'_>, arena: &Bump) {
    for root in &ROOTS {
        for (avx, &name) in [false, true].into_iter().zip(&root.helpers) {
            if let Some(function) = api.named_function(name) {
                define_helper(api, arena, root, avx, function);
            }
        }
    }
}

/// One of GCC's square roots, with its helpers' names, without and with
/// AVX.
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
        helpers:   [c"bcc.sqrtps", c"bcc.vsqrtps"],
    },
    Root {
        intrinsic: Intrinsic::SqrtPdStrict,
        mnemonic:  "sqrtpd",
        scalar:    false,
        helpers:   [c"bcc.sqrtpd", c"bcc.vsqrtpd"],
    },
    Root {
        intrinsic: Intrinsic::SqrtSsStrict,
        mnemonic:  "sqrtss",
        scalar:    true,
        helpers:   [c"bcc.sqrtss", c"bcc.vsqrtss"],
    },
    Root {
        intrinsic: Intrinsic::SqrtSdStrict,
        mnemonic:  "sqrtsd",
        scalar:    true,
        helpers:   [c"bcc.sqrtsd", c"bcc.vsqrtsd"],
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
