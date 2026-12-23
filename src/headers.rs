//! Resource header lookup maps a requested filename to embedded C header
//! text. When resource headers are enabled,
//! [`Context::set_header_search`](crate::translation_phases::Context::set_header_search)
//! places the built-in directory after the system directories and before the
//! C library's directories and the `-idirafter` ones, so ordinary include
//! handling finds these headers and a resource header such as `<limits.h>` can
//! `#include_next` the library's header of the same name.
//!
//! The WebAssembly WASI target also gets bcc's bundled C library headers,
//! embedded in a second directory, [`WASI_DIRECTORY`], which takes the C
//! library's place in the search; their implementation is the WebAssembly
//! back end's runtime (`backend/wasm/runtime.rs`).
//!
//! Read [`text`], [`HeaderSearch`], and [`DIRECTORY`].
//!
//! Files by role:
//! - Search configuration: `headers/search.rs`.
//! - Embedded resource text: the C headers under `headers/`; the WASI C
//!   library's under `headers/wasi/`.
//!
//! C99: §4 paragraph 6, p. 7; PDF p. 19. Implementation-defined include
//! lookup: §6.10.2 paragraphs 2-3, pp. 149-150; PDF pp. 161-162.

// Header search
mod search;

use std::path::Path;

pub(crate) use search::{
    DIRECTORY,
    HeaderSearch,
    WASI_DIRECTORY,
};

/// Whether `directory` is one of the embedded header directories.
pub(crate) fn is_embedded(directory: &Path) -> bool {
    directory == Path::new(DIRECTORY) || directory == Path::new(WASI_DIRECTORY)
}

/// The text of the header `name` in the embedded `directory`, if it has
/// one.
pub(crate) fn embedded(directory: &Path, name: &Path) -> Option<&'static str> {
    if directory == Path::new(DIRECTORY) {
        text(name)
    } else if directory == Path::new(WASI_DIRECTORY) {
        wasi_text(name)
    } else {
        None
    }
}

/// Whether the embedded `directory` holds the header `name` for a
/// compilation as `identity`: every embedded header, except that the
/// resource directory has no `<stdbit.h>` for the Clang identities, as
/// Clang ships none, so their lookup finds only a C library's (bcc's WASI
/// C library has one), and no `<stdckdint.h>` or `<cet.h>` for MSVC or TCC
/// 0.9.27, which ship neither, where GCC 14 and Clang ship both.
pub(crate) fn provides(
    directory: &Path,
    name: &Path,
    identity: crate::configuration::CompilerIdentity,
) -> bool {
    use crate::configuration::CompilerIdentity;
    let resource = directory == Path::new(DIRECTORY);
    embedded(directory, name).is_some()
        && !(resource
            && name == Path::new("stdbit.h")
            && matches!(
                identity,
                CompilerIdentity::Clang | CompilerIdentity::ClangCl
            ))
        && !(resource
            && (name == Path::new("stdckdint.h") || name == Path::new("cet.h"))
            && matches!(identity, CompilerIdentity::Msvc | CompilerIdentity::Tcc))
}

/// The text of an embedded header's path, `DIRECTORY/name` or
/// `WASI_DIRECTORY/name`.
pub(crate) fn embedded_path(path: &Path) -> Option<&'static str> {
    if let Ok(name) = path.strip_prefix(DIRECTORY) {
        text(name)
    } else if let Ok(name) = path.strip_prefix(WASI_DIRECTORY) {
        wasi_text(name)
    } else {
        None
    }
}

/// The bundled C library headers of the WASI target. Each names its own
/// implementation in the WebAssembly back end's runtime.
/// C99: §7.1.2, pp. 165-166; PDF pp. 177-178 (standard headers).
pub(crate) fn wasi_text(name: &Path) -> Option<&'static str> {
    Some(match name.to_str()? {
        | "assert.h" => include_str!("headers/wasi/assert.h"),
        | "ctype.h" => include_str!("headers/wasi/ctype.h"),
        | "errno.h" => include_str!("headers/wasi/errno.h"),
        | "fenv.h" => include_str!("headers/wasi/fenv.h"),
        | "inttypes.h" => include_str!("headers/wasi/inttypes.h"),
        | "math.h" => include_str!("headers/wasi/math.h"),
        | "setjmp.h" => include_str!("headers/wasi/setjmp.h"),
        // The resource header, which is also the C library's here.
        | "stdbit.h" => include_str!("headers/stdbit.h"),
        | "stdio.h" => include_str!("headers/wasi/stdio.h"),
        | "stdlib.h" => include_str!("headers/wasi/stdlib.h"),
        | "string.h" => include_str!("headers/wasi/string.h"),
        | "strings.h" => include_str!("headers/wasi/strings.h"),
        | "time.h" => include_str!("headers/wasi/time.h"),
        | "unistd.h" => include_str!("headers/wasi/unistd.h"),
        | _ => return None,
    })
}

