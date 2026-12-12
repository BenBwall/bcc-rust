//! The attribute names GCC 14.2 recognizes in C for `x86_64-linux-gnu`, with
//! its answers to the feature-checking queries: `__has_attribute(name)` and
//! `__has_cpp_attribute(name)` (always equal), `__has_c_attribute(gnu::name)`
//! and `__has_cpp_attribute(gnu::name)` (nonzero, and then 1, exactly when
//! the name has a `gnu::` spelling), and `__has_c_attribute(name)` (nonzero
//! for the C23 standard attributes alone). Every other name and scope
//! answers 0.
//!
//! The table was read from GCC 14.2 itself (`cc1` of the `gcc-14` package):
//! every identifier-like string in the binary, and every name bcc's catalog
//! holds, was queried in each of those five forms under `-std=c23 -undef`.
//! GCC 14 answers the same in every language mode. GCC's other x86-64
//! targets add their own names: the GCC manual lists `dllimport`,
//! `dllexport`, `selectany` and `shared` for Microsoft Windows, which
//! [`windows`] holds.
//! GNU extension: GCC manual, "Attribute Syntax"; GCC preprocessor manual,
//! "`__has_attribute`", "`__has_c_attribute`", "`__has_cpp_attribute`".
//! <https://gcc.gnu.org/onlinedocs/cpp/_005f_005fhas_005fattribute.html>
//! C23: §6.10.1 paragraph 12 (`__has_c_attribute`), p. 165; PDF p. 178.

/// GCC 14.2's answers for `name`: `__has_attribute`, whether a `gnu::`
/// spelling exists, and `__has_c_attribute` without a scope. `None` when
/// GCC knows no attribute of that name on `windows` or the other targets.
pub(super) fn gcc(name: &str, windows: bool) -> Option<(u64, bool, u64)> {
    if windows
        && let Some(&(_, version, scoped, standard)) =
            WINDOWS.iter().find(|(entry, ..)| *entry == name)
    {
        return Some((version, scoped, standard));
    }
    let index = GCC
        .binary_search_by(|(entry, ..)| (*entry).cmp(name))
        .ok()?;
    let (_, version, scoped, standard) = GCC[index];
    Some((version, scoped, standard))
}

/// The names GCC's Microsoft Windows targets add, from the GCC manual
/// ("Microsoft Windows Function Attributes", "Microsoft Windows Variable
/// Attributes"); no GCC for those targets was at hand to query.
/// <https://gcc.gnu.org/onlinedocs/gcc/Microsoft-Windows-Function-Attributes.html>
const WINDOWS: &[(&str, u64, bool, u64)] = &[
    ("dllexport", 1, true, 0),
    ("dllimport", 1, true, 0),
    ("selectany", 1, true, 0),
    ("shared", 1, true, 0),
];

