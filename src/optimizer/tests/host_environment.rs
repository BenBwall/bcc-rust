//! The optimizer folds floating constants with the host's arithmetic, which
//! must not see the rounding mode of the thread that called the compiler:
//! a compilation installs the default environment
//! (`util/host_floating.rs`), so a caller running upward gets the same
//! module.

use super::*;

const THIRD: &str = "function @third() -> f64 external {
block0:
    v0 = fconst.f64 0x3FF0000000000000
    v1 = fconst.f64 0x4008000000000000
    v2 = fdiv.f64 v0, v1
    v3 = fconst.f32 0x3F800000
    v4 = fconst.f32 0x40400000
    v5 = fdiv.f32 v3, v4
    v6 = fpext.f64 v5
    v7 = fadd.f64 v2, v6
    return v7
}
";

/// Runs `body` with this thread's MXCSR and x87 control word set to round
/// upward, and restores them.
#[cfg(target_arch = "x86_64")]
fn upward<R>(body: impl FnOnce() -> R) -> R {
    let mut saved_csr = 0_u32;
    let mut saved_word = 0_u16;
    let csr = 0x5F80_u32;
    let word = 0x0B7F_u16;
    // SAFETY: Only the named locals and the control registers.
    unsafe {
        core::arch::asm!(
            "stmxcsr dword ptr [{saved_csr}]",
            "fnstcw word ptr [{saved_word}]",
            "ldmxcsr dword ptr [{csr}]",
            "fldcw word ptr [{word}]",
            saved_csr = in(reg) &raw mut saved_csr,
            saved_word = in(reg) &raw mut saved_word,
            csr = in(reg) &raw const csr,
            word = in(reg) &raw const word,
            options(nostack, preserves_flags),
        );
    }
    let result = body();
    // SAFETY: As above.
    unsafe {
        core::arch::asm!(
            "ldmxcsr dword ptr [{saved_csr}]",
            "fldcw word ptr [{saved_word}]",
            saved_csr = in(reg) &raw const saved_csr,
            saved_word = in(reg) &raw const saved_word,
            options(nostack, preserves_flags),
        );
    }
    result
}

#[cfg(target_arch = "x86_64")]
#[test]
fn folding_ignores_the_callers_rounding_mode() {
    let compile = || {
        crate::test_support::on_compilation_stack(|| {
            optimize_text(THIRD, &OptimizerOptions::default()).0
        })
    };
    let nearest = compile();
    // 1/3 rounds down to nearest in both formats, so the upward mode would
    // show in a fold that read it.
    assert!(!nearest.contains("fdiv"), "{nearest}");
    let caller = upward(compile);
    assert_eq!(caller, nearest);
}
