//! TCC's `#pragma comment(option, "...")` and Clang's `#pragma ms_struct`
//! set a bit-field layout that crosses the batch boundary by token ordinal,
//! as `#pragma pack` does (`pragma_pack.rs`). Only the TCC identity retains
//! the first and only the Clang identities the second; semantic analysis
//! reads the layout in effect where a record definition ends, where TCC
//! lays the record out, or where it begins, where Clang decides it.
//! C99: §6.10.6p1, p. 159; PDF p. 171 (implementation-defined pragma).
//! TCC: `pragma_parse` in `tccpp.c` hands the string to `tcc_set_options`.

/// The bit-field layout an option pragma selects for the records whose
/// definitions end after it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LayoutPragma {
    /// The output-token ordinal before which the pragma appeared.
    pub(crate) position:     usize,
    /// `-mms-bitfields` or `#pragma ms_struct on` (true), or
    /// `-mno-ms-bitfields` (false); `None` for `#pragma ms_struct off` or
    /// `reset`, which restore the command line's layout.
    pub(crate) ms_bitfields: Option<bool>,
    /// Where Clang's `#pragma ms_struct` names itself, which the parser
    /// reports when the pragma stands inside a record's body; `None` for
    /// TCC's pragma.
    pub(crate) ms_struct:    Option<super::SourceVectors>,
}

/// The bit-field layout in effect at `position` by the last of `pragmas`
/// before it, or `configured` (the command line's, `None` for the
/// target's) before any.
pub(crate) fn ms_bitfields_at(
    pragmas: &[LayoutPragma],
    position: usize,
    configured: Option<bool>,
) -> Option<bool> {
    let effective = pragmas.partition_point(|pragma| pragma.position <= position);
    effective.checked_sub(1).map_or(configured, |index| {
        pragmas[index].ms_bitfields.or(configured)
    })
}
