//! The intrinsic headers bcc's `<immintrin.h>` loads only for a translation
//! unit that uses them: AVX-512 and its kin (`docs/design/avx512.md`).
//!
//! Clang's `<immintrin.h>` includes every family's header, since a
//! function's `target` attribute may enable a family after the `#include`,
//! and bcc's does too, but the AVX-512 headers are large: analysing their
//! functions would slow every program that includes `<immintrin.h>`. So
//! the command line preprocesses a translation unit lazily first
//! ([`IntrinsicHeaders::Lazy`]): `<immintrin.h>`'s last `#include`, of
//! [`crate::headers::LAZY_INTRINSICS`], is left out, and from there on the
//! preprocessor watches for a name those headers declare, in the text as
//! a macro name is looked up and in `defined`, `#ifdef`, `#ifndef`,
//! `#define` and `#undef`. None, and that pass is the compilation, with the
//! tokens, text and code of a program that never saw the headers. One, and
//! the preprocessor stops ([`IntrinsicHeaders::Restart`]); the command line
//! then compiles the translation unit again from the start
//! ([`IntrinsicHeaders::Eager`]), the include in place, as an unconditional
//! one would have been. Every other caller compiles eagerly.
//!
//! The watched names are `names.rs`, which `scripts/generate_avx512_headers.py`
//! writes with the headers: their functions, `typedef`s (an enumeration's
//! constants too) and macros.
//!
//! GNU extension: GCC manual, "x86 Built-in Functions" (the intrinsic
//! headers are the implementation's). C99: §6.10.2, pp. 149-150; PDF
//! pp. 161-162 (`#include`); §7.1.3p1, p. 166; PDF p. 178 (the headers'
//! names are reserved).

mod names;

use std::path::Path;

use super::Expander;
use crate::{
    translation_phases::Context,
    util::string_cache::StringCacheId,
};

/// Whether `<immintrin.h>` includes the lazily loaded intrinsic headers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum IntrinsicHeaders {
    /// Always, as an unconditional `#include`.
    #[default]
    Eager,
    /// Not yet: the preprocessor watches for a name they declare.
    Lazy,
    /// The translation unit named one; the lazy pass stopped and must be
    /// compiled again eagerly.
    Restart,
}

impl Context<'_> {
    /// Whether a lazy pass met a name of the headers it left out and stopped:
    /// the caller writes nothing, and the command line compiles the unit
    /// again with them.
    pub(crate) fn restarts_for_lazy_headers(&self) -> bool {
        self.intrinsic_headers == IntrinsicHeaders::Restart
    }
}

impl Expander<'_, '_, '_, '_> {
    /// Whether the `#include` of `path` is the lazily loaded headers' in a
    /// lazy pass: it is left out, and the names those headers declare are
    /// watched from here on.
    pub(super) fn leaves_out_lazy_header(&mut self, path: &Path) -> bool {
        if self.context.intrinsic_headers != IntrinsicHeaders::Lazy
            || !crate::headers::is_lazy_intrinsics(path)
        {
            return false;
        }
        self.state.lazy_watch = true;
        true
    }

    /// Notes that the name `id` was looked up as a macro, or named by a
    /// directive: a name the left-out headers declare restarts the
    /// compilation with them.
    #[inline]
    pub(super) fn note_lazy_name(&mut self, id: StringCacheId) {
        if self.state.lazy_watch {
            self.note_watched_name(id);
        }
    }

    #[inline(never)]
    fn note_watched_name(&mut self, id: StringCacheId) {
        let name = self.context.string_cache.at(id);
        if name.starts_with('_') && names::NAMES.binary_search(&name).is_ok() {
            self.context.intrinsic_headers = IntrinsicHeaders::Restart;
            self.state.lazy_watch = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::names::NAMES;

    /// The watched names are sorted, for the binary search, and are those
    /// of the lazy headers alone: an intrinsic of `<emmintrin.h>` restarts
    /// nothing.
    #[test]
    fn watched_names_are_the_lazy_headers_sorted() {
        assert!(NAMES.windows(2).all(|pair| pair[0] < pair[1]));
        for name in [
            "_mm512_add_epi32",
            "__m512i",
            "__mmask16",
            "_mm512_shuffle_epi32",
            "_MM_CMPINT_EQ",
            "_MM_PERM_DCBA",
        ] {
            assert!(NAMES.binary_search(&name).is_ok(), "{name}");
        }
        for name in ["_mm_add_epi32", "__m256i", "_mm256_add_epi32", "main"] {
            assert!(NAMES.binary_search(&name).is_err(), "{name}");
        }
    }
}