/// `(name, __has_attribute, gnu:: spelling, __has_c_attribute)`, sorted by
/// name in byte order.
const GCC: &[(&str, u64, bool, u64)] = &[
    ("NSObject", 1, true, 0),
    ("_Noreturn", 202_311, false, 202_311),
    ("access", 1, true, 0),
    ("alias", 1, true, 0),
    ("aligned", 1, true, 0),
    ("alloc_align", 1, true, 0),
    ("alloc_size", 1, true, 0),
    ("always_inline", 1, true, 0),
    ("artificial", 1, true, 0),
    ("assume", 1, true, 0),
    ("assume_aligned", 1, true, 0),
    ("callee_pop_aggregate_return", 1, true, 0),
    ("cdecl", 1, true, 0),
    ("cf_check", 1, true, 0),
    ("cleanup", 1, true, 0),
    ("cold", 1, true, 0),
    ("common", 1, true, 0),
    ("const", 1, true, 0),
    ("constructor", 1, true, 0),
    ("copy", 1, true, 0),
    ("deprecated", 202_311, true, 202_311),
    ("designated_init", 1, true, 0),
    ("destructor", 1, true, 0),
    ("error", 1, true, 0),
    ("expected_throw", 1, true, 0),
    ("externally_visible", 1, true, 0),
    ("fallthrough", 202_311, true, 202_311),
    ("fastcall", 1, true, 0),
    ("fd_arg", 1, true, 0),
    ("fd_arg_read", 1, true, 0),
    ("fd_arg_write", 1, true, 0),
    ("fentry_name", 1, true, 0),
    ("fentry_section", 1, true, 0),
    ("flatten", 1, true, 0),
    ("force_align_arg_pointer", 1, true, 0),
    ("format", 1, true, 0),
    ("format_arg", 1, true, 0),
    ("function_return", 1, true, 0),
    ("gcc_struct", 1, true, 0),
    ("gnu_inline", 1, true, 0),
    ("hardbool", 1, true, 0),
    ("hot", 1, true, 0),
    ("ifunc", 1, true, 0),
    ("indirect_branch", 1, true, 0),
    ("indirect_return", 1, true, 0),
    ("interrupt", 1, true, 0),
    ("leaf", 1, true, 0),
    ("malloc", 1, true, 0),
    ("may_alias", 1, true, 0),
    ("maybe_unused", 202_311, false, 202_311),
    ("mode", 1, true, 0),
    ("ms_abi", 1, true, 0),
    ("ms_hook_prologue", 1, true, 0),
    ("ms_struct", 1, true, 0),
    ("naked", 1, true, 0),
    ("no_address_safety_analysis", 1, true, 0),
    ("no_callee_saved_registers", 1, true, 0),
    ("no_caller_saved_registers", 1, true, 0),
    ("no_icf", 1, true, 0),
    ("no_instrument_function", 1, true, 0),
    ("no_profile_instrument_function", 1, true, 0),
    ("no_reorder", 1, true, 0),
    ("no_sanitize", 1, true, 0),
    ("no_sanitize_address", 1, true, 0),
    ("no_sanitize_coverage", 1, true, 0),
    ("no_sanitize_thread", 1, true, 0),
    ("no_sanitize_undefined", 1, true, 0),
    ("no_split_stack", 1, true, 0),
    ("no_stack_limit", 1, true, 0),
    ("no_stack_protector", 1, true, 0),
    ("nocf_check", 1, true, 0),
    ("noclone", 1, true, 0),
    ("nocommon", 1, true, 0),
    ("nodirect_extern_access", 1, true, 0),
    ("nodiscard", 202_311, false, 202_311),
    ("noinit", 1, true, 0),
    ("noinline", 1, true, 0),
    ("noipa", 1, true, 0),
    ("nonnull", 1, true, 0),
    ("nonstring", 1, true, 0),
    ("noplt", 1, true, 0),
    ("noreturn", 202_311, true, 202_311),
    ("nothrow", 1, true, 0),
    ("null_terminated_string_arg", 1, true, 0),
    ("objc_nullability", 1, true, 0),
    ("objc_root_class", 1, true, 0),
    ("optimize", 1, true, 0),
    ("packed", 1, true, 0),
    ("patchable_function_entry", 1, true, 0),
    ("persistent", 1, true, 0),
    ("pure", 1, true, 0),
    ("regparm", 1, true, 0),
    ("retain", 1, true, 0),
    ("returns_nonnull", 1, true, 0),
    ("returns_twice", 1, true, 0),
    ("scalar_storage_order", 1, true, 0),
    ("section", 1, true, 0),
    ("sentinel", 1, true, 0),
    ("signed_bool_precision", 1, true, 0),
    ("simd", 1, true, 0),
    ("sseregparm", 1, true, 0),
    ("stack_protect", 1, true, 0),
    ("stdcall", 1, true, 0),
    ("strict_flex_array", 1, true, 0),
    ("strub", 1, true, 0),
    ("symver", 1, true, 0),
    ("sysv_abi", 1, true, 0),
    ("tainted_args", 1, true, 0),
    ("target", 1, true, 0),
    ("target_clones", 1, true, 0),
    ("target_version", 1, true, 0),
    ("thiscall", 1, true, 0),
    ("tls_model", 1, true, 0),
    ("transaction_callable", 1, true, 0),
    ("transaction_may_cancel_outer", 1, true, 0),
    ("transaction_pure", 1, true, 0),
    ("transaction_safe", 1, true, 0),
    ("transaction_safe_dynamic", 1, true, 0),
    ("transaction_unsafe", 1, true, 0),
    ("transaction_wrap", 1, true, 0),
    ("transparent_union", 1, true, 0),
    ("unavailable", 1, true, 0),
    ("uninitialized", 1, true, 0),
    ("unused", 1, true, 0),
    ("used", 1, true, 0),
    ("vector_mask", 1, true, 0),
    ("vector_size", 1, true, 0),
    ("visibility", 1, true, 0),
    ("volatile", 1, true, 0),
    ("warn_if_not_aligned", 1, true, 0),
    ("warn_unused", 1, true, 0),
    ("warn_unused_result", 1, true, 0),
    ("warning", 1, true, 0),
    ("weak", 1, true, 0),
    ("weakref", 1, true, 0),
    ("zero_call_used_regs", 1, true, 0),
];

