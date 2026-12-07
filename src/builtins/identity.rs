//! Which builtins a compiler identity's own compiler knows. Clang's own
//! builtins and GCC's own are availability rules of their descriptors
//! ([`super::Availability`]); TCC knows so few `__builtin_` names that it
//! keeps its list here instead, which a call and `__has_builtin` both
//! consult, so that a guarded call never falls through to an external
//! symbol.
//! GNU extension: GCC manual, "Other Built-in Functions Provided by GCC".
//! <https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html>

use crate::configuration::{
    CompilerConfiguration,
    CompilerIdentity,
};

/// Whether the configuration's compiler identity knows `spelling` as a
/// builtin: TCC only its own `__builtin_` names ([`tcc_builtin`]), any
/// other identity every name. Under TCC another `__builtin_` name outside a
/// system header is an ordinary identifier, which a call declares
/// implicitly and `__has_builtin` does not advertise.
/// C99: §7.1.3 paragraph 1, p. 166; PDF p. 178.
pub(crate) fn identity_knows(spelling: &str, configuration: CompilerConfiguration) -> bool {
    configuration.compiler_identity() != CompilerIdentity::Tcc
        || !spelling.starts_with("__builtin_")
        || tcc_builtin(spelling, configuration.target())
}

/// Whether TCC (`mob`) knows `spelling` as a builtin: the operators
/// its parser implements (`tcctok.h`), the macros and the prototypes its
/// `tccdefs.h` predefines (the library aliases, bound to the library names,
/// only off Windows), and the bit-counting family its runtime provides.
fn tcc_builtin(spelling: &str, target: crate::target::Target) -> bool {
    const OPERATORS: &[&str] = &[
        "expect",
        "constant_p",
        "frame_address",
        "return_address",
        "unreachable",
        "va_start",
        "va_arg",
        "va_copy",
        "va_end",
        "offsetof",
        "extract_return_addr",
        "types_compatible_p",
        "choose_expr",
    ];
    const LIBRARY: &[&str] = &[
        "memcpy", "memmove", "memset", "memcmp", "strlen", "strcpy", "strncpy", "strcmp",
        "strncmp", "strcat", "strncat", "strchr", "strrchr", "strdup", "malloc", "realloc",
        "calloc", "memalign", "free", "alloca", "abort",
    ];
    const BITS: &[&str] = &["ffs", "clz", "ctz", "clrsb", "popcount", "parity"];
    let Some(name) = spelling.strip_prefix("__builtin_") else {
        return false;
    };
    let windows = matches!(
        target,
        crate::target::Target::WindowsGnu | crate::target::Target::WindowsMsvc
    );
    OPERATORS.contains(&name)
        || (!windows && LIBRARY.contains(&name))
        || BITS.iter().any(|&bits| {
            name.strip_prefix(bits)
                .is_some_and(|suffix| matches!(suffix, "" | "l" | "ll"))
        })
}
