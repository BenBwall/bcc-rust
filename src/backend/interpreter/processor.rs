//! The processor the interpreter models, which a program asks about through
//! CPUID, `xgetbv` and libgcc's or compiler-rt's `__cpu_model`: baseline
//! x86-64 with the instructions the interpreter computes, whether as named
//! instructions (`intrinsics.rs`) or as the plain C of bcc's headers: SSE to
//! SSE4.2 with POPCNT, AVX, AVX2, FMA, F16C, AES, PCLMULQDQ, BMI, BMI2,
//! LZCNT, MOVBE, ADX and SHA, with the operating system's XCR0 enabling the
//! x87, SSE and AVX state (OSXSAVE, so that `xgetbv` reads it), and CLFLUSH,
//! which has no cache to flush here. Every feature it reports names
//! instructions the interpreter executes: it lacks RDRAND and RDSEED, which
//! no deterministic run can give a number for, AVX-512, and the features
//! whose instructions bcc writes as inline assembly the interpreter does not
//! run: FSGSBASE, RDPID, CLFLUSHOPT, CLWB, RDTSCP, and FXSR and XSAVE, whose
//! `fxsave` and `xsave` would write a register state the interpreter does
//! not keep. So it reports neither FXSR, which every x86-64 processor has,
//! nor XSAVE, which OSXSAVE implies on a real one: no real processor answers
//! as this one does, but a program that checks before it saves the state
//! takes its other path, and one that does not stops by the instruction's
//! name. LAHF/SAHF, CMPXCHG8B, CMPXCHG16B and CMOV have no intrinsic; the
//! interpreter executes what compiled code would do with them.
//!
//! The rule for AVX-512 and its kin (VPCLMULQDQ, VAES, GFNI, AVX-VNNI): the
//! model advertises a family only once the interpreter executes every
//! intrinsic Intel defines for it. bcc's headers give only part of each
//! family so far (`docs/design/avx512.md`: no embedded rounding, gathers or
//! scatters), so the model reports none of them, and a program that checks
//! takes its other path. The parts bcc's headers do give are plain C that
//! the interpreter executes exactly, so code compiled with `-mavx512f` (or a
//! `target` attribute) that calls them without checking runs; the opmask and
//! ZMM state in XCR0 (bits 5 to 7) stays clear, as on a processor without
//! AVX-512.
//!
//! Every answer comes from [`FEATURES`]: CPUID's leaves ([`cpuid`]), the
//! bits of `__cpu_model` and `__cpu_features2` that `__builtin_cpu_supports`
//! reads ([`cpu_model`]), so that the two agree, and XCR0 ([`XCR0`]). The
//! vendor is none a library knows (`BccInterpret`), so `__builtin_cpu_is`
//! names no processor, family or model.
//!
//! A function GNU `target_clones` makes versions of runs the version its
//! resolver chooses by these answers, as on a real processor: the resolver
//! is ordinary code (`lowering/multiversion.rs`) that the interpreter runs
//! before the constructors, as for any GNU indirect function, and reads
//! `__cpu_model` in the compiler's order. So of `avx2`, `sse4.2` and
//! `default` the `avx2` version runs, of `avx512f` and `default` the
//! default, and of `fma4` (an AMD feature) and `default` the default. A
//! function Clang's `target` attribute multiversions runs the version its
//! resolver (`lowering/target_versions.rs`) chooses by the same answers, in
//! Clang's priority: no `arch=` version, as `__cpu_model` names no
//! processor, and of `avx2` and `sse4.2,popcnt` the `avx2` one. A program
//! that defines `__cpu_model`, `__cpu_features2` and `__cpu_indicator_init`
//! itself describes another processor, which the resolver then reads.
//!
//! Intel SDM Vol. 2A, "CPUID—CPU Identification"; Vol. 1, §13.3. GCC's
//! `common/config/i386/cpuinfo.h`, which libgcc's `__cpu_indicator_init`
//! and compiler-rt's agree with for these features.

use super::{
    Machine,
    trap::{
        Fault,
        Unsupported,
    },
    value::RuntimeValue,
};
use crate::ir::{
    Align,
    AsmConstraint,
    AsmTemplatePiece,
    InlineAsm,
    Type,
    Value,
    asm_template_pieces,
};

