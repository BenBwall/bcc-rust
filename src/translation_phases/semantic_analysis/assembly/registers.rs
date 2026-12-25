//! x86-64 register names in clobber lists, with or without `%`: every
//! width of the sixteen general registers, `%xmm`/`%ymm`/`%zmm` 0-31, the
//! x87 stack, MMX and mask registers, the flags under GCC's and LLVM's
//! names, and `memory`; and the registers GNU local register variables name,
//! as GCC and Clang each accept them.
//! GNU extension: GCC manual, "Extended Asm", "Clobbers and Scratch
//! Registers", and "Local Register Variables".
//! <https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html>

use super::super::AsmClobbers;
use crate::configuration::RuleSet;

/// What the register of a GNU local register variable is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) enum RegisterName {
    /// A general register, by hardware encoding, which an `asm` operand
    /// can be placed in.
    General(u8),
    /// An SSE register, `%xmm`, `%ymm` or `%zmm` by number, and the bytes
    /// its name spells (16, 32 or 64), which a vector `asm` operand can be
    /// placed in.
    Sse { register: u8, bytes: u8 },
    /// A register the compiler accepts that is no general or SSE register
    /// (MMX, x87, mask), which lowering does not place operands in.
    Other,
    /// No register: GCC's "invalid register name", Clang's "unknown
    /// register name".
    Invalid,
    /// GCC: a register the x86-64 target without APX or AVX-512 cannot
    /// access (`r16`, `xmm16`, `k1`).
    Inaccessible,
    /// GCC: a register no variable can live in (`flags`, `fpsr`).
    NotGeneral,
}

/// The registers GCC's x86-64 table numbers, which a register variable may
/// name by number.
const GCC_REGISTERS: usize = 92;

/// The register `name` (with or without `%`) names for a local register
/// variable under `rules`, as `gcc -m64` and the bundled Clang 23 accept
/// them: GCC takes the extended general registers by their 64-bit names
/// alone and `sil`-`bpl`; Clang takes `r8d`-`r15b` but not `sil`-`bpl`.
/// GCC takes `%xmm16`-`%xmm31` where the command line enables AVX-512F
/// (`avx512`), as its register file then has them.
pub(in crate::translation_phases::semantic_analysis) fn register_variable(
    name: &str,
    rules: RuleSet,
    avx512: bool,
) -> RegisterName {
    let name = name.strip_prefix('%').unwrap_or(name);
    let clang = rules == RuleSet::Clang;
    // Both compilers take a register's number in GCC's x86 table: `ax`,
    // `dx`, `cx`, `bx`, `si`, `di`, `bp`, `sp`, then the x87, flags, SSE
    // and other registers.
    if !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()) {
        const GENERAL: [u8; 8] = [0, 2, 1, 3, 6, 7, 5, 4];
        return match name.parse::<usize>() {
            | Ok(number) if number < GENERAL.len() => RegisterName::General(GENERAL[number]),
            | Ok(number) if number < GCC_REGISTERS => RegisterName::Other,
            | _ => RegisterName::Invalid,
        };
    }
    // Clang places a value in the high byte of `ah`-`dh`, which lowering
    // does not model; GCC places it in the low byte.
    if clang && matches!(name, "ah" | "bh" | "ch" | "dh") {
        return RegisterName::Other;
    }
    if let Some(register) = general(name) {
        let extended = register >= 8;
        let byte_legacy = matches!(name, "sil" | "dil" | "spl" | "bpl");
        let plain = name
            .strip_prefix('r')
            .is_some_and(|number| number.parse::<u8>().is_ok());
        let suffix_l = extended && name.ends_with('l');
        let accepted = if clang {
            !byte_legacy && !suffix_l
        } else {
            !extended || plain
        };
        return if accepted {
            RegisterName::General(u8::try_from(register).expect("sixteen registers"))
        } else {
            RegisterName::Invalid
        };
    }
    let apx = name
        .strip_prefix('r')
        .map(|rest| {
            ["d", "w", "b"]
                .iter()
                .find_map(|suffix| rest.strip_suffix(suffix))
                .map_or((rest, false), |rest| (rest, true))
        })
        .and_then(|(number, suffixed)| {
            (!number.starts_with('0'))
                .then(|| number.parse::<u32>().ok())
                .flatten()
                .filter(|number| (16..32).contains(number))
                .map(|_| suffixed)
        });
    if let Some(suffixed) = apx {
        return match (clang, suffixed) {
            | (true, _) => RegisterName::Other,
            | (false, false) => RegisterName::Inaccessible,
            | (false, true) => RegisterName::Invalid,
        };
    }
    if let Some(register) = numbered(name, &["xmm", "ymm", "zmm"], 32) {
        return if clang || register < 16 || avx512 {
            RegisterName::Sse {
                register: u8::try_from(register).expect("32 SSE registers"),
                bytes:    sse_bytes(name),
            }
        } else {
            RegisterName::Inaccessible
        };
    }
    if numbered(name, &["mm"], 8).is_some()
        || name == "st"
        || name
            .strip_prefix("st(")
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|number| matches!(number, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7"))
    {
        return RegisterName::Other;
    }
    if numbered(name, &["k"], 8).is_some() {
        return if clang {
            RegisterName::Other
        } else {
            RegisterName::Inaccessible
        };
    }
    match name {
        | "flags" | "fpsr" if !clang => RegisterName::NotGeneral,
        | "flags" | "fpsr" | "dirflag" if clang => RegisterName::Other,
        | _ => RegisterName::Invalid,
    }
}

