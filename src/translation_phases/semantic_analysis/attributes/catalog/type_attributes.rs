//! The attributes bundled Clang (LLVM 23.1.5) takes for a type where a
//! standard attribute list appertains to one: a calling convention or other
//! function type attribute, an address space, a vector type attribute.
//! Clang rejects or ignores any other attribute there
//! (`catalog::type_position_verdict`).
//!
//! `scripts/clang_type_attributes.py` generates the list from the pinned
//! Clang: every scoped name of the spelling table, written after a
//! declaration specifier and after a `*` for x86-64 Linux, where Clang
//! neither rejects it as no type's, nor ignores it as such, nor calls it
//! unknown. CI checks it.
//! Clang: `processTypeAttrs` in `clang/lib/Sema/SemaType.cpp`.
//! C23: §6.7.1 paragraph 9, p. 98; PDF p. 111; §6.7.7.2 paragraph 1,
//! p. 127; PDF p. 140.

/// Whether Clang takes `name` for a type after a declaration specifier
/// (`after_specifier`) or after a `*`, an array or a function declarator.
pub(super) fn clang_type_attribute(name: &str, after_specifier: bool) -> bool {
    let position = if after_specifier {
        SPECIFIER
    } else {
        DECLARATOR
    };
    TYPE_ATTRIBUTES
        .binary_search_by(|(entry, _)| (*entry).cmp(name))
        .is_ok_and(|index| TYPE_ATTRIBUTES[index].1 & position != 0)
}

/// Taken for a type after a declaration specifier.
const SPECIFIER: u8 = 1;
/// Taken for a type after a `*`, an array or a function declarator.
const DECLARATOR: u8 = 1 << 1;

/// Each name Clang takes for a type, with the positions it does, sorted by
/// name.
const TYPE_ATTRIBUTES: &[(&str, u8)] = &[
    // clang-type-attributes:start
    ("aarch64_sve_pcs", SPECIFIER | DECLARATOR),
    ("aarch64_vector_pcs", SPECIFIER | DECLARATOR),
    ("acquire_handle", SPECIFIER | DECLARATOR),
    ("address_space", SPECIFIER | DECLARATOR),
    ("allocating", SPECIFIER | DECLARATOR),
    ("annotate_type", SPECIFIER | DECLARATOR),
    ("blocking", SPECIFIER | DECLARATOR),
    ("btf_type_tag", SPECIFIER | DECLARATOR),
    ("cdecl", SPECIFIER | DECLARATOR),
    ("cfi_salt", SPECIFIER | DECLARATOR),
    ("cfi_unchecked_callee", SPECIFIER | DECLARATOR),
    ("counted_by", SPECIFIER),
    ("counted_by_or_null", SPECIFIER),
    ("ext_vector_type", SPECIFIER | DECLARATOR),
    ("fastcall", SPECIFIER | DECLARATOR),
    ("lifetime_capture_by", SPECIFIER | DECLARATOR),
    ("lifetime_capture_by_global", SPECIFIER | DECLARATOR),
    ("lifetime_capture_by_this", SPECIFIER | DECLARATOR),
    ("lifetime_capture_by_unknown", SPECIFIER | DECLARATOR),
    ("lifetimebound", SPECIFIER | DECLARATOR),
    ("m68k_rtd", SPECIFIER | DECLARATOR),
    ("matrix_type", SPECIFIER | DECLARATOR),
    ("ms_abi", SPECIFIER | DECLARATOR),
    ("neon_polyvector_type", SPECIFIER | DECLARATOR),
    ("neon_vector_type", SPECIFIER | DECLARATOR),
    ("no_field_protection", SPECIFIER),
    ("nocf_check", DECLARATOR),
    ("noderef", SPECIFIER | DECLARATOR),
    ("nonallocating", SPECIFIER | DECLARATOR),
    ("nonblocking", SPECIFIER | DECLARATOR),
    ("ns_returns_retained", SPECIFIER | DECLARATOR),
    ("objc_gc", SPECIFIER | DECLARATOR),
    ("objc_ownership", SPECIFIER | DECLARATOR),
    ("opencl_constant", SPECIFIER | DECLARATOR),
    ("opencl_generic", SPECIFIER | DECLARATOR),
    ("opencl_global", SPECIFIER | DECLARATOR),
    ("opencl_global_device", SPECIFIER | DECLARATOR),
    ("opencl_global_host", SPECIFIER | DECLARATOR),
    ("opencl_local", SPECIFIER | DECLARATOR),
    ("opencl_private", SPECIFIER | DECLARATOR),
    ("overflow_behavior", SPECIFIER | DECLARATOR),
    ("pascal", SPECIFIER | DECLARATOR),
    ("pcs", SPECIFIER | DECLARATOR),
    ("pointer_field_protection", SPECIFIER),
    ("preserve_all", SPECIFIER | DECLARATOR),
    ("preserve_most", SPECIFIER | DECLARATOR),
    ("preserve_none", SPECIFIER | DECLARATOR),
    ("regcall", SPECIFIER | DECLARATOR),
    ("regparm", SPECIFIER | DECLARATOR),
    ("riscv_vector_cc", SPECIFIER | DECLARATOR),
    ("riscv_vls_cc", SPECIFIER | DECLARATOR),
    ("sized_by", SPECIFIER),
    ("sized_by_or_null", SPECIFIER),
    ("stdcall", SPECIFIER | DECLARATOR),
    ("swiftasynccall", SPECIFIER | DECLARATOR),
    ("swiftcall", SPECIFIER | DECLARATOR),
    ("sysv_abi", SPECIFIER | DECLARATOR),
    ("thiscall", SPECIFIER | DECLARATOR),
    ("vector_size", SPECIFIER | DECLARATOR),
    ("vectorcall", SPECIFIER | DECLARATOR),
    // clang-type-attributes:end
];

#[cfg(test)]
mod tests {
    use super::{
        DECLARATOR,
        SPECIFIER,
        TYPE_ATTRIBUTES,
        clang_type_attribute,
    };

    /// `clang_type_attribute` finds a name by binary search, so a row out of
    /// order would hide it and its neighbours.
    #[test]
    fn the_list_is_sorted_and_every_row_is_found() {
        assert!(
            TYPE_ATTRIBUTES.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "sorted"
        );
        for &(name, positions) in TYPE_ATTRIBUTES {
            assert_eq!(
                clang_type_attribute(name, true),
                positions & SPECIFIER != 0,
                "{name}"
            );
            assert_eq!(
                clang_type_attribute(name, false),
                positions & DECLARATOR != 0,
                "{name}"
            );
        }
    }
}