/// XCR0 as `xgetbv` with index 0 reads it: the operating system manages the
/// x87, SSE and AVX state (bits 0, 1 and 2), the registers whose
/// instructions the interpreter computes. Another register, which a
/// processor may lack, stops the run as unsupported.
/// Intel SDM Vol. 1, §13.3, "Enabling the XSAVE Feature Set and
/// XSAVE-Enabled Features".
pub(super) const XCR0: u128 = 0b111;

/// A register of CPUID's result that reports features, by its place in
/// the result (EAX, which reports none, is 0).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Register {
    Ebx = 1,
    Ecx = 2,
    Edx = 3,
}

/// The features: the name `__builtin_cpu_supports` gives one, if it gives
/// one, and where CPUID reports it, as leaf, register and bit.
const FEATURES: &[(Option<&str>, u32, Register, u8)] = &[
    (None, 1, Register::Edx, 0),                       // FPU
    (None, 1, Register::Edx, 4),                       // TSC
    (Some("cmpxchg8b"), 1, Register::Edx, 8),          // CX8
    (Some("cmov"), 1, Register::Edx, 15),              // CMOV
    (None, 1, Register::Edx, 19),                      // CLFSH
    (Some("mmx"), 1, Register::Edx, 23),               // MMX
    (Some("sse"), 1, Register::Edx, 25),               // SSE
    (Some("sse2"), 1, Register::Edx, 26),              // SSE2
    (Some("sse3"), 1, Register::Ecx, 0),               // SSE3
    (Some("pclmul"), 1, Register::Ecx, 1),             // PCLMULQDQ
    (Some("ssse3"), 1, Register::Ecx, 9),              // SSSE3
    (Some("fma"), 1, Register::Ecx, 12),               // FMA
    (Some("cmpxchg16b"), 1, Register::Ecx, 13),        // CMPXCHG16B
    (Some("sse4.1"), 1, Register::Ecx, 19),            // SSE4.1
    (Some("sse4.2"), 1, Register::Ecx, 20),            // SSE4.2
    (Some("movbe"), 1, Register::Ecx, 22),             // MOVBE
    (Some("popcnt"), 1, Register::Ecx, 23),            // POPCNT
    (Some("aes"), 1, Register::Ecx, 25),               // AES
    (Some("osxsave"), 1, Register::Ecx, 27),           // OSXSAVE
    (Some("avx"), 1, Register::Ecx, 28),               // AVX
    (Some("f16c"), 1, Register::Ecx, 29),              // F16C
    (Some("bmi"), 7, Register::Ebx, 3),                // BMI1
    (Some("avx2"), 7, Register::Ebx, 5),               // AVX2
    (Some("bmi2"), 7, Register::Ebx, 8),               // BMI2
    (Some("adx"), 7, Register::Ebx, 19),               // ADX
    (Some("sha"), 7, Register::Ebx, 29),               // SHA
    (Some("lahf_lm"), EXTENDED + 1, Register::Ecx, 0), // LAHF-SAHF
    (Some("lzcnt"), EXTENDED + 1, Register::Ecx, 5),   // LZCNT
    (Some("lm"), EXTENDED + 1, Register::Edx, 29),     // Intel 64
];

/// The names `__builtin_cpu_supports` gives the levels the features make up:
/// everything x86-64-v3 asks for is here, and nothing of v4.
const LEVELS: [&str; 3] = ["x86-64", "x86-64-v2", "x86-64-v3"];

/// The first extended leaf.
const EXTENDED: u32 = 0x8000_0000;

/// The vendor, as leaf 0 gives it in EBX, EDX and ECX.
const VENDOR: &[u8; 12] = b"BccInterpret";

/// The brand string of leaves 0x80000002 to 0x80000004.
const BRAND: &[u8; 48] = b"bcc interpreter's modeled x86-64 processor\0\0\0\0\0\0";

/// The highest basic and extended leaves.
const MAX_LEAF: u32 = 7;
const MAX_EXTENDED_LEAF: u32 = EXTENDED + 4;