/// Adds the clobber `name` to `clobbers`; `false` for a name that is not
/// an x86-64 register or `memory`. A number names the register at that
/// index of the compiler's own x86 register table, which GCC and Clang
/// number differently from the flags on ([`numbered_clobber`]).
pub(super) fn clobber(name: &str, rules: RuleSet, clobbers: &mut AsmClobbers) -> bool {
    // Both compilers take a `%` or `#` before the name.
    let name = name
        .strip_prefix('%')
        .or_else(|| name.strip_prefix('#'))
        .unwrap_or(name);
    if name.starts_with(|first: char| first.is_ascii_digit()) {
        return numbered_clobber(name, rules, clobbers);
    }
    if rules == RuleSet::Clang && clang_unallocated(name) {
        return true;
    }
    match name {
        | "memory" => clobbers.memory = true,
        | "cc" | "flags" | "eflags" | "rflags" | "dirflag" | "fpsr" | "fpcr" | "mxcsr" =>
            clobbers.flags = true,
        | "st" => clobbers.x87 |= 1,
        | _ =>
            if let Some(register) = general(name) {
                clobbers.general |= 1 << register;
            } else if let Some(register) = numbered(name, &["xmm", "ymm", "zmm"], 32) {
                clobbers.sse |= 1 << register;
            } else if let Some(register) = numbered(name, &["mm"], 8) {
                clobbers.mmx |= 1 << register;
            } else if let Some(register) = numbered(name, &["k"], 8) {
                clobbers.mask |= 1 << register;
            } else if let Some(register) = name
                .strip_prefix("st(")
                .and_then(|rest| rest.strip_suffix(')'))
                .filter(|number| number.len() == 1)
                .and_then(|number| number.parse::<u32>().ok())
                .filter(|&register| register < 8)
            {
                clobbers.x87 |= 1 << register;
            } else {
                return false;
            },
    }
    true
}

/// What a register of a compiler's x86 register table is, for a clobber.
#[derive(Clone, Copy)]
enum TableEntry {
    /// The general registers in GCC's order (`ax`, `dx`, `cx`, `bx`, `si`,
    /// `di`, `bp`, `sp`), then `r8`-`r15`, by hardware encoding.
    General(u32),
    /// `st`, `st(1)`-`st(7)`.
    X87(u32),
    /// `flags`, `fpsr`, `fpcr`, `dirflag`.
    Flags,
    /// `xmm`, `ymm` or `zmm` N.
    Sse(u32),
    /// `mm0`-`mm7`.
    Mmx(u32),
    /// `k0`-`k7`.
    Mask(u32),
    /// A register no clobber by name reaches either (`argp`, `frame`,
    /// control, debug, bound and tile registers, `r16`-`r31`).
    Unnamed,
}

