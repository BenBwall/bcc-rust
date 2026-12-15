//! Call-frame information from the exact CFI events in the shared emitter:
//! `.eh_frame` CIE/FDE records (LSB 5.0 §10.6; AMD64 psABI §3.7, §4.2.4), or,
//! when the last `.cfi_sections` names it, the same programs in `.debug_frame`
//! (DWARF 5 §6.4.1), which GCC and Clang write for `-g` without unwind
//! tables. CFA register numbers follow AMD64 psABI §3.6.2.
//!
//! The two forms differ only in their framing, written as LLVM's assembler
//! writes them for DWARF 5: `.eh_frame`'s CIE has id 0, version 1 and the
//! `zR` augmentation saying an FDE's addresses are `pcrel|sdata4`, and an
//! FDE points back to its CIE by distance; `.debug_frame`'s CIE has id
//! `0xffffffff`, version 4, no augmentation, and an address and segment
//! selector size, and an FDE names its CIE by section offset
//! (`R_X86_64_32`) and its code by absolute 8-byte address
//! (`R_X86_64_64`). The call-frame programs are the same bytes.
//!
//! A procedure that names a personality and an LSDA (`.cfi_personality`,
//! `.cfi_lsda`, from `-fexceptions`) gets an `.eh_frame` CIE with the
//! `zPLR` augmentation, whose data holds the personality's pointer encoding
//! and pointer and the LSDA's and FDEs' pointer encodings, and its FDE's
//! augmentation data holds the LSDA pointer (LSB 5.0 §10.6.1.1, "The
//! Common Information Entry Format", and §10.6.1.2). As LLVM's assembler
//! does (`MCDwarfFrameEmitter::Emit`), the FDEs are grouped by CIE, those
//! without a personality first, and each group follows its CIE.

use super::{
    Error,
    Kind,
    Object,
    Reloc,
    Result,
    Symbol,
    line_table::{
        section_symbol,
        uleb128,
    },
    listing::{
        number,
        split,
    },
};
use crate::util::bump::ArenaVec;

const R_X86_64_64: u32 = 1;
const R_X86_64_PC32: u32 = 2;
const R_X86_64_32: u32 = 10;