/// CPUID with `leaf` in EAX and `subleaf` in ECX: EAX, EBX, ECX and EDX. A
/// leaf beyond the highest gives zeros, as AMD's processors answer.
pub(super) fn cpuid(leaf: u32, subleaf: u32) -> [u32; 4] {
    let features = |leaf: u32| {
        let mut registers = [0_u32; 4];
        for &(_, at, register, bit) in FEATURES {
            if at == leaf {
                registers[register as usize] |= 1 << bit;
            }
        }
        registers
    };
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().expect("four bytes"));
    match leaf {
        | 0 => [
            MAX_LEAF,
            word(&VENDOR[0..4]),
            word(&VENDOR[8..12]),
            word(&VENDOR[4..8]),
        ],
        // Family, model and stepping 0; CLFLUSH's line of 8 quadwords; one
        // logical processor.
        | 1 => {
            let [_, _, ecx, edx] = features(1);
            [0, 0x0001_0800, ecx, edx]
        },
        | 7 if subleaf == 0 => features(7),
        | EXTENDED => [MAX_EXTENDED_LEAF, 0, 0, 0],
        | 0x8000_0001 => features(leaf),
        | 0x8000_0002..=0x8000_0004 => {
            let at = 16 * (leaf - 0x8000_0002) as usize;
            let part = &BRAND[at..at + 16];
            [0, 4, 8, 12].map(|offset| word(&part[offset..offset + 4]))
        },
        | _ => [0; 4],
    }
}

/// The bits of the features and levels whose `__builtin_cpu_supports` name
/// the claimed compiler gives (`target::cpu_model`). The modeled features
/// have one bit in both GCC and Clang, which a unit test checks.
fn cpu_model_bits() -> impl Iterator<Item = u8> {
    FEATURES
        .iter()
        .filter_map(|&(name, ..)| name)
        .chain(LEVELS)
        .filter_map(|name| {
            crate::target::cpu_feature_bit(name, false)
                .or_else(|| crate::target::cpu_feature_bit(name, true))
        })
}

/// libgcc's and compiler-rt's `__cpu_model` (vendor, type, subtype and the
/// first 32 feature bits) followed by `__cpu_features2` (the rest), as
/// their `__cpu_indicator_init` fills them for this processor. The vendor
/// is `VENDOR_OTHER`, 3 in both.
fn cpu_model() -> ([u8; 16], [u8; 16]) {
    let mut model = [0_u8; 16];
    // compiler-rt's has 12 bytes, libgcc's more; bit 127 is the last either
    // names.
    let mut rest = [0_u8; 16];
    model[0..4].copy_from_slice(&3_u32.to_le_bytes());
    for bit in cpu_model_bits() {
        let (bytes, bit) = if bit < 32 {
            (&mut model[12..], bit)
        } else {
            (&mut rest[..], bit - 32)
        };
        if let Some(byte) = bytes.get_mut(usize::from(bit / 8)) {
            *byte |= 1 << (bit % 8);
        }
    }
    (model, rest)
}

/// An instruction of the modeled processor that a program writes as inline
/// assembly, which the interpreter runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Instruction {
    /// CPUID, and the operand `<cpuid.h>`'s x86-64 form swaps with `%rbx`
    /// around it, which then receives EBX.
    Cpuid(Option<usize>),
    Xgetbv,
    /// CLFLUSH of the byte operand `N` addresses: no cache to flush.
    Clflush(usize),
}

