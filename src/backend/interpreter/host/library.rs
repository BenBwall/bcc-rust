//! The C signatures of the library functions the host provides beyond the
//! builtin catalog (`crate::builtins::external_signature`), so that a call
//! through an incompatible declaration traps before the function runs, as
//! the catalog's functions do.
//!
//! C99: §6.5.2.2 paragraph 9, p. 72; PDF p. 84; the signatures are those of
//! §7.4, §7.19, §7.20 and §7.21, and POSIX's `<fcntl.h>`, `<unistd.h>` and
//! `<sys/stat.h>` as glibc declares them on x86-64; `__ctype_b_loc` and the
//! `__isoc99_`, `__*_chk` and `__*_2` names are glibc's, `__acrt_iob_func`
//! the Universal CRT's.

use super::{
    HostCall,
    Type,
    UbKind,
};
use crate::backend::interpreter::trap::Fault;

/// A parameter or result type, projected per target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum P {
    Void,
    /// `int` or `unsigned int`.
    Int,
    /// `long` or `unsigned long`: the target's width.
    Long,
    /// `long long`, `size_t` and the like: 64 bits on every target.
    Wide64,
    Ptr,
    /// `wchar_t`: 32 bits on GNU/Linux, 16 on Windows.
    WChar,
    Float,
    Double,
    /// `long double`: the target's representation.
    LongDouble,
    /// `_Float128`.
    Quad,
    /// `unsigned char` or `bool`.
    Char,
    /// `unsigned short`.
    Short,
}

/// A function's result, fixed parameters and whether it is variadic.
#[derive(Clone, Copy, Debug)]
pub(super) struct Signature {
    result:     P,
    parameters: &'static [P],
    variadic:   bool,
}

const fn fixed(result: P, parameters: &'static [P]) -> Signature {
    Signature {
        result,
        parameters,
        variadic: false,
    }
}

const fn variadic(result: P, parameters: &'static [P]) -> Signature {
    Signature {
        result,
        parameters,
        variadic: true,
    }
}

