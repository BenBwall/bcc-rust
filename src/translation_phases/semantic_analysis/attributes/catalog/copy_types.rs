//! The classes of `copy` from a variable whose type carries attributes
//! that GCC 14's effect list measured
//! (`tests/fixtures/semantic/gcc-copy-effects.list`), written by
//! `scripts/gcc_copy_effects.py` from its kept cases: the attribute, where
//! in the source's type it is written, and what the `copy` is written on.
//! bcc's GCC identity refuses a `copy` whose source's type carries any
//! other (`attributes/copy/marks.rs`). Do not edit by hand.
//! GNU extension: GCC manual, "Common Variable Attributes", `copy`.

use super::{
    CopyDestination,
    MarkLevel,
    MarkTag,
    TagDepth,
};

pub(super) const MEASURED: &[(&str, MarkLevel, CopyDestination)] = &[
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::BitField,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Member,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Type,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Typedef,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Variable,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Pointer),
        CopyDestination::BitField,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Pointer),
        CopyDestination::Member,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Pointer),
        CopyDestination::Type,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Pointer),
        CopyDestination::Typedef,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Pointer),
        CopyDestination::Variable,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Element),
        CopyDestination::BitField,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Element),
        CopyDestination::Member,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Element),
        CopyDestination::Type,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Element),
        CopyDestination::Typedef,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Element),
        CopyDestination::Variable,
    ),
    ("aligned", MarkLevel::Typedef, CopyDestination::BitField),
    ("aligned", MarkLevel::Typedef, CopyDestination::Member),
    ("aligned", MarkLevel::Typedef, CopyDestination::Type),
    ("aligned", MarkLevel::Typedef, CopyDestination::Typedef),
    ("aligned", MarkLevel::Typedef, CopyDestination::Variable),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Union, TagDepth::Direct),
        CopyDestination::BitField,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Union, TagDepth::Direct),
        CopyDestination::Member,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Union, TagDepth::Direct),
        CopyDestination::Type,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Union, TagDepth::Direct),
        CopyDestination::Typedef,
    ),
    (
        "aligned",
        MarkLevel::Tag(MarkTag::Union, TagDepth::Direct),
        CopyDestination::Variable,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Enum, TagDepth::Direct),
        CopyDestination::BitField,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Enum, TagDepth::Direct),
        CopyDestination::Member,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Enum, TagDepth::Direct),
        CopyDestination::Type,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Enum, TagDepth::Direct),
        CopyDestination::Typedef,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Enum, TagDepth::Direct),
        CopyDestination::Variable,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::BitField,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Member,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Type,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Typedef,
    ),
    (
        "packed",
        MarkLevel::Tag(MarkTag::Struct, TagDepth::Direct),
        CopyDestination::Variable,
    ),
    ("vector_size", MarkLevel::Typedef, CopyDestination::BitField),
    ("vector_size", MarkLevel::Typedef, CopyDestination::Member),
    ("vector_size", MarkLevel::Typedef, CopyDestination::Type),
    ("vector_size", MarkLevel::Typedef, CopyDestination::Typedef),
    ("vector_size", MarkLevel::Typedef, CopyDestination::Variable),
];