impl Machine<'_, '_, '_> {
    /// Runs inline assembly `asm`, with operand values `args`, when its
    /// template is one instruction the interpreter runs on the modeled
    /// processor, and each operand the instruction reads or writes stands in
    /// a register it uses, as `<cpuid.h>`'s macros and programs' own `asm`
    /// write them; inputs it does not read are left alone. Returns whether
    /// it ran. CPUID reads EAX and ECX and writes EAX, EBX, ECX and EDX,
    /// zero-extended; `xgetbv` reads ECX, whose only register here is XCR0,
    /// and writes EDX:EAX; CLFLUSH checks that its byte exists.
    /// Intel SDM Vol. 2A, "CPUID", "CLFLUSH"; Vol. 2C, "XGETBV".
    pub(super) fn modeled_asm(
        &mut self,
        asm: &InlineAsm<'_>,
        args: &[Value],
    ) -> Result<bool, Fault> {
        let Some(instruction) = recognize(asm.template) else {
            return Ok(false);
        };
        if let Instruction::Clflush(operand) = instruction {
            if asm.output_count() != 0
                || asm.operands.get(operand).map(|operand| operand.constraint)
                    != Some(AsmConstraint::Memory)
            {
                return Ok(false);
            }
            let at = self.value(args[operand]);
            _ = self.memory.load(Type::I8, at, Align::BYTE)?;
            return Ok(true);
        }
        let ebx_operand = match instruction {
            | Instruction::Cpuid(swapped) => swapped,
            | _ => None,
        };
        let mut registers = [None; 4];
        let mut inputs = [0_u32; 4];
        let mut poison = false;
        for (index, (operand, &arg)) in asm.operands.iter().zip(args).enumerate() {
            let register = if ebx_operand == Some(index) && operand.output {
                Some(1)
            } else {
                operand_register(asm, index)
            };
            if operand.output {
                let Some(register) = register else {
                    return Ok(false);
                };
                registers[register] = Some(index);
                continue;
            }
            // An input in no register the instruction reads, such as an
            // unused immediate, changes nothing.
            let Some(register) = register else {
                continue;
            };
            match self.value(arg) {
                | RuntimeValue::Int(bits) => inputs[register] = low_word(bits, 0),
                | _ => poison = true,
            }
        }
        let [eax, _, ecx, _] = inputs;
        let results = match instruction {
            | Instruction::Xgetbv if ecx == 0 => [low_word(XCR0, 0), 0, 0, low_word(XCR0, 1)],
            | Instruction::Xgetbv => return Err(Fault::Unsupported(Unsupported::InlineAsm)),
            | _ => cpuid(eax, ecx),
        };
        for (register, operand) in registers.into_iter().enumerate() {
            let Some(index) = operand else {
                continue;
            };
            let ty = asm.operands[index].ty;
            let value = if poison {
                RuntimeValue::Poison
            } else {
                RuntimeValue::int(ty, u128::from(results[register]))
            };
            let at = self.value(args[index]);
            self.memory.store(ty, value, at, Align::BYTE)?;
        }
        Ok(true)
    }
}

/// Word `index` (of 32 bits, from the least significant) of `bits`.
fn low_word(bits: u128, index: usize) -> u32 {
    let bytes = bits.to_le_bytes();
    u32::from_le_bytes(
        bytes[4 * index..4 * index + 4]
            .try_into()
            .expect("four bytes"),
    )
}

/// A token of an assembly template: a word (mnemonic or register), an
/// operand reference, a comma, or the end of an instruction.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Token<'t> {
    Word(&'t str),
    Operand(usize),
    Comma,
    End,
}

/// The most tokens a recognized template has.
const MOST_TOKENS: usize = 16;

/// The tokens of `template`, in the AT&T alternative of each dialect
/// group, without `#` and `/* */` comments or empty instructions; `None`
/// for a malformed template or one too long to be an instruction this
/// file recognizes.
fn tokens(template: &str) -> Option<([Token<'_>; MOST_TOKENS], usize)> {
    let mut tokens = [Token::End; MOST_TOKENS];
    let mut count = 0;
    let (mut alternative, mut line_comment, mut block_comment) = (0, false, false);
    for piece in asm_template_pieces(template) {
        match piece.ok()? {
            | AsmTemplatePiece::DialectOpen | AsmTemplatePiece::DialectClose => alternative = 0,
            | AsmTemplatePiece::DialectNext => alternative += 1,
            | _ if alternative != 0 || line_comment || block_comment => {},
            | AsmTemplatePiece::Operand { operand, .. } => push(
                &mut tokens,
                &mut count,
                Token::Operand(usize::try_from(operand).ok()?),
            )?,
            | AsmTemplatePiece::UniqueId => return None,
            | AsmTemplatePiece::Text(text) => {
                let mut rest = text;
                while let Some(first) = rest.chars().next() {
                    if line_comment {
                        if first == '\n' {
                            line_comment = false;
                            push(&mut tokens, &mut count, Token::End)?;
                        }
                        rest = &rest[first.len_utf8()..];
                    } else if block_comment {
                        match rest.find("*/") {
                            | Some(end) => {
                                block_comment = false;
                                rest = &rest[end + 2..];
                            },
                            | None => rest = "",
                        }
                    } else if first == '#' {
                        line_comment = true;
                    } else if rest.starts_with("/*") {
                        block_comment = true;
                        rest = &rest[2..];
                    } else if first == '\n' || first == ';' {
                        push(&mut tokens, &mut count, Token::End)?;
                        rest = &rest[1..];
                    } else if first == ',' {
                        push(&mut tokens, &mut count, Token::Comma)?;
                        rest = &rest[1..];
                    } else if first.is_whitespace() {
                        rest = &rest[first.len_utf8()..];
                    } else {
                        let end = rest
                            .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '#' | '/'))
                            .unwrap_or(rest.len())
                            .max(first.len_utf8());
                        push(&mut tokens, &mut count, Token::Word(&rest[..end]))?;
                        rest = &rest[end..];
                    }
                }
                // A line comment ends at the template's new-line, not at a
                // piece's end.
            },
        }
    }
    while count > 0 && tokens[count - 1] == Token::End {
        count -= 1;
    }
    Some((tokens, count))
}