/// The register at `index` of the compiler's x86 register table: GCC
/// 14's `REGISTER_NAMES` (`gcc/config/i386/i386.h`) or Clang 23's
/// `GCCRegNames` (`clang/lib/Basic/Targets/X86.cpp`), which share the first
/// eighteen entries.
fn table_entry(index: u32, rules: RuleSet) -> Option<TableEntry> {
    const GENERAL: [u32; 8] = [0, 2, 1, 3, 6, 7, 5, 4];
    let entry = match (rules, index) {
        | (_, 0..8) => TableEntry::General(GENERAL[index as usize]),
        | (_, 8..16) => TableEntry::X87(index - 8),
        // `argp`; GCC's `frame` and APX registers; Clang's `frame` and its
        // control, debug, bound, tile and APX registers.
        | (_, 16) | (RuleSet::Gcc, 19 | 76..92) | (RuleSet::Clang, 21 | 142..181) =>
            TableEntry::Unnamed,
        // `flags`; GCC's `fpsr`; Clang's `fpcr`, `fpsr` and `dirflag`.
        | (_, 17) | (RuleSet::Gcc, 18) | (RuleSet::Clang, 18..21) => TableEntry::Flags,
        // GCC: `xmm0`-`xmm7`, `mm0`-`mm7`, `r8`-`r15`, `xmm8`-`xmm31`,
        // `k0`-`k7`.
        | (RuleSet::Gcc, 20..28) => TableEntry::Sse(index - 20),
        | (RuleSet::Gcc, 28..36) => TableEntry::Mmx(index - 28),
        | (RuleSet::Gcc, 36..44) => TableEntry::General(index - 28),
        | (RuleSet::Gcc, 44..68) => TableEntry::Sse(index - 36),
        | (RuleSet::Gcc, 68..76) => TableEntry::Mask(index - 68),
        // Clang: `xmm0`-`xmm7`, `mm0`-`mm7`, `r8`-`r15`, `xmm8`-`xmm15`,
        // `ymm0`-`ymm15` and `xmm16`-`xmm31`, `ymm16`-`ymm31`,
        // `zmm0`-`zmm31`, `k0`-`k7`.
        | (RuleSet::Clang, 22..30) => TableEntry::Sse(index - 22),
        | (RuleSet::Clang, 30..38) => TableEntry::Mmx(index - 30),
        | (RuleSet::Clang, 38..46) => TableEntry::General(index - 30),
        | (RuleSet::Clang, 46..54) => TableEntry::Sse(index - 38),
        | (RuleSet::Clang, 54..86) => TableEntry::Sse(index - 54),
        | (RuleSet::Clang, 86..102) => TableEntry::Sse(index - 70),
        | (RuleSet::Clang, 102..134) => TableEntry::Sse(index - 102),
        | (RuleSet::Clang, 134..142) => TableEntry::Mask(index - 134),
        | _ => return None,
    };
    Some(entry)
}

