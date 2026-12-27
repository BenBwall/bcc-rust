//! Which calling conventions each reference compiler applies on each bcc
//! target, measured from the code it emits rather than from its warnings:
//! Clang 23 warns that `device_kernel` is not supported on x86-64 and still
//! passes its arguments differently, while it ignores `riscv_vector_cc`
//! there with the same warning.
//!
//! `scripts/calling_convention_effects.py` generates the table: every
//! convention, in each spelling (the compilers differ by spelling: GCC
//! applies `no_callee_saved_registers` written `__attribute__` or
//! `[[gnu::]]` and ignores `[[clang::]]`), on the functions of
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

/// How a convention is written, the table's second key.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum Spelling {
    /// `__attribute__((name))` (and the `__declspec` keywords).
    Gnu,
    /// `[[gnu::name]]`.
    GnuScope,
    /// `[[clang::name]]`.
    ClangScope,
    /// A Microsoft keyword: `__vectorcall`, `__stdcall`, `__cdecl`,
    /// `__fastcall`, `__thiscall`.
    Keyword,
}

/// Whether the compiler bcc's identity follows (`gcc` for GCC 14, else Clang
/// 23) applies the calling convention `name` written in `spelling` on
/// `target`; `None` when the table has no measurement (a name that is no
/// convention, or GCC 14 on a target other than x86-64 Linux).
pub(super) fn applied(name: &str, spelling: Spelling, target: Target, gcc: bool) -> Option<bool> {
    let bit = target_bit(target);
    if gcc && bit & (LINUX_GNU | LINUX_MUSL) == 0 {
        return None;
    }
    let (_, _, clang, gcc_applied) = row(name, spelling)?;
    Some((if gcc { gcc_applied } else { clang }) & bit != 0)
}

/// Whether GCC 14 applies `name` written in `spelling` on any target it
/// was measured on: a convention a correct call to a GCC-compiled function
/// needs, which bcc refuses by name under Clang's identity too where Clang
/// knows it nowhere (`no_callee_saved_registers`).
pub(super) fn gcc_applies(name: &str, spelling: Spelling) -> bool {
    row(name, spelling).is_some_and(|(.., gcc)| gcc != 0)
}

/// `target`'s bit in the tables.
const fn target_bit(target: Target) -> u8 {
    match target {
        | Target::LinuxGnu => LINUX_GNU,
        | Target::LinuxMusl => LINUX_MUSL,
        | Target::WindowsGnu => WINDOWS_GNU,
        | Target::WindowsMsvc => WINDOWS_MSVC,
        | Target::Wasm32Unknown => WASM32,
        | Target::Wasm32Wasi => WASI,
    }
}

fn row(name: &str, spelling: Spelling) -> Option<(&'static str, Spelling, u8, u8)> {
    CONVENTIONS
        .binary_search_by(|(entry, written, ..)| (*entry, *written).cmp(&(name, spelling)))
        .ok()
        .map(|index| CONVENTIONS[index])
}

const LINUX_GNU: u8 = 1;
const LINUX_MUSL: u8 = 1 << 1;
const WINDOWS_GNU: u8 = 1 << 2;
const WINDOWS_MSVC: u8 = 1 << 3;
const WASM32: u8 = 1 << 4;
const WASI: u8 = 1 << 5;
const GNU: Spelling = Spelling::Gnu;
const GNU_SCOPE: Spelling = Spelling::GnuScope;
const CLANG_SCOPE: Spelling = Spelling::ClangScope;
const KEYWORD: Spelling = Spelling::Keyword;

