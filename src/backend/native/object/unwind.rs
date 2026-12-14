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
    // `.eh_frame` is SHT_X86_64_UNWIND and allocated; `.debug_frame` is
    // ordinary unallocated data.
    let section = if debug {
        object.section(name, 1, 0, None)?
    } else {
        object.section(name, 0x7000_0001, 2, None)?
    };
    object.sections[section].align = 8;
    let cie_symbol = debug.then(|| section_symbol(object, section));
    let mut data = ArenaVec::new_in(object.arena);
    // Code alignment 1, data alignment -8, return address RIP (16), then
    // CFA = RSP+8, RIP at CFA-8. `.eh_frame`: version 1, augmentation zR
    // with pcrel/sdata4 pointers. `.debug_frame`: id 0xffffffff, version 4,
    // 8-byte addresses, no segment selector.
    if debug {
        data.extend_from_slice(&[
            0x14, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 4, 0, 8, 0, 1, 0x78, 16, 0x0C, 7, 8, 0x90, 1, 0,
            0, 0, 0,
        ]);
    } else {
        data.extend_from_slice(&[
            0x14, 0, 0, 0, 0, 0, 0, 0, 1, b'z', b'R', 0, 1, 0x78, 16, 1, 0x1B, 0x0C, 7, 8, 0x90, 1,
            0, 0,
        ]);
    }
    let mut remaining = object
        .items
        .iter()
        .filter(|item| matches!(item.kind, Kind::Cfi(".cfi_startproc", _)))
        .count();
    let mut active = None;
    let mut start = 0;
    let mut location = 0;
    let mut record = 0;
    let mut remembered = 0_u32;
    for item in &object.items {
        let Kind::Cfi(op, args) = item.kind else {
            continue;
        };
        match op {
            | ".cfi_sections" => {},
            | ".cfi_startproc" => {
                if active.is_some() {
                    return Err(Error("nested CFI procedure"));
                }
                active = Some(item.section);
                remembered = 0;
                remaining -= 1;
                start = item.offset;
                location = start;
                record = data.len();
                data.extend_from_slice(&[0; 4]);
                // The CIE pointer: `.eh_frame`'s distance back to the CIE,
                // `.debug_frame`'s offset of the CIE, relocated.
                if let Some(cie) = cie_symbol {
                    object.sections[section].relocs.push(Reloc {
                        offset: data.len() as u64,
                        symbol: cie,
                        kind:   R_X86_64_32,
                        named:  false,
                        addend: 0,
                    });
                    data.extend_from_slice(&[0; 4]);
                } else {
                    data.extend_from_slice(
                        &u32::try_from(record + 4)
                            .map_err(|_| Error("unwind table too large"))?
                            .to_le_bytes(),
                    );
                }
                // The function's section, as its `STT_SECTION` symbol.
                let symbol = object.symbols.len();
                object.symbols.push(Symbol {
                    name:       "",
                    section:    Some(item.section),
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
                    addend: i64::try_from(start).map_err(|_| Error("function offset too large"))?,
                });
                if debug {
                    // Initial location and address range, 8 bytes each.
                    data.extend_from_slice(&[0; 16]);
                } else {
                    // Both 4 bytes, then the empty `z` augmentation data.
                    data.extend_from_slice(&[0; 8]);
                    data.push(0);
                }
            },
            | ".cfi_endproc" => {
                if active.take() != Some(item.section) {
                    return Err(Error("CFI end outside procedure"));
                }
                let length = u32::try_from(item.offset - start)
                    .map_err(|_| Error("unwind range exceeds 32 bits"))?;
                if debug {
                    data[record + 16..record + 24]
                        .copy_from_slice(&u64::from(length).to_le_bytes());
                } else {
                    data[record + 12..record + 16].copy_from_slice(&length.to_le_bytes());
                }
                // LLVM pads a `.debug_frame` FDE to the address size, and
                // an `.eh_frame` one to 4 bytes but the last to 8.
                while !data
                    .len()
                    .is_multiple_of(if debug || remaining == 0 { 8 } else { 4 })
                {
                    data.push(0);
                }
                let size = u32::try_from(data.len() - record - 4)
                    .map_err(|_| Error("unwind table too large"))?;
                data[record..record + 4].copy_from_slice(&size.to_le_bytes());
            },
            | _ => {
                if active != Some(item.section) {
                    return Err(Error("CFI rule outside procedure"));
                }
                let delta = item.offset - location;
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
                    location = item.offset;
                }
                let mut parts = split(args);
                match op {
                    | ".cfi_def_cfa_offset" => {
                        data.push(0x0E);
                        uleb128(
                            &mut data,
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
                        uleb128(&mut data, offset.unsigned_abs() / 8);
                    },
                    | ".cfi_def_cfa_register" => {
                        data.push(0x0D);
                        uleb128(&mut data, u64::from(dwarf(args)?));
                    },
                    | ".cfi_def_cfa" => {
                        data.push(0x0C);
                        uleb128(
                            &mut data,
                            u64::from(dwarf(parts.next().ok_or(Error("missing CFA register"))?)?),
                        );
                        uleb128(
                            &mut data,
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
    object.sections[section].size = data.len() as u64;
    object.sections[section].data = data;
    Ok(())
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
