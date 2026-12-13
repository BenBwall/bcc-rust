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

/// The GCC attributes bcc accepts without the effect GCC gives them, which
/// GCC's identity therefore answers 0 for, with what bcc lacks. The others
/// GCC answers nonzero for bcc implements, or they have no effect bcc must
/// honor (`tests/fixtures/semantic/gcc-attribute-status.snap` lists each).
pub(super) const UNIMPLEMENTED: &[(&str, &str)] = &[
    ("NSObject", "an Objective-C attribute"),
    ("access", "no -Wstringop-overflow diagnostics"),
    ("alloc_size", "__builtin_object_size does not read it"),
    ("cf_check", "-fcf-protection does not read it"),
    ("designated_init", "no -Wdesignated-init diagnostic"),
    ("fentry_name", "-pg does not read it"),
    (
        "force_align_arg_pointer",
        "the stack is not realigned on entry",
    ),
    ("function_return", "no return thunks"),
    ("indirect_branch", "no indirect branch thunks"),
    ("indirect_return", "-fcf-protection does not read it"),
    ("ms_hook_prologue", "no hot-patch prologue"),
    (
        "no_address_safety_analysis",
        "not the no_sanitize_address it names",
    ),
    ("nocf_check", "-fcf-protection does not read it"),
    ("nonstring", "no -Wstringop-truncation diagnostics"),
    (
        "null_terminated_string_arg",
        "no -Wstringop-overread diagnostics",
    ),
    ("objc_root_class", "an Objective-C attribute"),
    ("patchable_function_entry", "no patchable entry padding"),
    (
        "retain",
        "no SHF_GNU_RETAIN section; --gc-sections may drop the object",
    ),
    ("sentinel", "no missing-sentinel diagnostic"),
    (
        "shared",
        "no section shared between processes; Clang's name is CUDA's",
    ),
    ("simd", "no vector variants are emitted"),
    ("stack_protect", "-fstack-protector does not read it"),
    ("warn_if_not_aligned", "no -Wif-not-aligned diagnostic"),
    (
        "warn_unused_result",
        "GCC's middle end reports it when compiling; not modeled",
    ),
    (
        "zero_call_used_regs",
        "call-used registers are not zeroed on return",
    ),
];