pub(super) fn generate(object: &mut Object<'_>) -> Result<()> {
    // `.cfi_sections` alone describes nothing; any other directive is
    // checked below, even outside a procedure.
    if !object
        .items
        .iter()
        .any(|i| matches!(i.kind, Kind::Cfi(op, _) if op != ".cfi_sections"))
    {
        return Ok(());
    }
    // As in the assembler, the last `.cfi_sections` selects the section
    // for every procedure in the file.
    let mut debug = false;
    for item in &object.items {
        if let Kind::Cfi(".cfi_sections", sections) = item.kind {
            debug = match sections {
                | ".debug_frame" => true,
                | ".eh_frame" => false,
                | _ => return Err(Error("unsupported CFI sections")),
            };
        }
    }
    let name = if debug { ".debug_frame" } else { ".eh_frame" };
    if object.sections.iter().any(|section| section.name == name) {
        return Err(Error(
            "user section conflicts with generated unwind section",
        ));
    }
    let procedures = procedures(object)?;
    // `.eh_frame` is SHT_X86_64_UNWIND and allocated; `.debug_frame` is
    // ordinary unallocated data.
    let section = if debug {
        object.section(name, 1, 0, None)?
    } else {
        object.section(name, 0x7000_0001, 2, None)?
    };
    object.sections[section].align = 8;
    let cie_symbol = debug.then(|| section_symbol(object, section));
    let personality = procedures
        .iter()
        .find_map(|procedure| procedure.personality);
    if procedures
        .iter()
        .any(|procedure| procedure.personality.is_some() && procedure.personality != personality)
    {
        return Err(Error("several personalities in one unit"));
    }
    if debug && personality.is_some() {
        return Err(Error("personality in .debug_frame"));
    }
    let mut data = ArenaVec::new_in(object.arena);
    let last = procedures.len();
    let mut written = 0;
    // The procedures without a personality, then those with one, each group
    // after its CIE.
    for with_personality in [false, true] {
        let mut group = procedures
            .iter()
            .filter(|procedure| procedure.personality.is_some() == with_personality)
            .peekable();
        if group.peek().is_none() {
            continue;
        }
        let cie = data.len();
        match personality.filter(|_| with_personality) {
            | Some(personality) => personality_cie(object, section, &mut data, personality)?,
            // Code alignment 1, data alignment -8, return address RIP
            // (16), then CFA = RSP+8, RIP at CFA-8. `.eh_frame`: version 1,
            // augmentation zR with pcrel/sdata4 pointers. `.debug_frame`: id
            // 0xffffffff, version 4, 8-byte addresses, no segment selector.
            | None if debug => data.extend_from_slice(&[
                0x14, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 4, 0, 8, 0, 1, 0x78, 16, 0x0C, 7, 8, 0x90,
                1, 0, 0, 0, 0,
            ]),
            | None => data.extend_from_slice(&[
                0x14, 0, 0, 0, 0, 0, 0, 0, 1, b'z', b'R', 0, 1, 0x78, 16, 1, 0x1B, 0x0C, 7, 8,
                0x90, 1, 0, 0,
            ]),
        }
        for procedure in group {
            written += 1;
            let record = data.len();
            data.extend_from_slice(&[0; 4]);
            // The CIE pointer: `.eh_frame`'s distance back to the CIE,
            // `.debug_frame`'s offset of the CIE, relocated.
            if let Some(cie_symbol) = cie_symbol {
                object.sections[section].relocs.push(Reloc {
                    offset: data.len() as u64,
                    symbol: cie_symbol,
                    kind:   R_X86_64_32,
                    named:  false,
                    addend: i64::try_from(cie).map_err(|_| Error("unwind table too large"))?,
                });
                data.extend_from_slice(&[0; 4]);
            } else {
                data.extend_from_slice(
                    &u32::try_from(data.len() - cie)
                        .map_err(|_| Error("unwind table too large"))?
                        .to_le_bytes(),
                );
            }
            // The function's section, as its `STT_SECTION` symbol.
            let symbol = object.symbols.len();
            object.symbols.push(Symbol {
                name:       "",
                section:    Some(procedure.section),
                value:      0,
                size:       0,
                binding:    0,
                kind:       3,
                visibility: 0,
                alias:      None,
                common:     false,
            });
            object.sections[section].relocs.push(Reloc {
                offset: data.len() as u64,
                symbol,
                kind: if debug { R_X86_64_64 } else { R_X86_64_PC32 },
                named: false,
                addend: i64::try_from(procedure.start)
                    .map_err(|_| Error("function offset too large"))?,
            });
            if debug {
                // Initial location and address range, 8 bytes each.
                data.extend_from_slice(&[0; 8]);
                data.extend_from_slice(&u64::from(procedure.length).to_le_bytes());
            } else {
                // Both 4 bytes, then the `z` augmentation data: the LSDA
                // pointer, if any.
                data.extend_from_slice(&[0; 4]);
                data.extend_from_slice(&procedure.length.to_le_bytes());
                match (procedure.lsda, personality) {
                    | (Some(lsda), Some(personality)) => {
                        data.push(4);
                        object.sections[section].relocs.push(Reloc {
                            offset: data.len() as u64,
                            symbol: lsda,
                            kind:   pointer_relocation(personality.lsda_encoding)?,
                            named:  false,
                            addend: 0,
                        });
                        data.extend_from_slice(&[0; 4]);
                    },
                    | _ => data.push(0),
                }
            }
            data.extend_from_slice(&procedure.program);
            // LLVM pads a `.debug_frame` FDE to the address size, and an
            // `.eh_frame` one to 4 bytes but the last to 8.
            while !data
                .len()
                .is_multiple_of(if debug || written == last { 8 } else { 4 })
            {
                data.push(0);
            }
            let size = u32::try_from(data.len() - record - 4)
                .map_err(|_| Error("unwind table too large"))?;
            data[record..record + 4].copy_from_slice(&size.to_le_bytes());
        }
    }
    object.sections[section].size = data.len() as u64;
    object.sections[section].data = data;
    Ok(())
}

/// One procedure's frame description, before its CIE is known.
struct Procedure<'a> {
    section:     usize,
    start:       u64,
    length:      u32,
    /// The procedure's personality and pointer encodings, if it names one.
    personality: Option<Personality>,
    /// The symbol of its LSDA.
    lsda:        Option<usize>,
    /// Its call-frame instructions.
    program:     ArenaVec<'a, u8>,
}