/// Appends `token` to the `count` tokens of `tokens`: instructions are
/// separated by one end, and none leads. `None` when they are full.
fn push<'t>(
    tokens: &mut [Token<'t>; MOST_TOKENS],
    count: &mut usize,
    token: Token<'t>,
) -> Option<()> {
    if token == Token::End && (*count == 0 || tokens[*count - 1] == Token::End) {
        return Some(());
    }
    *tokens.get_mut(*count)? = token;
    *count += 1;
    Some(())
}

/// The instruction `template` runs: `cpuid`, `xgetbv`, `clflush $N`, or
/// CPUID as `<cpuid.h>` writes it on x86-64, which swaps `%rbx` with an
/// operand around it (`xchg %rbx, $N`, in either order, both times alike),
/// so that the operand receives EBX and `%rbx` keeps its value.
fn recognize(template: &str) -> Option<Instruction> {
    let (tokens, count) = tokens(template)?;
    let is = |token: Token<'_>, word: &str| matches!(token, Token::Word(text) if text.eq_ignore_ascii_case(word));
    let swap = |token: Token<'_>| is(token, "xchg") || is(token, "xchgq");
    match tokens[..count] {
        | [one] if is(one, "cpuid") => Some(Instruction::Cpuid(None)),
        | [one] if is(one, "xgetbv") => Some(Instruction::Xgetbv),
        | [one, Token::Operand(operand)] if is(one, "clflush") =>
            Some(Instruction::Clflush(operand)),
        | [
            first,
            left,
            Token::Comma,
            right,
            Token::End,
            middle,
            Token::End,
            last,
            again_left,
            Token::Comma,
            again_right,
        ] if swap(first)
            && swap(last)
            && is(middle, "cpuid")
            && (left, right) == (again_left, again_right) =>
        {
            let operand = match (left, right) {
                | (Token::Operand(operand), other) | (other, Token::Operand(operand))
                    if is(other, "%rbx") =>
                    operand,
                | _ => return None,
            };
            Some(Instruction::Cpuid(Some(operand)))
        },
        | _ => None,
    }
}

/// The register of CPUID's result order (EAX, EBX, ECX, EDX) operand
/// `index` of `asm` stands in, through the output an input is tied to;
/// `None` for any other place.
fn operand_register(asm: &InlineAsm<'_>, index: usize) -> Option<usize> {
    let constraint = match asm.operands.get(index)?.constraint {
        | AsmConstraint::Tied(output) =>
            asm.operands.get(usize::try_from(output).ok()?)?.constraint,
        | constraint => constraint,
    };
    // The mask's bits are hardware encodings: `%rax` 0, `%rcx` 1, `%rdx` 2
    // and `%rbx` 3.
    match constraint {
        | AsmConstraint::General(0b0001) => Some(0),
        | AsmConstraint::General(0b1000) => Some(1),
        | AsmConstraint::General(0b0010) => Some(2),
        | AsmConstraint::General(0b0100) => Some(3),
        | _ => None,
    }
}