/// Why bcc answers nonzero for a GCC attribute its catalog only accepts
/// ([`super::Rule::Accepted`]): what implements it, or why it has no effect
/// bcc must honor. A unit test requires a reason for every such name.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "The reasons the status snapshot prints; answers read the rules."
    )
)]
pub(super) const ACCEPTED: &[(&str, &str)] = &[
    (
        "alloc_align",
        "an optimization promise; bcc's optimizer assumes nothing",
    ),
    ("artificial", "debugging information only"),
    (
        "assume",
        "an optimization promise; bcc evaluates nothing it holds",
    ),
    (
        "assume_aligned",
        "an optimization promise; bcc's optimizer assumes nothing",
    ),
    ("cold", "a placement hint"),
    (
        "const",
        "kept for Clang's purity rules (`attributes/entities.rs`); a promise",
    ),
    (
        "deprecated",
        "-Wdeprecated-declarations at each use (`attributes/availability.rs`)",
    ),
    ("externally_visible", "only -fwhole-program and LTO read it"),
    (
        "fallthrough",
        "-Wimplicit-fallthrough reads it (`reachability/gcc_fallthrough`)",
    ),
    ("flatten", "an inlining hint"),
    ("gnu_inline", "GNU inline semantics (`functions.rs`)"),
    ("hot", "a placement hint"),
    ("leaf", "an optimization promise"),
    ("malloc", "an optimization promise"),
    (
        "may_alias",
        "bcc's optimizer has no type-based alias analysis",
    ),
    ("maybe_unused", "silences -Wunused (`unused.rs`)"),
    ("no_icf", "bcc folds no identical functions"),
    (
        "no_profile_instrument_function",
        "bcc has no -fprofile-generate",
    ),
    ("no_reorder", "bcc emits top-level entities in order"),
    ("no_sanitize_coverage", "bcc has no -fsanitize-coverage"),
    ("no_split_stack", "bcc has no -fsplit-stack"),
    ("no_stack_limit", "bcc has no -fstack-limit"),
    ("noclone", "bcc clones no functions"),
    (
        "nodiscard",
        "-Wunused-result for a discarded call (`attributes/discard.rs`)",
    ),
    ("noplt", "a call-sequence hint; the PLT call stays correct"),
    (
        "noreturn",
        "a `noreturn` function (`attributes.rs`, `emission/noreturn.rs`)",
    ),
    ("nothrow", "C has no exceptions bcc unwinds"),
    ("optimize", "an optimization-level hint"),
    (
        "pure",
        "kept for Clang's purity rules (`attributes/entities.rs`); a promise",
    ),
    (
        "strict_flex_array",
        "the member's -fstrict-flex-arrays level (`object_sizes/subobjects.rs`)",
    ),
    (
        "tls_model",
        "the general model bcc uses is correct for every model",
    ),
    (
        "unavailable",
        "an error at each use (`attributes/availability.rs`)",
    ),
    ("uninitialized", "bcc has no -ftrivial-auto-var-init"),
    ("unused", "silences -Wunused (`unused.rs`)"),
    ("warn_unused", "only C++ types differ"),
];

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
    use std::fmt::Write as _;

    use super::{
        super::{
            AttributeSyntax,
            Rule,
            gcc_attribute_version,
            rule,
        },
        ACCEPTED,
        GCC,
        UNIMPLEMENTED,
    };
    use crate::{
        configuration::{
            CompilerConfiguration,
            CompilerIdentity,
        },
        target::Target,
    };

    /// The names GCC 14.2 knows on x86-64 Linux whose meaning bcc refuses,
    /// drops with a warning, or does not know at all; with
    /// [`UNIMPLEMENTED`] they are what GCC's identity answers 0 for, which
    /// `language-standards.md` lists.
    const REFUSED_OR_UNKNOWN: &[&str] = &[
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

    fn gcc(target: Target) -> CompilerConfiguration {
        CompilerConfiguration::default()
            .with_compiler_identity(CompilerIdentity::Gcc)
            .with_target(target)
    }

    /// Under GCC's identity every query answers as GCC 14.2 does, in both
    /// the GNU and the `gnu::` spelling, except that each name bcc does not
    /// implement, and only those, answers 0.
    #[test]
    fn gcc_answers_follow_gcc_14_for_implemented_attributes() {
        assert!(GCC.windows(2).all(|pair| pair[0].0 < pair[1].0), "sorted");
        let configuration = gcc(Target::LinuxGnu);
        for &(name, version, scoped, standard) in GCC {
            let excluded = REFUSED_OR_UNKNOWN.contains(&name)
                || UNIMPLEMENTED.iter().any(|(entry, _)| *entry == name);
            let expected = |answer: u64| if excluded { 0 } else { answer };
            assert_eq!(
                gcc_attribute_version(None, name, false, configuration),
                expected(version),
                "{name}"
            );
            assert_eq!(
                gcc_attribute_version(Some("gnu"), name, false, configuration),
                expected(u64::from(scoped)),
                "gnu::{name}"
            );
            assert_eq!(
                gcc_attribute_version(None, name, true, configuration),
                expected(standard),
                "__has_c_attribute({name})"
            );
            assert_eq!(
                gcc_attribute_version(Some("clang"), name, false, configuration),
                0
            );
            // A name answered nonzero in a spelling has a rule there, so
            // the attribute is not ignored as unknown when written so.
            // The standard attributes GCC also answers `__has_attribute`
            // for (202311) are the C23 spelling's.
            if !excluded && version == 1 && !matches!(name, "hardbool" | "scalar_storage_order") {
                assert!(
                    rule(AttributeSyntax::Gnu, None, name, configuration).is_some(),
                    "{name}"
                );
            }
            if !excluded && scoped && !matches!(name, "hardbool" | "scalar_storage_order") {
                assert!(
                    rule(AttributeSyntax::Standard, Some("gnu"), name, configuration).is_some(),
                    "gnu::{name}"
                );
            }
        }
        for name in REFUSED_OR_UNKNOWN {
            assert!(GCC.iter().any(|entry| entry.0 == *name), "{name}");
        }
        for (name, _) in UNIMPLEMENTED {
            assert!(
                GCC.iter()
                    .chain(super::WINDOWS)
                    .any(|entry| entry.0 == *name),
                "{name}"
            );
        }
    }

    /// Attributes GCC does not know answer 0 under its identity, also
    /// those bcc implements for Clang (`overloadable`), and the standard
    /// attributes GCC 14 lacks; the Windows names and conventions follow
    /// the target.
    #[test]
    fn gcc_answers_depend_on_gcc_and_the_target() {
        let linux = gcc(Target::LinuxGnu);
        for name in [
            "overloadable",
            "unsequenced",
            "reproducible",
            "unknown_name",
        ] {
            assert_eq!(gcc_attribute_version(None, name, true, linux), 0);
            assert_eq!(gcc_attribute_version(None, name, false, linux), 0);
        }
        assert_eq!(
            gcc_attribute_version(None, "nodiscard", false, linux),
            202_311
        );
        assert_eq!(
            gcc_attribute_version(Some("gnu"), "nodiscard", true, linux),
            0
        );
        assert_eq!(gcc_attribute_version(None, "hardbool", false, linux), 1);
        assert_eq!(
            gcc_attribute_version(Some("gnu"), "unavailable", true, linux),
            1
        );
        assert_eq!(gcc_attribute_version(None, "retain", false, linux), 0);
        for (target, windows) in [
            (Target::LinuxGnu, false),
            (Target::WindowsGnu, true),
            (Target::WindowsMsvc, true),
        ] {
            let configuration = gcc(target);
            let answer = u64::from(windows);
            assert_eq!(
                gcc_attribute_version(None, "dllimport", false, configuration),
                answer
            );
            assert_eq!(
                gcc_attribute_version(None, "ms_abi", false, configuration),
                answer
            );
            assert_eq!(
                gcc_attribute_version(None, "sysv_abi", false, configuration),
                1 - answer
            );
            assert_eq!(
                gcc_attribute_version(None, "shared", false, configuration),
                0
            );
        }
    }

    /// What bcc does with each attribute GCC 14.2 answers nonzero for on
    /// x86-64 Linux, and its answer there under GCC's identity: the rule of
    /// its GNU spelling, or why it answers 0. `BLESS=1` rewrites it.
    #[test]
    #[expect(
        clippy::disallowed_types,
        clippy::disallowed_macros,
        clippy::disallowed_methods,
        reason = "The test builds the snapshot text it compares."
    )]
    fn gcc_attribute_status_matches_the_snapshot() {
        let configuration = gcc(Target::LinuxGnu);
        let mut table = String::from(
            "# name | GCC 14.2 __has_attribute | bcc | what bcc does (GNU spelling)\n",
        );
        for &(name, version, ..) in GCC {
            let answer = gcc_attribute_version(None, name, false, configuration);
            let accepted = ACCEPTED.iter().find(|(entry, _)| *entry == name);
            let what = match UNIMPLEMENTED.iter().find(|(entry, _)| *entry == name) {
                | Some((_, reason)) => format!("not implemented: {reason}"),
                | None => match rule(AttributeSyntax::Gnu, None, name, configuration) {
                    | Some(Rule::Accepted) if answer != 0 => {
                        let (_, reason) = accepted.unwrap_or_else(|| {
                            panic!("{name}: say why an accepted attribute is answered")
                        });
                        format!("accepted: {reason}")
                    },
                    | Some(rule) => format!("{rule:?}"),
                    | None if matches!(name, "hardbool" | "scalar_storage_order") =>
                        "type construction under GCC's identity".to_owned(),
                    | None => "unknown to bcc".to_owned(),
                },
            };
            writeln!(table, "{name} | {version} | {answer} | {what}").unwrap();
        }
        crate::test_support::assert_snapshot(
            "tests/fixtures/semantic/gcc-attribute-status.snap",
            &table,
        );
    }
}