/// What a `zPLR` CIE records: the personality routine (or the word that
/// holds its address) and how it and the LSDA are encoded.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Personality {
    encoding:      u8,
    symbol:        usize,
    lsda_encoding: u8,
}

/// The procedures of the listing in order, with their call-frame programs.
fn procedures<'a>(object: &mut Object<'a>) -> Result<ArenaVec<'a, Procedure<'a>>> {
    let arena = object.arena;
    let mut procedures = ArenaVec::new_in(arena);
    let mut active: Option<Procedure<'a>> = None;
    let mut location = 0;
    let mut remembered = 0_u32;
    // The personality, which the LSDA after it completes.
    let mut pending_personality = None;
    for index in 0..object.items.len() {
        let item = &object.items[index];
        let Kind::Cfi(op, args) = item.kind else {
            continue;
        };
        let (offset, item_section) = (item.offset, item.section);
        match op {
            | ".cfi_sections" => {},
            | ".cfi_startproc" => {
                if active.is_some() {
                    return Err(Error("nested CFI procedure"));
                }
                remembered = 0;
                location = offset;
                pending_personality = None;
                active = Some(Procedure {
                    section:     item_section,
                    start:       offset,
                    length:      0,
                    personality: None,
                    lsda:        None,
                    program:     ArenaVec::new_in(arena),
                });
            },
            | ".cfi_endproc" => {
                let mut procedure = active
                    .take()
                    .filter(|procedure| procedure.section == item_section)
                    .ok_or(Error("CFI end outside procedure"))?;
                procedure.length = u32::try_from(offset - procedure.start)
                    .map_err(|_| Error("unwind range exceeds 32 bits"))?;
                if procedure.lsda.is_some() != procedure.personality.is_some()
                    || pending_personality.is_some() && procedure.lsda.is_none()
                {
                    return Err(Error("unsupported personality without LSDA"));
                }
                procedures.push(procedure);
            },
            | ".cfi_personality" | ".cfi_lsda" => {
                let procedure = active
                    .as_mut()
                    .filter(|procedure| procedure.section == item_section)
                    .ok_or(Error("CFI rule outside procedure"))?;
                let mut parts = split(args);
                let encoding = u8::try_from(number(
                    parts.next().ok_or(Error("missing pointer encoding"))?,
                )?)
                .map_err(|_| Error("unsupported pointer encoding"))?;
                let name = parts.next().ok_or(Error("missing CFI symbol"))?;
                let symbol = object.symbol(name);
                if op == ".cfi_personality" {
                    // Indirect pcrel sdata4, or udata4.
                    if !matches!(encoding, 0x9B | 0x03) {
                        return Err(Error("unsupported personality encoding"));
                    }
                    pending_personality = Some((encoding, symbol));
                } else {
                    // Pcrel sdata4, or udata4.
                    if !matches!(encoding, 0x1B | 0x03) {
                        return Err(Error("unsupported LSDA encoding"));
                    }
                    let (personality, personality_symbol) =
                        pending_personality.ok_or(Error("LSDA before personality"))?;
                    procedure.personality = Some(Personality {
                        encoding:      personality,
                        symbol:        personality_symbol,
                        lsda_encoding: encoding,
                    });
                    procedure.lsda = Some(symbol);
                }
            },
            | _ => {
                let procedure = active
                    .as_mut()
                    .filter(|procedure| procedure.section == item_section)
                    .ok_or(Error("CFI rule outside procedure"))?;
                let data = &mut procedure.program;
                let delta = offset - location;
                if delta > 0 {
                    if delta < 64 {
                        data.push(
                            0x40 + u8::try_from(delta).map_err(|_| Error("CFI delta too large"))?,
                        );
                    } else if let Ok(delta) = u8::try_from(delta) {
                        data.extend_from_slice(&[2, delta]);
                    } else if let Ok(delta) = u16::try_from(delta) {
                        data.push(3);
                        data.extend_from_slice(&delta.to_le_bytes());
                    } else {
                        data.push(4);
                        data.extend_from_slice(
                            &u32::try_from(delta)
                                .map_err(|_| Error("CFI delta exceeds 32 bits"))?
                                .to_le_bytes(),
                        );
                    }
                    location = offset;
                }
                let mut parts = split(args);
                match op {
                    | ".cfi_def_cfa_offset" => {
                        data.push(0x0E);
                        uleb128(
                            data,
                            number(args)?
                                .try_into()
                                .map_err(|_| Error("negative CFA offset"))?,
                        );
                    },
                    | ".cfi_offset" => {
                        let reg = dwarf(parts.next().ok_or(Error("missing CFI register"))?)?;
                        let offset = number(parts.next().ok_or(Error("missing CFI offset"))?)?;
                        if offset > 0 || offset % 8 != 0 {
                            return Err(Error("invalid CFI saved-register offset"));
                        }
                        data.push(0x80 + reg);
                        uleb128(data, offset.unsigned_abs() / 8);
                    },
                    | ".cfi_def_cfa_register" => {
                        data.push(0x0D);
                        uleb128(data, u64::from(dwarf(args)?));
                    },
                    | ".cfi_def_cfa" => {
                        data.push(0x0C);
                        uleb128(
                            data,
                            u64::from(dwarf(parts.next().ok_or(Error("missing CFA register"))?)?),
                        );
                        uleb128(
                            data,
                            number(parts.next().ok_or(Error("missing CFA offset"))?)?
                                .try_into()
                                .map_err(|_| Error("negative CFA offset"))?,
                        );
                    },
                    | ".cfi_remember_state" => {
                        remembered = remembered
                            .checked_add(1)
                            .ok_or(Error("CFI state depth overflow"))?;
                        data.push(0x0A);
                    },
                    | ".cfi_restore_state" => {
                        remembered = remembered
                            .checked_sub(1)
                            .ok_or(Error("CFI restore without remembered state"))?;
                        data.push(0x0B);
                    },
                    | _ => return Err(Error("unknown CFI directive")),
                }
            },
        }
    }
    if active.is_some() {
        return Err(Error("unterminated CFI procedure"));
    }
    Ok(procedures)
}