/// The signature of a host library function outside the builtin catalog.
#[expect(
    clippy::match_same_arms,
    reason = "Functions are grouped by family, not by signature."
)]
pub(super) fn signature(name: &str) -> Option<Signature> {
    use P::{
        Double,
        Float,
        Int,
        Long,
        LongDouble,
        Ptr,
        Quad,
        Void,
        WChar,
        Wide64,
    };
    if let Some((_, suffix, returns)) = super::bits::parse(name) {
        const PARAMETERS: [&[P]; 5] = [&[P::Char], &[P::Short], &[Int], &[Long], &[Wide64]];
        let parameters = PARAMETERS[suffix];
        return Some(fixed(
            match returns {
                | super::bits::Returns::Count => Int,
                | super::bits::Returns::Bool => P::Char,
                | super::bits::Returns::Value => parameters[0],
            },
            parameters,
        ));
    }
    Some(match name {
        | "fopen" => fixed(Ptr, &[Ptr, Ptr]),
        | "freopen" => fixed(Ptr, &[Ptr, Ptr, Ptr]),
        | "fclose" | "fflush" | "fgetc" | "getc" | "feof" | "ferror" | "remove" =>
            fixed(Int, &[Ptr]),
        | "fputc" | "putc" | "ungetc" => fixed(Int, &[Int, Ptr]),
        | "fputs" => fixed(Int, &[Ptr, Ptr]),
        | "fwrite" | "fread" => fixed(Wide64, &[Ptr, Wide64, Wide64, Ptr]),
        | "getchar" => fixed(Int, &[]),
        | "fgets" => fixed(Ptr, &[Ptr, Int, Ptr]),
        | "clearerr" | "rewind" => fixed(Void, &[Ptr]),
        | "fseek" => fixed(Int, &[Ptr, Long, Int]),
        | "ftell" => fixed(Long, &[Ptr]),
        | "tmpnam" => fixed(Ptr, &[Ptr]),
        | "fprintf" | "sscanf" | "fscanf" | "__isoc99_sscanf" | "__isoc99_fscanf"
        | "__isoc23_sscanf" | "__isoc23_fscanf" => variadic(Int, &[Ptr, Ptr]),
        | "scanf" | "__isoc99_scanf" | "__isoc23_scanf" => variadic(Int, &[Ptr]),
        | "vfprintf" | "vsprintf" => fixed(Int, &[Ptr, Ptr, Ptr]),
        | "vprintf" => fixed(Int, &[Ptr, Ptr]),
        | "vsnprintf" => fixed(Int, &[Ptr, Wide64, Ptr, Ptr]),
        | "__printf_chk" => variadic(Int, &[Int, Ptr]),
        | "__fprintf_chk" => variadic(Int, &[Ptr, Int, Ptr]),
        | "__vfprintf_chk" => fixed(Int, &[Ptr, Int, Ptr, Ptr]),
        | "__acrt_iob_func" => fixed(Ptr, &[Int]),
        | "strcat" | "strstr" | "strpbrk" | "stpcpy" | "strtok" => fixed(Ptr, &[Ptr, Ptr]),
        | "strncat" => fixed(Ptr, &[Ptr, Ptr, Wide64]),
        | "strndup" => fixed(Ptr, &[Ptr, Wide64]),
        | "strnlen" => fixed(Wide64, &[Ptr, Wide64]),
        // libatomic's query, which lowering calls for a size it cannot
        // decide (GCC manual, "`__atomic` Builtins").
        | "__atomic_is_lock_free" => fixed(P::Char, &[Wide64, Ptr]),
        | "strspn" | "strcspn" => fixed(Wide64, &[Ptr, Ptr]),
        | "strdup" => fixed(Ptr, &[Ptr]),
        | "memrchr" => fixed(Ptr, &[Ptr, Int, Wide64]),
        | "atoi" => fixed(Int, &[Ptr]),
        | "atol" => fixed(Long, &[Ptr]),
        | "atoll" => fixed(Wide64, &[Ptr]),
        | "strtol" | "strtoul" | "__isoc23_strtol" | "__isoc23_strtoul" =>
            fixed(Long, &[Ptr, Ptr, Int]),
        | "strtoll" | "strtoull" | "__isoc23_strtoll" | "__isoc23_strtoull" =>
            fixed(Wide64, &[Ptr, Ptr, Int]),
        | "isalnum" | "isalpha" | "isblank" | "iscntrl" | "isdigit" | "isgraph" | "islower"
        | "ispunct" | "isspace" | "isupper" | "isxdigit" | "tolower" | "toupper" =>
            fixed(Int, &[Int]),
        | "__ctype_b_loc" | "__ctype_tolower_loc" | "__ctype_toupper_loc" => fixed(Ptr, &[]),
        | "wcslen" => fixed(Wide64, &[Ptr]),
        | "wcscpy" | "wcscat" => fixed(Ptr, &[Ptr, Ptr]),
        | "wcsncpy" | "wmemcpy" | "wmemmove" => fixed(Ptr, &[Ptr, Ptr, Wide64]),
        | "wcscmp" => fixed(Int, &[Ptr, Ptr]),
        | "wcsncmp" | "wmemcmp" => fixed(Int, &[Ptr, Ptr, Wide64]),
        | "wcschr" | "wcsrchr" => fixed(Ptr, &[Ptr, WChar]),
        | "wmemset" | "wmemchr" => fixed(Ptr, &[Ptr, WChar, Wide64]),
        | "strtod" => fixed(Double, &[Ptr, Ptr]),
        | "strtof" => fixed(Float, &[Ptr, Ptr]),
        | "strtold" => fixed(LongDouble, &[Ptr, Ptr]),
        | "atof" => fixed(Double, &[Ptr]),
        | "realloc" => fixed(Ptr, &[Ptr, Wide64]),
        | "posix_memalign" => fixed(Int, &[Ptr, Wide64, Wide64]),
        | "__errno_location" => fixed(Ptr, &[]),
        | "strerror" => fixed(Ptr, &[Int]),
        | "strerror_r" => fixed(Ptr, &[Int, Ptr, Wide64]),
        | "__xpg_strerror_r" => fixed(Int, &[Int, Ptr, Wide64]),
        | "perror" => fixed(Void, &[Ptr]),
        | "atexit" | "at_quick_exit" => fixed(Int, &[Ptr]),
        | "on_exit" => fixed(Int, &[Ptr, Ptr]),
        | "quick_exit" | "_Exit" | "_exit" => fixed(Void, &[Int]),
        | "setvbuf" => fixed(Int, &[Ptr, Ptr, Int, Wide64]),
        | "setbuf" => fixed(Void, &[Ptr, Ptr]),
        | "setbuffer" => fixed(Void, &[Ptr, Ptr, Wide64]),
        | "setlinebuf" => fixed(Void, &[Ptr]),
        | "setlocale" => fixed(Ptr, &[Int, Ptr]),
        | "__ctype_get_mb_cur_max" => fixed(Wide64, &[]),
        // `wint_t` is `wchar_t`'s width on every target.
        | "fwide" => fixed(Int, &[Ptr, Int]),
        | "fputwc" | "putwc" | "ungetwc" => fixed(WChar, &[WChar, Ptr]),
        | "putwchar" => fixed(WChar, &[WChar]),
        | "fputws" => fixed(Int, &[Ptr, Ptr]),
        | "fgetwc" | "getwc" => fixed(WChar, &[Ptr]),
        | "getwchar" => fixed(WChar, &[]),
        | "fgetws" => fixed(Ptr, &[Ptr, Int, Ptr]),
        | "wprintf" | "wscanf" | "__isoc99_wscanf" | "__isoc23_wscanf" => variadic(Int, &[Ptr]),
        | "fwprintf" | "fwscanf" | "swscanf" | "__isoc99_fwscanf" | "__isoc99_swscanf"
        | "__isoc23_fwscanf" | "__isoc23_swscanf" => variadic(Int, &[Ptr, Ptr]),
        | "vwprintf" => fixed(Int, &[Ptr, Ptr]),
        | "vfwprintf" => fixed(Int, &[Ptr, Ptr, Ptr]),
        | "swprintf" => variadic(Int, &[Ptr, Wide64, Ptr]),
        | "vswprintf" => fixed(Int, &[Ptr, Wide64, Ptr, Ptr]),
        | "qsort" => fixed(Void, &[Ptr, Wide64, Wide64, Ptr]),
        | "signal" => fixed(Ptr, &[Int, Ptr]),
        | "raise" => fixed(Int, &[Int]),
        | "strtof128" => fixed(Quad, &[Ptr, Ptr]),
        | "strfromf128" => fixed(Int, &[Ptr, Wide64, Ptr, Quad]),
        | "fabsf128" | "sqrtf128" | "ceilf128" | "floorf128" | "truncf128" | "roundf128"
        | "rintf128" | "nearbyintf128" => fixed(Quad, &[Quad]),
        | "copysignf128" | "fmodf128" | "fmaxf128" | "fminf128" | "fdimf128" =>
            fixed(Quad, &[Quad, Quad]),
        | "ldexpf128" | "scalbnf128" => fixed(Quad, &[Quad, Int]),
        | "frexpf128" => fixed(Quad, &[Quad, Ptr]),
        | "nanf128" => fixed(Quad, &[Ptr]),
        | "bsearch" => fixed(Ptr, &[Ptr, Ptr, Wide64, Wide64, Ptr]),
        | "lgamma_r" => fixed(Double, &[Double, Ptr]),
        | "lgammaf_r" => fixed(Float, &[Float, Ptr]),
        | "lgammal_r" => fixed(LongDouble, &[LongDouble, Ptr]),
        | "gamma" => fixed(Double, &[Double]),
        | "gammaf" => fixed(Float, &[Float]),
        | "gammal" => fixed(LongDouble, &[LongDouble]),
        | "fileno" => fixed(Int, &[Ptr]),
        | "fdopen" => fixed(Ptr, &[Int, Ptr]),
        // `mode_t` is `unsigned int`; `ssize_t` and `off_t` are `long`.
        | "open" | "open64" => variadic(Int, &[Ptr, Int]),
        | "__open_2" | "__open64_2" | "creat" | "creat64" => fixed(Int, &[Ptr, Int]),
        | "openat" | "openat64" => variadic(Int, &[Int, Ptr, Int]),
        | "__openat_2" | "__openat64_2" => fixed(Int, &[Int, Ptr, Int]),
        | "close" | "dup" | "isatty" => fixed(Int, &[Int]),
        | "dup2" => fixed(Int, &[Int, Int]),
        | "dup3" => fixed(Int, &[Int, Int, Int]),
        | "read" | "write" => fixed(Long, &[Int, Ptr, Wide64]),
        | "__read_chk" => fixed(Long, &[Int, Ptr, Wide64, Wide64]),
        | "lseek" | "lseek64" => fixed(Long, &[Int, Long, Int]),
        | "pipe" | "unlink" => fixed(Int, &[Ptr]),
        | "fstat" | "fstat64" => fixed(Int, &[Int, Ptr]),
        | "stat" | "stat64" | "lstat" | "lstat64" => fixed(Int, &[Ptr, Ptr]),
        | "__fxstat" | "__fxstat64" => fixed(Int, &[Int, Int, Ptr]),
        | "__xstat" | "__xstat64" | "__lxstat" | "__lxstat64" => fixed(Int, &[Int, Ptr, Ptr]),
        | "fstatat" | "fstatat64" => fixed(Int, &[Int, Ptr, Ptr, Int]),
        | "__fxstatat" | "__fxstatat64" => fixed(Int, &[Int, Int, Ptr, Ptr, Int]),
        | _ => return None,
    })
}