/// The bytes of the runtime library's processor object `name`, `__cpu_model`
/// or `__cpu_features2`, for an object the module declares and does not
/// define: as many as the object has, the rest zero.
pub(super) fn runtime_object(name: &str) -> Option<[u8; 16]> {
    let (model, rest) = cpu_model();
    match name {
        | "__cpu_model" => Some(model),
        | "__cpu_features2" => Some(rest),
        | _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FEATURES,
        LEVELS,
        cpu_model,
        cpuid,
    };

    /// Each modeled feature has the same `__cpu_model` bit in GCC and
    /// Clang, wherever both name it, and no other feature of either
    /// compiler has that bit, so one `__cpu_model` serves both identities.
    #[test]
    fn modeled_features_have_one_bit_in_both_compilers() {
        let names = FEATURES.iter().filter_map(|&(name, ..)| name).chain(LEVELS);
        for name in names {
            let gcc = crate::target::cpu_feature_bit(name, false);
            let clang = crate::target::cpu_feature_bit(name, true);
            assert!(gcc.is_some() || clang.is_some(), "{name} names a feature");
            if let (Some(gcc), Some(clang)) = (gcc, clang) {
                assert_eq!(gcc, clang, "{name}");
            }
        }
    }

    /// What `__cpu_model` says agrees with CPUID: AVX2 and SHA are there,
    /// RDRAND and AVX-512 are not, in both.
    #[test]
    fn cpu_model_agrees_with_cpuid() {
        let (model, rest) = cpu_model();
        let bit = |name: &str| {
            let bit = crate::target::cpu_feature_bit(name, true).expect("a feature");
            if bit < 32 {
                model[12 + usize::from(bit / 8)] >> (bit % 8) & 1 == 1
            } else {
                rest[usize::from((bit - 32) / 8)] >> ((bit - 32) % 8) & 1 == 1
            }
        };
        let leaf1 = cpuid(1, 0);
        let leaf7 = cpuid(7, 0);
        assert!(bit("avx2") && leaf7[1] >> 5 & 1 == 1);
        assert!(bit("sha") && leaf7[1] >> 29 & 1 == 1);
        assert!(bit("x86-64-v3") && !bit("x86-64-v4"));
        assert!(!bit("rdrnd") && leaf1[2] >> 30 & 1 == 0);
        assert!(!bit("rdseed") && leaf7[1] >> 18 & 1 == 0);
        assert!(!bit("avx512f") && leaf7[1] >> 16 & 1 == 0);
        assert!(bit("avx") && leaf1[2] >> 27 & 1 == 1);
    }

    #[test]
    fn cpuid_templates_are_recognized() {
        use super::{
            Instruction,
            recognize,
        };
        assert_eq!(recognize("cpuid"), Some(Instruction::Cpuid(None)));
        assert_eq!(
            recognize("cpuid # identify"),
            Some(Instruction::Cpuid(None))
        );
        assert_eq!(
            recognize("/* leaf */ CPUID\n\t"),
            Some(Instruction::Cpuid(None))
        );
        assert_eq!(
            recognize("  xchgq  %rbx,${1:q}\n  cpuid\n  xchgq  %rbx,${1:q}"),
            Some(Instruction::Cpuid(Some(1)))
        );
        assert_eq!(
            recognize("$(xchg %rbx, $2$|xchg rbx, $2$); cpuid; xchg %rbx, $2"),
            Some(Instruction::Cpuid(Some(2)))
        );
        assert_eq!(recognize(" xgetbv "), Some(Instruction::Xgetbv));
        assert_eq!(recognize("clflush $0"), Some(Instruction::Clflush(0)));
        assert_eq!(recognize("cpuid\nnop"), None);
        assert_eq!(recognize("nop # cpuid"), None);
        assert_eq!(
            recognize("xchgq %rbx,${1:q}\ncpuid\nxchgq %rbx,${2:q}"),
            None
        );
    }

    #[test]
    fn leaf_zero_names_the_vendor() {
        let [max, ebx, ecx, edx] = cpuid(0, 0);
        let mut vendor = [0_u8; 12];
        vendor[0..4].copy_from_slice(&ebx.to_le_bytes());
        vendor[4..8].copy_from_slice(&edx.to_le_bytes());
        vendor[8..12].copy_from_slice(&ecx.to_le_bytes());
        assert_eq!(&vendor, b"BccInterpret");
        assert_eq!(max, 7);
        assert_eq!(cpuid(0x8000_0000, 0)[0], 0x8000_0004);
    }
}