// Tests
#[cfg(test)]
mod tests {
    use super::{
        super::gcc_attribute_version,
        GCC,
    };
    use crate::target::Target;

    /// The names GCC 14.2 knows on x86-64 Linux whose meaning bcc refuses,
    /// drops with a warning, or does not know: GCC's identity answers 0 for
    /// each, which `language-standards.md` lists.
    const NOT_IMPLEMENTED: &[&str] = &[
        "callee_pop_aggregate_return",
        "copy",
        "expected_throw",
        "fd_arg",
        "fd_arg_read",
        "fd_arg_write",
        "fentry_section",
        "ms_abi",
        "no_callee_saved_registers",
        "nodirect_extern_access",
        "noinit",
        "objc_nullability",
        "persistent",
        "signed_bool_precision",
        "sseregparm",
        "strub",
        "symver",
        "tainted_args",
        "target_clones",
        "target_version",
        "transaction_callable",
        "transaction_may_cancel_outer",
        "transaction_pure",
        "transaction_safe",
        "transaction_safe_dynamic",
        "transaction_unsafe",
        "transaction_wrap",
        "vector_mask",
        "volatile",
    ];

    /// Under GCC's identity every query answers as GCC 14.2 does, except
    /// that each name of [`NOT_IMPLEMENTED`], and only those, answers 0.
    #[test]
    fn gcc_answers_follow_gcc_14_for_implemented_attributes() {
        assert!(GCC.windows(2).all(|pair| pair[0].0 < pair[1].0), "sorted");
        for &(name, version, scoped, standard) in GCC {
            let excluded = NOT_IMPLEMENTED.contains(&name);
            let expected = |answer: u64| if excluded { 0 } else { answer };
            let target = Target::LinuxGnu;
            assert_eq!(
                gcc_attribute_version(None, name, false, target),
                expected(version),
                "{name}"
            );
            assert_eq!(
                gcc_attribute_version(Some("gnu"), name, false, target),
                expected(u64::from(scoped)),
                "gnu::{name}"
            );
            assert_eq!(
                gcc_attribute_version(None, name, true, target),
                expected(standard),
                "__has_c_attribute({name})"
            );
            assert_eq!(gcc_attribute_version(Some("clang"), name, false, target), 0);
        }
        for name in NOT_IMPLEMENTED {
            assert!(GCC.iter().any(|entry| entry.0 == *name), "{name}");
        }
    }

    /// Attributes GCC does not know answer 0 under its identity, also
    /// those bcc implements for Clang (`overloadable`), and the standard
    /// attributes GCC 14 lacks; the Windows names and conventions follow
    /// the target.
    #[test]
    fn gcc_answers_depend_on_gcc_and_the_target() {
        for name in [
            "overloadable",
            "unsequenced",
            "reproducible",
            "unknown_name",
        ] {
            assert_eq!(gcc_attribute_version(None, name, true, Target::LinuxGnu), 0);
            assert_eq!(
                gcc_attribute_version(None, name, false, Target::LinuxGnu),
                0
            );
        }
        assert_eq!(
            gcc_attribute_version(None, "nodiscard", false, Target::LinuxGnu),
            202_311
        );
        assert_eq!(
            gcc_attribute_version(Some("gnu"), "nodiscard", true, Target::LinuxGnu),
            0
        );
        assert_eq!(
            gcc_attribute_version(None, "hardbool", false, Target::LinuxGnu),
            1
        );
        for (target, windows) in [
            (Target::LinuxGnu, false),
            (Target::WindowsGnu, true),
            (Target::WindowsMsvc, true),
        ] {
            let answer = u64::from(windows);
            assert_eq!(
                gcc_attribute_version(None, "dllimport", false, target),
                answer
            );
            assert_eq!(gcc_attribute_version(None, "ms_abi", false, target), answer);
            assert_eq!(
                gcc_attribute_version(None, "sysv_abi", false, target),
                1 - answer
            );
            assert_eq!(gcc_attribute_version(None, "shared", false, target), 0);
        }
    }
}