/// Adds the clobber a register number names (mbedTLS's `"0"`, `%rax`).
/// GCC reads the digits in decimal; Clang reads the number in the radix its
/// prefix gives (`0x`, `0b`, `0o`, or a leading `0` for octal), as LLVM's
/// `StringRef::getAsInteger(0, ...)` does. A number past the table, or one
/// that names a register no clobber name reaches, is no register.
fn numbered_clobber(name: &str, rules: RuleSet, clobbers: &mut AsmClobbers) -> bool {
    let number = match rules {
        | RuleSet::Gcc => name
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| name.parse::<u32>().ok())
            .flatten(),
        | RuleSet::Clang => {
            let (digits, radix) = match name.get(..2) {
                | Some("0x" | "0X") => (&name[2..], 16),
                | Some("0b" | "0B") => (&name[2..], 2),
                | Some("0o" | "0O") => (&name[2..], 8),
                | _ if name.len() > 1 && name.starts_with('0') => (&name[1..], 8),
                | _ => (name, 10),
            };
            (!digits.is_empty() && !digits.starts_with(['+', '-']))
                .then(|| u32::from_str_radix(digits, radix).ok())
                .flatten()
        },
    };
    match number.and_then(|number| table_entry(number, rules)) {
        | Some(TableEntry::General(register)) => clobbers.general |= 1 << register,
        | Some(TableEntry::X87(register)) => clobbers.x87 |= 1 << register,
        | Some(TableEntry::Flags) => clobbers.flags = true,
        | Some(TableEntry::Sse(register)) => clobbers.sse |= 1 << register,
        | Some(TableEntry::Mmx(register)) => clobbers.mmx |= 1 << register,
        | Some(TableEntry::Mask(register)) => clobbers.mask |= 1 << register,
        // Clang takes the registers its code never allocates and the
        // pseudo-registers as clobbers that change nothing; GCC refuses them.
        | Some(TableEntry::Unnamed) => return rules == RuleSet::Clang,
        | None => return false,
    }
    true
}

/// Clang's register names that no code it generates allocates (`argp`,
/// `frame`, the control, debug, bound and tile registers, and APX's `r16`
/// to `r31`): a clobber of one changes nothing (`GCCRegNames` in
/// `clang/lib/Basic/Targets/X86.cpp`).
fn clang_unallocated(name: &str) -> bool {
    matches!(
        name,
        "argp"
            | "frame"
            | "cr0"
            | "cr2"
            | "cr3"
            | "cr4"
            | "cr8"
            | "dr0"
            | "dr1"
            | "dr2"
            | "dr3"
            | "dr6"
            | "dr7"
    ) || numbered(name, &["bnd"], 4).is_some()
        || numbered(name, &["tmm"], 8).is_some()
        || numbered(name, &["r"], 32).is_some_and(|register| register >= 16)
}

/// The hardware encoding of a general register named at any width.
pub(super) fn general(name: &str) -> Option<u32> {
    const LEGACY: [[&str; 5]; 8] = [
        ["rax", "eax", "ax", "al", "ah"],
        ["rcx", "ecx", "cx", "cl", "ch"],
        ["rdx", "edx", "dx", "dl", "dh"],
        ["rbx", "ebx", "bx", "bl", "bh"],
        ["rsp", "esp", "sp", "spl", ""],
        ["rbp", "ebp", "bp", "bpl", ""],
        ["rsi", "esi", "si", "sil", ""],
        ["rdi", "edi", "di", "dil", ""],
    ];
    if let Some(register) = LEGACY
        .iter()
        .position(|names| !name.is_empty() && names.contains(&name))
    {
        return u32::try_from(register).ok();
    }
    let number = name.strip_prefix('r')?;
    let number = ["d", "w", "b", "l"]
        .iter()
        .find_map(|suffix| number.strip_suffix(suffix))
        .unwrap_or(number);
    let register: u32 = number.parse().ok()?;
    ((8..16).contains(&register) && !number.starts_with('0')).then_some(register)
}

/// The number of a register named `prefix` and a decimal below `count`.
/// The bytes an SSE register's name spells: 16 for `xmm`, 32 for `ymm`,
/// 64 for `zmm`.
fn sse_bytes(name: &str) -> u8 {
    match name.as_bytes().first() {
        | Some(b'y') => 32,
        | Some(b'z') => 64,
        | _ => 16,
    }
}

fn numbered(name: &str, prefixes: &[&str], count: u32) -> Option<u32> {
    let number = prefixes
        .iter()
        .find_map(|prefix| name.strip_prefix(prefix))?;
    if number.is_empty() || (number.len() > 1 && number.starts_with('0')) {
        return None;
    }
    let register: u32 = number.parse().ok()?;
    (register < count).then_some(register)
}