/// Rejects a call whose operand types do not match `signature`, after
/// default argument promotions, before the function performs any effects.
pub(super) fn check(
    call: HostCall<'_>,
    signature: Signature,
    long_width: u32,
    long_double: Type,
    windows: bool,
) -> Result<(), Fault> {
    #[expect(
        clippy::match_same_arms,
        reason = "Each pattern projects separately; equal widths are a coincidence."
    )]
    let project = |pattern: P| -> Option<Type> {
        Some(match pattern {
            | P::Void => return None,
            | P::Int => Type::I32,
            | P::Long if long_width == 32 => Type::I32,
            | P::Long | P::Wide64 => Type::I64,
            | P::Ptr => Type::Ptr,
            | P::WChar if windows => Type::I16,
            | P::WChar => Type::I32,
            | P::Float => Type::F32,
            | P::Double => Type::F64,
            | P::LongDouble => long_double,
            | P::Quad => Type::F128,
            | P::Char => Type::I8,
            | P::Short => Type::I16,
        })
    };
    let fixed = signature.parameters.len();
    if call.result != project(signature.result)
        || call.arg_types.len() < fixed
        || (!signature.variadic && call.arg_types.len() != fixed)
        || call
            .arg_types
            .iter()
            .zip(signature.parameters)
            .any(|(&actual, &expected)| Some(actual) != project(expected))
    {
        return Err(UbKind::SignatureMismatch.into());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn every_added_host_function_has_a_signature() {
    for &name in super::stdio::FUNCTIONS
        .iter()
        .chain(super::stdio::WIDE_FUNCTIONS)
        .chain(super::posix::FUNCTIONS)
        .chain(super::errno::FUNCTIONS)
        .chain(super::locale::FUNCTIONS)
        .chain(&crate::backend::interpreter::exit::FUNCTIONS)
        .chain(super::strings::FUNCTIONS)
        .chain(super::quad::FUNCTIONS)
        .chain(&crate::backend::interpreter::callbacks::FUNCTIONS)
        .chain(super::signals::FUNCTIONS)
        .chain(&["raise"])
        .chain(&[
            "sscanf",
            "fscanf",
            "scanf",
            "__isoc99_sscanf",
            "__isoc99_fscanf",
            "__isoc99_scanf",
            "__isoc23_sscanf",
            "__isoc23_fscanf",
            "__isoc23_scanf",
        ])
    {
        assert!(
            signature(name).is_some() || crate::builtins::external_signature(name).is_some(),
            "{name}"
        );
    }
}

#[cfg(test)]
#[test]
#[expect(
    clippy::disallowed_macros,
    reason = "The test spells each function's name."
)]
fn every_stdbit_function_has_a_signature() {
    for operation in super::bits::OPERATIONS {
        for suffix in super::bits::SUFFIXES {
            let name = format!("stdc_{operation}_{suffix}");
            assert!(signature(&name).is_some(), "{name}");
        }
    }
}