/// Whether the convention `name` written in `spelling` makes a function's
/// type distinct from the plain one on `target` for the compiler of bcc's
/// identity (`gcc` for GCC 14, else Clang 23): what `_Generic` sees, which
/// is not what it does to code (`applied`): Clang keeps `regparm` in the type
/// on x86-64 and `device_kernel` on wasm32, and changes neither's code there.
/// GCC 14 off x86-64 Linux is unmeasured and makes nothing distinct, as
/// before. `scripts/convention_types.py` measures the table.
pub(super) fn distinct(name: &str, spelling: Spelling, target: Target, gcc: bool) -> bool {
    let bit = target_bit(target);
    DISTINCT
        .binary_search_by(|(entry, written, ..)| (*entry, *written).cmp(&(name, spelling)))
        .is_ok_and(|index| {
            let (_, _, clang, gcc_distinct) = DISTINCT[index];
            (if gcc { gcc_distinct } else { clang }) & bit != 0
        })
}

/// Each convention and spelling that makes a function type distinct on some
/// target, sorted, with the targets where Clang 23 and where GCC 14 make it
/// so.
#[rustfmt::skip]
const DISTINCT: &[(&str, Spelling, u8, u8)] = &[
    // convention-types:start
    ("device_kernel", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI, 0),
    ("device_kernel", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI, 0),
    ("intel_ocl_bicc", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("ms_abi", GNU, LINUX_GNU | LINUX_MUSL, LINUX_GNU | LINUX_MUSL),
    ("ms_abi", GNU_SCOPE, LINUX_GNU | LINUX_MUSL, LINUX_GNU | LINUX_MUSL),
    ("no_callee_saved_registers", GNU, 0, LINUX_GNU | LINUX_MUSL),
    ("no_callee_saved_registers", GNU_SCOPE, 0, LINUX_GNU | LINUX_MUSL),
    ("no_caller_saved_registers", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("no_caller_saved_registers", GNU_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("preserve_all", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("preserve_all", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("preserve_most", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("preserve_most", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("preserve_none", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("preserve_none", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("regcall", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("regcall", GNU_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("regcall", KEYWORD, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("regparm", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("regparm", GNU_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("swiftasynccall", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI, 0),
    ("swiftasynccall", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI, 0),
    ("swiftcall", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI, 0),
    ("swiftcall", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI, 0),
    ("sysv_abi", GNU, WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("sysv_abi", GNU_SCOPE, WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("vectorcall", GNU, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("vectorcall", CLANG_SCOPE, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("vectorcall", KEYWORD, LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC, 0),
    // convention-types:end
];

/// Each convention and spelling, sorted, with the targets where Clang 23
/// and where GCC 14 apply it.
const CONVENTIONS: &[(&str, Spelling, u8, u8)] = &[
    // convention-effects:start
    ("aarch64_sve_pcs", GNU, 0, 0),
    ("aarch64_sve_pcs", GNU_SCOPE, 0, 0),
    ("aarch64_sve_pcs", CLANG_SCOPE, 0, 0),
    ("aarch64_vector_pcs", GNU, 0, 0),
    ("aarch64_vector_pcs", GNU_SCOPE, 0, 0),
    ("aarch64_vector_pcs", CLANG_SCOPE, 0, 0),
    ("cdecl", GNU, 0, 0),
    ("cdecl", GNU_SCOPE, 0, 0),
    ("cdecl", CLANG_SCOPE, 0, 0),
    ("cdecl", KEYWORD, 0, 0),
    (
        "device_kernel",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("device_kernel", GNU_SCOPE, 0, 0),
    (
        "device_kernel",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("fastcall", GNU, 0, 0),
    ("fastcall", GNU_SCOPE, 0, 0),
    ("fastcall", CLANG_SCOPE, 0, 0),
    ("fastcall", KEYWORD, 0, 0),
    (
        "intel_ocl_bicc",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("intel_ocl_bicc", GNU_SCOPE, 0, 0),
    ("intel_ocl_bicc", CLANG_SCOPE, 0, 0),
    ("m68k_rtd", GNU, 0, 0),
    ("m68k_rtd", GNU_SCOPE, 0, 0),
    ("m68k_rtd", CLANG_SCOPE, 0, 0),
    (
        "ms_abi",
        GNU,
        LINUX_GNU | LINUX_MUSL,
        LINUX_GNU | LINUX_MUSL,
    ),
    (
        "ms_abi",
        GNU_SCOPE,
        LINUX_GNU | LINUX_MUSL,
        LINUX_GNU | LINUX_MUSL,
    ),
    ("ms_abi", CLANG_SCOPE, 0, 0),
    ("no_callee_saved_registers", GNU, 0, LINUX_GNU | LINUX_MUSL),
    (
        "no_callee_saved_registers",
        GNU_SCOPE,
        0,
        LINUX_GNU | LINUX_MUSL,
    ),
    ("no_callee_saved_registers", CLANG_SCOPE, 0, 0),
    ("pascal", GNU, 0, 0),
    ("pascal", GNU_SCOPE, 0, 0),
    ("pascal", CLANG_SCOPE, 0, 0),
    ("pascal", KEYWORD, 0, 0),
    ("pcs", GNU, 0, 0),
    ("pcs", GNU_SCOPE, 0, 0),
    ("pcs", CLANG_SCOPE, 0, 0),
    (
        "preserve_all",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("preserve_all", GNU_SCOPE, 0, 0),
    (
        "preserve_all",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "preserve_most",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("preserve_most", GNU_SCOPE, 0, 0),
    (
        "preserve_most",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "preserve_none",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("preserve_none", GNU_SCOPE, 0, 0),
    (
        "preserve_none",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "regcall",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "regcall",
        GNU_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("regcall", CLANG_SCOPE, 0, 0),
    (
        "regcall",
        KEYWORD,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("regparm", GNU, WASM32 | WASI, 0),
    ("regparm", GNU_SCOPE, WASM32 | WASI, 0),
    ("regparm", CLANG_SCOPE, 0, 0),
    ("riscv_vector_cc", GNU, 0, 0),
    ("riscv_vector_cc", GNU_SCOPE, 0, 0),
    ("riscv_vector_cc", CLANG_SCOPE, 0, 0),
    ("riscv_vls_cc", GNU, 0, 0),
    ("riscv_vls_cc", GNU_SCOPE, 0, 0),
    ("riscv_vls_cc", CLANG_SCOPE, 0, 0),
    ("stdcall", GNU, 0, 0),
    ("stdcall", GNU_SCOPE, 0, 0),
    ("stdcall", CLANG_SCOPE, 0, 0),
    ("stdcall", KEYWORD, 0, 0),
    (
        "swiftasynccall",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI,
        0,
    ),
    ("swiftasynccall", GNU_SCOPE, 0, 0),
    (
        "swiftasynccall",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI,
        0,
    ),
    (
        "swiftcall",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI,
        0,
    ),
    ("swiftcall", GNU_SCOPE, 0, 0),
    (
        "swiftcall",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC | WASM32 | WASI,
        0,
    ),
    ("sysv_abi", GNU, WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("sysv_abi", GNU_SCOPE, WINDOWS_GNU | WINDOWS_MSVC, 0),
    ("sysv_abi", CLANG_SCOPE, 0, 0),
    ("thiscall", GNU, 0, 0),
    ("thiscall", GNU_SCOPE, 0, 0),
    ("thiscall", CLANG_SCOPE, 0, 0),
    ("thiscall", KEYWORD, 0, 0),
    (
        "vectorcall",
        GNU,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    ("vectorcall", GNU_SCOPE, 0, 0),
    (
        "vectorcall",
        CLANG_SCOPE,
        LINUX_GNU | LINUX_MUSL | WINDOWS_GNU | WINDOWS_MSVC,
        0,
    ),
    (
        "vectorcall",
        KEYWORD,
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
            CONVENTIONS
                .windows(2)
                .all(|pair| (pair[0].0, pair[0].1) < (pair[1].0, pair[1].1)),
            "sorted"
        );
    }
}
