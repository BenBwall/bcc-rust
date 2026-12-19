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
//! The watched names are read from the headers' text, which follows one
//! layout: a function's name starts its line, followed by `(`; a `typedef`
//! takes one line; a macro is a `#define`.
//!
//! GNU extension: GCC manual, "x86 Built-in Functions" (the intrinsic
//! headers are the implementation's). C99: §6.10.2, pp. 149-150; PDF
//! pp. 161-162 (`#include`); §7.1.3p1, p. 166; PDF p. 178 (the headers'
//! names are reserved).

use std::path::Path;

use rustc_hash::FxBuildHasher;

use super::Expander;
use crate::{
    translation_phases::Context,
    util::{
        bump::ArenaSet,
        string_cache::StringCacheId,
    },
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
        if self.state.lazy_watch.is_none() {
            let mut watch = ArenaSet::with_hasher_in(FxBuildHasher, self.state.arena);
            for text in crate::headers::lazy_intrinsic_texts() {
                declared_names(text, |name| _ = watch.insert(name));
            }
            self.state.lazy_watch = Some(watch);
        }
        true
    }

    /// Notes that the name `id` was looked up as a macro, or named by a
    /// directive: a name the left-out headers declare restarts the
    /// compilation with them.
    #[inline]
    pub(super) fn note_lazy_name(&mut self, id: StringCacheId) {
        if self.state.lazy_watch.is_some() {
            self.note_watched_name(id);
        }
    }

    #[inline(never)]
    fn note_watched_name(&mut self, id: StringCacheId) {
        let name = self.context.string_cache.at(id);
        if name.starts_with('_')
            && self
                .state
                .lazy_watch
                .as_ref()
                .is_some_and(|watch| watch.contains(name))
        {
            self.context.intrinsic_headers = IntrinsicHeaders::Restart;
            self.state.lazy_watch = None;
        }
    }
}

/// Calls `add` with each name the header text `text` declares at file scope:
/// the macros of its `#define` lines, the name each one-line `typedef`
/// declares (with an enumeration's constants), and each function whose name
/// begins a line, followed by `(`.
pub(crate) fn declared_names(text: &'static str, mut add: impl FnMut(&'static str)) {
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('#') {
            if let Some(rest) = rest.trim_start().strip_prefix("define") {
                let name = identifier_at(rest.trim_start());
                if !name.is_empty() {
                    add(name);
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("typedef ") {
            let declarator = rest
                .split("__attribute__")
                .next()
                .unwrap_or(rest)
                .split(';')
                .next()
                .unwrap_or(rest);
            // An enumeration's constants.
            if let Some((_, body)) = declarator.split_once('{') {
                let body = body.split('}').next().unwrap_or(body);
                for constant in body.split(',') {
                    let name = identifier_at(constant.trim());
                    if !name.is_empty() {
                        add(name);
                    }
                }
            }
            if let Some(name) = declarator
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .rfind(|word| !word.is_empty())
            {
                add(name);
            }
        } else if line.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            let name = identifier_at(line);
            if line[name.len()..].starts_with('(') && name != "__attribute__" {
                add(name);
            }
        }
    }
}

/// The identifier `text` starts with, possibly empty.
fn identifier_at(text: &str) -> &str {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::declared_names;

    #[test]
    fn declared_names_follow_the_header_layout() {
        let text = "#define _mm512_shuffle_epi32(A, I) \\\n  (x)\n#  define __FOO 1\ntypedef \
                    float __m512 __attribute__((__vector_size__(64)));\ntypedef unsigned short \
                    __mmask16;\ntypedef enum { _MM_A, _MM_B = 1 } _MM_E;\nstatic __inline__ \
                    __m512i __DEFAULT_FN_ATTRS512\n_mm512_add_epi32(__m512i __a, __m512i __b) {\n  \
                    return f(__a);\n}\n__attribute__((x)) int y;\n  indented(1);\n";
        let mut names = Vec::new();
        declared_names(Box::leak(text.to_owned().into_boxed_str()), |name| {
            names.push(name)
        });
        assert_eq!(
            names,
            [
                "_mm512_shuffle_epi32",
                "__FOO",
                "__m512",
                "__mmask16",
                "_MM_A",
                "_MM_B",
                "_MM_E",
                "_mm512_add_epi32"
            ]
        );
    }
}
