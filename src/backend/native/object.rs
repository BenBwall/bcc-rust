//! In-process object emission for the native emitter's private vocabulary.
//!
//! `encode` reads the emitter's listing once, lays out sections while promoting
//! out-of-range branches, resolves local fixups, then writes ELF64 or AMD64
//! COFF. Sharing this vocabulary keeps prologues, CFI and symbol attributes in
//! `emit.rs`, without coupling the encoder to register allocation. This is
//! deliberately not a general-purpose assembler: unknown forms fail before the
//! caller writes output.
//!
//! Read `encode`, `listing::parse`, `encoder::instruction`, then `elf::write`.
//! `layout` resolves section offsets and fixups. `unwind` implements DWARF
//! call-frame instructions (LSB 5.0 §10.6); `line_table` turns `.file` and
//! `.loc` into the DWARF 5 line number program (§6.2); `elf` implements the
//! ELF gABI and AMD64 psABI §4.4 relocations. For Windows, read `coff::encode`,
//! then its listing, unwind and writer modules (Microsoft PE format and x64
//! EH). `inspection` lays out the ELF text without writing an object, for the
//! explorer's per-instruction machine-code view.

mod coff;
mod elf;
mod encoder;
mod inspection;
mod layout;
mod line_table;
mod listing;
mod unwind;

pub(crate) use inspection::{
    FunctionCode,
    functions,
};
pub(super) use line_table::sleb128;

use crate::util::bump::{
    ArenaMap,
    ArenaVec,
    Bump,
};

/// Encodes the private ELF listing, without invoking LLVM or an assembler.
pub(super) fn encode<'a>(text: &'a str, arena: &'a Bump) -> Result<ArenaVec<'a, u8>> {
    let mut object = listing::parse(text, arena)?;
    object.layout()?;
    object.materialize()?;
    unwind::generate(&mut object)?;
    line_table::generate(&mut object)?;
    elf::write(&object)
}

/// Encodes the private Windows listing as an AMD64 COFF object.
pub(super) fn encode_coff<'a>(
    text: &'a str,
    target: crate::target::Target,
    arena: &'a Bump,
) -> Result<ArenaVec<'a, u8>> {
    coff::encode(text, target == crate::target::Target::WindowsGnu, arena)
}

/// A closed failure path for vocabulary the encoder cannot represent.
#[derive(Debug, thiserror::Error)]
#[error("native object emission: {0}")]
pub(super) struct Error(pub(super) &'static str);

type Result<T> = std::result::Result<T, Error>;

struct Object<'a> {
    arena:    &'a Bump,
    coff:     bool,
    sections: ArenaVec<'a, Section<'a>>,
    symbols:  ArenaVec<'a, Symbol<'a>>,
    names:    ArenaMap<'a, &'a str, usize>,
    items:    ArenaVec<'a, Item<'a>>,
    /// The line table's files by number, as `.file` gave them; 0 is the
    /// root file, the compilation unit's own.
    files:    ArenaVec<'a, Option<LineFile<'a>>>,
}

/// A source file of the line table, as one `.file` directive names it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct LineFile<'a> {
    directory: &'a [u8],
    name:      &'a [u8],
}

/// One `.loc`: the source position of the code that follows, and the
/// `DWARF2_FLAG_*` bits of its row (DWARF 5 §6.2.2, Table 6.3).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Loc {
    file:   u32,
    line:   u32,
    column: u32,
    flags:  u8,
}

impl Loc {
    const EPILOGUE_BEGIN: u8 = 8;
    const IS_STMT: u8 = 1;
    const PROLOGUE_END: u8 = 4;
}

struct Section<'a> {
    name:   &'a str,
    kind:   u32,
    flags:  u64,
    align:  u64,
    size:   u64,
    group:  Option<usize>,
    data:   ArenaVec<'a, u8>,
    relocs: ArenaVec<'a, Reloc>,
}

#[derive(Clone, Copy)]
struct Symbol<'a> {
    name:       &'a str,
    section:    Option<usize>,
    value:      u64,
    size:       u64,
    binding:    u8,
    kind:       u8,
    visibility: u8,
    alias:      Option<usize>,
    /// A common symbol (`.comm`): `value` is its alignment on ELF and
    /// `size` its size; COFF records the size as its value.
    common:     bool,
}

/// The ELF symbol type of a GNU indirect function, whose value is its
/// resolver's: the linker calls through a PLT entry the dynamic linker fills
/// with the resolver's result (`R_X86_64_IRELATIVE`), so every reference to
/// it stays a relocation against the symbol itself.
/// GNU extension: "Linux Extensions to gABI", `STT_GNU_IFUNC`.
const STT_GNU_IFUNC: u8 = 10;

struct Item<'a> {
    section: usize,
    offset:  u64,
    kind:    Kind<'a>,
}

enum Kind<'a> {
    Label(usize),
    Size(usize, Option<u64>),
    /// `.p2align`: the alignment, the fill byte (multi-byte `nop`s in code
    /// without one), and the most bytes it may emit before it emits none.
    Align {
        align: u64,
        fill:  Option<u8>,
        max:   u64,
    },
    Zero(u64),
    Code(encoder::Code<'a>),
    Value(u8, &'a str),
    CoffValue(u8, &'a str, u32),
    /// Bytes written as they are: `.ascii`, `.asciz`, `.uleb128` and
    /// `.sleb128`.
    Bytes(&'a [u8]),
    /// `.uleb128 symbol-base` for two labels of one section, in the `len`
    /// bytes the last layout pass found it takes.
    Uleb128 {
        symbol: usize,
        base:   usize,
        len:    u8,
    },
    Branch {
        condition: Option<u8>,
        target:    usize,
        near:      bool,
    },
    Cfi(&'a str, &'a str),
    /// A `.loc`, which takes effect at the next instruction or data.
    Loc(Loc),
    /// A change of the current section, which drops a pending `.loc`.
    SectionChange,
}

#[derive(Clone, Copy)]
struct Reloc {
    offset: u64,
    symbol: usize,
    kind:   u32,
    addend: i64,
    // An explicit @PLT request must retain the named local symbol.
    named:  bool,
}