/// Header names are exact, independent of host filesystem case folding.
pub(crate) fn text(name: &Path) -> Option<&'static str> {
    Some(match name.to_str()? {
        | "float.h" => include_str!("headers/float.h"),
        | "iso646.h" => include_str!("headers/iso646.h"),
        | "limits.h" => include_str!("headers/limits.h"),
        | "mm_malloc.h" => include_str!("headers/mm_malloc.h"),
        | "stdarg.h" => include_str!("headers/stdarg.h"),
        | "stdbool.h" => include_str!("headers/stdbool.h"),
        | "stddef.h" => include_str!("headers/stddef.h"),
        | "stdint.h" => include_str!("headers/stdint.h"),
        | "stdalign.h" => include_str!("headers/stdalign.h"),
        | "stdnoreturn.h" => include_str!("headers/stdnoreturn.h"),
        | "stdatomic.h" => include_str!("headers/stdatomic.h"),
        | "stdbit.h" => include_str!("headers/stdbit.h"),
        | "stdckdint.h" => include_str!("headers/stdckdint.h"),
        | "tgmath.h" => include_str!("headers/tgmath.h"),
        // Control-flow Enforcement's `_CET_ENDBR` and property note for
        // assembly sources; empty for C (Clang's `cet.h`, which GCC also
        // ships; Autoconf projects such as libsodium check for it).
        | "cet.h" => include_str!("headers/cet.h"),
        // The unwinder's interface (`_Unwind_ForcedUnwind` and the rest),
        // which `-fexceptions` programs read (LSB Core, "Data Definitions
        // for libgcc_s").
        | "unwind.h" => include_str!("headers/unwind.h"),
        | "mmintrin.h" => include_str!("headers/mmintrin.h"),
        | "xmmintrin.h" => include_str!("headers/xmmintrin.h"),
        | "emmintrin.h" => include_str!("headers/emmintrin.h"),
        | "pmmintrin.h" => include_str!("headers/pmmintrin.h"),
        | "tmmintrin.h" => include_str!("headers/tmmintrin.h"),
        | "smmintrin.h" => include_str!("headers/smmintrin.h"),
        | "nmmintrin.h" => include_str!("headers/nmmintrin.h"),
        | "wmmintrin.h" => include_str!("headers/wmmintrin.h"),
        | "mm3dnow.h" => include_str!("headers/mm3dnow.h"),
        | "avxintrin.h" => include_str!("headers/avxintrin.h"),
        | "avx2intrin.h" => include_str!("headers/avx2intrin.h"),
        | "popcntintrin.h" => include_str!("headers/popcntintrin.h"),
        | "crc32intrin.h" => include_str!("headers/crc32intrin.h"),
        | "bmiintrin.h" => include_str!("headers/bmiintrin.h"),
        | "bmi2intrin.h" => include_str!("headers/bmi2intrin.h"),
        | "lzcntintrin.h" => include_str!("headers/lzcntintrin.h"),
        | "cpuid.h" => include_str!("headers/cpuid.h"),
        | "immintrin.h" => include_str!("headers/immintrin.h"),
        | "x86intrin.h" => include_str!("headers/x86intrin.h"),
        | "x86gprintrin.h" => include_str!("headers/x86gprintrin.h"),
        | "xsaveintrin.h" => include_str!("headers/xsaveintrin.h"),
        | "__bcc_gprintrin.h" => include_str!("headers/__bcc_gprintrin.h"),
        | "rdseedintrin.h" => include_str!("headers/rdseedintrin.h"),
        | "adxintrin.h" => include_str!("headers/adxintrin.h"),
        | "ia32intrin.h" => include_str!("headers/ia32intrin.h"),
        | "fmaintrin.h" => include_str!("headers/fmaintrin.h"),
        | "f16cintrin.h" => include_str!("headers/f16cintrin.h"),
        | "shaintrin.h" => include_str!("headers/shaintrin.h"),
        | "fxsrintrin.h" => include_str!("headers/fxsrintrin.h"),
        | "xsaveoptintrin.h" => include_str!("headers/xsaveoptintrin.h"),
        | "xsavecintrin.h" => include_str!("headers/xsavecintrin.h"),
        | "xsavesintrin.h" => include_str!("headers/xsavesintrin.h"),
        | "clflushoptintrin.h" => include_str!("headers/clflushoptintrin.h"),
        | "clwbintrin.h" => include_str!("headers/clwbintrin.h"),
        | "uintrintrin.h" => include_str!("headers/uintrintrin.h"),
        | "__wmmintrin_aes.h" => include_str!("headers/__wmmintrin_aes.h"),
        | "__wmmintrin_pclmul.h" => include_str!("headers/__wmmintrin_pclmul.h"),
        | "prfchwintrin.h" => include_str!("headers/prfchwintrin.h"),
        | "intrin.h" => include_str!("headers/intrin.h"),
        | "intrin0.h" => include_str!("headers/intrin0.h"),
        | "adcintrin.h" => include_str!("headers/adcintrin.h"),
        | "__bcc_msvc_intrinsics.h" => include_str!("headers/__bcc_msvc_intrinsics.h"),
        | "__bcc_avx512.h" => include_str!("headers/__bcc_avx512.h"),
        | "avx512fintrin.h" => include_str!("headers/avx512fintrin.h"),
        | "avx512bwintrin.h" => include_str!("headers/avx512bwintrin.h"),
        | "avx512vlintrin.h" => include_str!("headers/avx512vlintrin.h"),
        | "avx512vnniintrin.h" => include_str!("headers/avx512vnniintrin.h"),
        | "avx512vpopcntdqintrin.h" => include_str!("headers/avx512vpopcntdqintrin.h"),
        | "vpclmulqdqintrin.h" => include_str!("headers/vpclmulqdqintrin.h"),
        | "vaesintrin.h" => include_str!("headers/vaesintrin.h"),
        | "avx512cdintrin.h" => include_str!("headers/avx512cdintrin.h"),
        | "avx512bitalgintrin.h" => include_str!("headers/avx512bitalgintrin.h"),
        | "avx512vbmiintrin.h" => include_str!("headers/avx512vbmiintrin.h"),
        | "avx512ifmaintrin.h" => include_str!("headers/avx512ifmaintrin.h"),
        | "gfniintrin.h" => include_str!("headers/gfniintrin.h"),
        | "avx512vbmi2intrin.h" => include_str!("headers/avx512vbmi2intrin.h"),
        | "__bcc_avx512_more.h" => include_str!("headers/__bcc_avx512_more.h"),
        | "__bcc_avx512_more_helpers.h" => include_str!("headers/__bcc_avx512_more_helpers.h"),
        | "__bcc_avx512f_more.h" => include_str!("headers/__bcc_avx512f_more.h"),
        | "__bcc_avx512bw_more.h" => include_str!("headers/__bcc_avx512bw_more.h"),
        | "__bcc_avx512vl_more.h" => include_str!("headers/__bcc_avx512vl_more.h"),
        | "avx512dqintrin.h" => include_str!("headers/avx512dqintrin.h"),
        | "avx512vldqintrin.h" => include_str!("headers/avx512vldqintrin.h"),
        | _ => return None,
    })
}

/// The header `<immintrin.h>` ends with, which includes the AVX-512 family's
/// headers: a lazy pass of the command line leaves it out until the
/// translation unit names what they declare
/// (`translation_phases/preprocessing/lazy_headers.rs`).
pub(crate) const LAZY_INTRINSICS: &str = "__bcc_avx512.h";

/// The header [`LAZY_INTRINSICS`] includes the rarer AVX-512 intrinsics
/// through (AVX512DQ and phase 3 of `docs/design/avx512.md`), which a lazy
/// pass that has the others leaves out until the translation unit names
/// what they declare.
pub(crate) const LAZY_MORE_INTRINSICS: &str = "__bcc_avx512_more.h";

/// Whether `path` is the embedded `name`, one of [`LAZY_INTRINSICS`] and
/// [`LAZY_MORE_INTRINSICS`].
pub(crate) fn is_embedded_header(path: &Path, name: &str) -> bool {
    path.strip_prefix(DIRECTORY)
        .is_ok_and(|embedded| embedded == Path::new(name))
}
