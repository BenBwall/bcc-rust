//! Which calling conventions each reference compiler applies on each bcc
//! target, measured from the code it emits rather than from its warnings:
//! Clang 23 warns that `device_kernel` is not supported on x86-64 and still
//! passes its arguments differently, while it ignores `riscv_vector_cc`
//! there with the same warning.
//!
//! `scripts/calling_convention_effects.py` generates the table: every
//! convention, in its GNU spelling, on the functions of
//! `tests/fixtures/semantic/convention-probe.c` (aggregate, complex,
//! `__int128`, `long double` and vector parameters and results), compiled by
//! the pinned Clang 23 for each bcc target and by GCC 14 for x86-64 Linux,
//! is applied where the output differs from the program without it. CI
//! checks it, and `tests/integration/calling_conventions.rs` checks bcc
//! against it: what the identity's compiler applies, bcc refuses by name
//! (it implements no convention but the target's own), and the rest it
//! compiles as though the attribute were absent. One convention GCC applies
//! and Clang knows nowhere, `no_callee_saved_registers`, bcc refuses under
//! the Clang identity too: Clang's own build of a call to such a function
//! is wrong.
//! GNU extension: GCC manual, "x86 Function Attributes".
//! Clang extension: Clang Attributes Reference, "Calling Conventions".

use crate::target::Target;

/// Whether the compiler bcc's identity follows (`gcc` for GCC 14, else Clang
/// 23) applies the calling convention `name` on `target`; `None` when the
/// table has no measurement (a name that is no convention, or GCC 14 on a
/// target other than x86-64 Linux).
pub(super) fn applied(name: &str, target: Target, gcc: bool) -> Option<bool> {
    let bit = match target {
        | Target::LinuxGnu => LINUX_GNU,
        | Target::LinuxMusl => LINUX_MUSL,
        | Target::WindowsGnu => WINDOWS_GNU,
        | Target::WindowsMsvc => WINDOWS_MSVC,
        | Target::Wasm32Unknown => WASM32,
        | Target::Wasm32Wasi => WASI,
    };
    if gcc && bit & (LINUX_GNU | LINUX_MUSL) == 0 {
        return None;
    }
    let index = CONVENTIONS
        .binary_search_by(|(entry, ..)| (*entry).cmp(name))
        .ok()?;
    let (_, clang, gcc_applied) = CONVENTIONS[index];
    Some((if gcc { gcc_applied } else { clang }) & bit != 0)
}

const LINUX_GNU: u8 = 1;
const LINUX_MUSL: u8 = 1 << 1;
const WINDOWS_GNU: u8 = 1 << 2;
const WINDOWS_MSVC: u8 = 1 << 3;
const WASM32: u8 = 1 << 4;
const WASI: u8 = 1 << 5;

/// Each convention, sorted by name, with the targets where Clang 23 and
/// where GCC 14 apply it.
const CONVENTIONS: &[(&str, u8, u8)] = &[
    // convention-effects:start
    ("aarch64_sve_pcs", 0, 0),
    ("aarch64_vector_pcs", 0, 0),
    ("cdecl", 0, 0),
    (
        "device_kernel",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("fastcall", 0, 0),
    (
        "intel_ocl_bicc",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("m68k_rtd", 0, 0),
    ("ms_abi", LINUX_GNU | LINUX_MUSL, LINUX_GNU | LINUX_MUSL),
    ("no_callee_saved_registers", 0, LINUX_GNU | LINUX_MUSL),
    ("pascal", 0, 0),
    ("pcs", 0, 0),
    (
        "preserve_all",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "preserve_most",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "preserve_none",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "regcall",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("regparm", WASM32 | WASI, 0),
    ("riscv_vector_cc", 0, 0),
    ("riscv_vls_cc", 0, 0),
    ("stdcall", 0, 0),
    (
        "swiftasynccall",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI,
        0,
    ),
    (
        "swiftcall",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI,
        0,
    ),
    ("sysv_abi", WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("thiscall", 0, 0),
    (
        "vectorcall",
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    // convention-effects:end
];

#[cfg(test)]
mod tests {
    use super::CONVENTIONS;

    /// `applied` finds a row by binary search.
    #[test]
    fn the_table_is_sorted() {
        assert!(
            CONVENTIONS.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "sorted"
        );
    }
}
