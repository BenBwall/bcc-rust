//! The host thread's floating environment while the compiler runs. The
//! compiler's own floating arithmetic (the optimizer's folds, conversions
//! of host values, the interpreter's work outside the program's operations)
//! must not depend on the rounding mode or the flush-to-zero bits of the
//! thread that calls it: a library caller may have set them, and a new
//! thread inherits them. [`DefaultEnvironment`] installs the default
//! environment for a compilation, to nearest with every exception masked
//! and subnormals kept, and gives the caller's back when it ends, however
//! it ends. Elsewhere than x86-64 it does nothing.
//! C99: §7.6 paragraph 1, p. 186; PDF p. 198; §F.7.2 paragraph 1, p. 448;
//! PDF p. 460 (translation in the default modes).

/// The caller's MXCSR and x87 control word, given back on drop.
pub(crate) struct DefaultEnvironment {
    #[cfg(target_arch = "x86_64")]
    saved: (u32, u16),
}

impl DefaultEnvironment {
    /// Installs the default environment until the value is dropped.
    pub(crate) fn install() -> Self {
        #[cfg(target_arch = "x86_64")]
        {
            let mut csr = 0_u32;
            let mut word = 0_u16;
            let default_csr = 0x1F80_u32;
            let default_word = 0x037F_u16;
            // SAFETY: The block reads and writes the named locals and the
            // two control registers only.
            unsafe {
                core::arch::asm!(
                    "stmxcsr dword ptr [{csr}]",
                    "fnstcw word ptr [{word}]",
                    "ldmxcsr dword ptr [{default_csr}]",
                    "fldcw word ptr [{default_word}]",
                    csr = in(reg) &raw mut csr,
                    word = in(reg) &raw mut word,
                    default_csr = in(reg) &raw const default_csr,
                    default_word = in(reg) &raw const default_word,
                    options(nostack, preserves_flags),
                );
            }
            Self { saved: (csr, word) }
        }
        #[cfg(not(target_arch = "x86_64"))]
        Self {}
    }
}

impl Drop for DefaultEnvironment {
    fn drop(&mut self) {
        #[cfg(target_arch = "x86_64")]
        {
            let (csr, word) = self.saved;
            // SAFETY: As in `install`; the caller's own values go back.
            unsafe {
                core::arch::asm!(
                    "ldmxcsr dword ptr [{csr}]",
                    "fldcw word ptr [{word}]",
                    csr = in(reg) &raw const csr,
                    word = in(reg) &raw const word,
                    options(nostack, preserves_flags),
                );
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(not(target_arch = "x86_64"), expect(dead_code, reason = "x86-64 only"))]
#[expect(
    clippy::disallowed_macros,
    reason = "The test compares debug text of two outcomes."
)]
mod tests {
    /// A program that cannot see its environment computes with the host's
    /// own arithmetic in the interpreter: `1 / 3`, which rounds down to
    /// nearest in both formats, shows any mode the caller left.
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

    #[cfg(target_arch = "x86_64")]
    /// Runs `body` with this thread's MXCSR and x87 control word set to
    /// round upward, and restores them.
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

    /// A program that sets the upward mode and then traps.
    const TRAPS_UPWARD: &str = "function @fesetround(i32) -> i32 external

function @upward() -> i32 external {
block0:
    v0 = iconst.i32 2048
    v1 = call @fesetround(v0)
    trap
    unreachable
}
";

    /// This thread's MXCSR without its flags and its x87 control word.
    #[cfg(target_arch = "x86_64")]
    fn host_registers() -> (u32, u16) {
        let mut csr = 0_u32;
        let mut word = 0_u16;
        // SAFETY: Only the named locals.
        unsafe {
            core::arch::asm!(
                "stmxcsr dword ptr [{csr}]",
                "fnstcw word ptr [{word}]",
                csr = in(reg) &raw mut csr,
                word = in(reg) &raw mut word,
                options(nostack, preserves_flags),
            );
        }
        (csr & !0x3F, word)
    }

    /// The program's mode lives only inside the interpreter's `asm!`
    /// blocks, which restore the host's registers before any other code
    /// runs, so a program that traps while running upward leaves this
    /// thread's environment as it was, and a later program computes to
    /// nearest.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn a_trap_in_another_mode_leaves_the_host_environment() {
        let before = host_registers();
        let run = crate::backend::interpreter::run_text(TRAPS_UPWARD, "upward");
        assert!(
            matches!(
                run.result,
                Ok(crate::backend::interpreter::Outcome {
                    termination: crate::backend::interpreter::Termination::Aborted,
                    ..
                })
            ),
            "{:?}",
            run.result
        );
        assert_eq!(host_registers(), before);
        let third = format!(
            "{:?}",
            crate::backend::interpreter::run_text(THIRD, "third").result
        );
        let nearest = crate::test_support::on_compilation_stack(|| {
            format!(
                "{:?}",
                crate::backend::interpreter::run_text(THIRD, "third").result
            )
        });
        assert_eq!(third, nearest);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn a_compilation_ignores_the_callers_rounding_mode() {
        let run = || {
            crate::test_support::on_compilation_stack(|| {
                format!(
                    "{:?}",
                    crate::backend::interpreter::run_text(THIRD, "third").result
                )
            })
        };
        let nearest = run();
        assert!(nearest.contains("Returned"), "{nearest}");
        assert_eq!(upward(run), nearest);
    }
}