/// A `zPLR` CIE: version 1, the augmentation data's length, the
/// personality's encoding and pointer, the LSDA's encoding and the FDEs'
/// (pcrel sdata4), then the initial rules as in the plain CIE, padded to 4
/// bytes as LLVM's assembler pads a CIE.
fn personality_cie(
    object: &mut Object<'_>,
    section: usize,
    data: &mut ArenaVec<'_, u8>,
    personality: Personality,
) -> Result<()> {
    let start = data.len();
    data.extend_from_slice(&[
        0, 0, 0, 0, 0, 0, 0, 0, 1, b'z', b'P', b'L', b'R', 0, 1, 0x78, 16,
    ]);
    // The augmentation data: the personality's encoding and 4-byte pointer,
    // then the LSDA's and the FDEs' encodings.
    data.push(7);
    data.push(personality.encoding);
    object.sections[section].relocs.push(Reloc {
        offset: data.len() as u64,
        symbol: personality.symbol,
        kind:   pointer_relocation(personality.encoding)?,
        named:  false,
        addend: 0,
    });
    data.extend_from_slice(&[0; 4]);
    data.extend_from_slice(&[personality.lsda_encoding, 0x1B, 0x0C, 7, 8, 0x90, 1]);
    while !(data.len() - start).is_multiple_of(4) {
        data.push(0);
    }
    let length =
        u32::try_from(data.len() - start - 4).map_err(|_| Error("unwind table too large"))?;
    data[start..start + 4].copy_from_slice(&length.to_le_bytes());
    Ok(())
}

/// The relocation of a 4-byte pointer in `encoding`: PC-relative for
/// `DW_EH_PE_pcrel` (with or without `DW_EH_PE_indirect`), else absolute.
fn pointer_relocation(encoding: u8) -> Result<u32> {
    match encoding & 0x7F {
        | 0x1B => Ok(R_X86_64_PC32),
        | 0x03 => Ok(R_X86_64_32),
        | _ => Err(Error("unsupported pointer encoding")),
    }
}

fn dwarf(reg: &str) -> Result<u8> {
    Ok(match reg {
        | "%rax" => 0,
        | "%rdx" => 1,
        | "%rcx" => 2,
        | "%rbx" => 3,
        | "%rsi" => 4,
        | "%rdi" => 5,
        | "%rbp" => 6,
        | "%rsp" => 7,
        | "%r8" => 8,
        | "%r9" => 9,
        | "%r10" => 10,
        | "%r11" => 11,
        | "%r12" => 12,
        | "%r13" => 13,
        | "%r14" => 14,
        | "%r15" => 15,
        | _ => return Err(Error("unknown CFI register")),
    })
}
