//! Landing pads on the native back end (`-fexceptions`): the call-site
//! table and personality each function with a landing pad names, the
//! registers a pad is entered with, `resume`, and the refusals where there
//! are no ELF unwind tables. Every listing here also goes through the
//! direct ELF writer, whose object must equal the pinned clang assembler's
//! byte for byte ([`super::object::equivalent`]).

use super::{
    assembly,
    assembly_with,
    check_corrupted,
    function_text,
    object::equivalent,
    programs::PROGRAMS,
    refusal,
    spilled,
};
use crate::{
    backend::native::emit_assembly_with,
    configuration::CompilerConfiguration,
    headers::HeaderSearch,
    ir::Profile,
    lowering::tests::programs::PROGRAMS as LOWERING_PROGRAMS,
    optimizer::OptimizerOptions,
    pipeline::{
        analyze_translation_unit,
        lower_translation_unit,
        parse_translation_unit,
    },
    target::{
        CodeOptions,
        Hardening,
        Relocation,
        StackProtector,
        Target,
    },
    translation_phases::Context,
    util::bump::Bump,
};

/// A guarded call with a value live into its pad (`v0`, an argument of
/// the unwind edge), a dozen values live across it on the normal path, a
/// second guarded call into the same pad, and an unguarded call between.
const GUARDED: &str = "abi lowered
function @may_unwind(i64) external
function @quiet(i64) external
function @cleanup(i64) external

function @f(i64) -> i64 external {
block0(v0: i64):
    v1 = iconst.i64 3
    v2 = imul.i64 v0, v1
    v3 = iadd.i64 v2, v1
    v4 = imul.i64 v3, v1
    v5 = iadd.i64 v4, v0
    v6 = imul.i64 v5, v1
    v7 = iadd.i64 v6, v2
    v8 = imul.i64 v7, v3
    v9 = iadd.i64 v8, v4
    v10 = imul.i64 v9, v5
    v11 = iadd.i64 v10, v6
    v12 = imul.i64 v11, v7
    call @may_unwind(v2)
    try block1, unwind block3(v0)
block1:
    call @quiet(v3)
    call @may_unwind(v4)
    try block2, unwind block3(v5)
block2:
    v13 = iadd.i64 v2, v3
    v14 = iadd.i64 v13, v4
    v15 = iadd.i64 v14, v5
    v16 = iadd.i64 v15, v6
    v17 = iadd.i64 v16, v7
    v18 = iadd.i64 v17, v8
    v19 = iadd.i64 v18, v9
    v20 = iadd.i64 v19, v10
    v21 = iadd.i64 v20, v11
    v22 = iadd.i64 v21, v12
    return v22
block3(v23: i64):
    v24 = landing_pad
    call @cleanup(v23)
    resume v24
}
";

#[test]
fn a_function_with_landing_pads_names_its_personality_and_call_sites() {
    let text = assembly(GUARDED, Target::LinuxGnu);
    let f = function_text(&text, "f");
    assert!(
        f.contains(
            "\t.cfi_personality 0x9b, DW.ref.__gcc_personality_v0\n\t.cfi_lsda 0x1b, .LLSDA"
        ),
        "{f}"
    );
    // Every call has labels around it; the two guarded calls name the pad.
    assert_eq!(f.matches("callq").count(), 5, "{f}");
    assert_eq!(f.matches(":\n\tcallq").count(), 5, "{f}");
    assert!(f.contains("callq\t_Unwind_Resume"), "{f}");
    let table = &text[text.find(".gcc_except_table").expect("an LSDA")..];
    assert!(
        table.starts_with(".gcc_except_table,\"a\",@progbits\n\t.p2align\t2\n.LLSDA"),
        "{table}"
    );
    // No landing-pad base, no type table, ULEB128 call sites.
    assert!(
        table.contains(":\n\t.byte\t255\n\t.byte\t255\n\t.byte\t1\n\t.uleb128\t.LLSDACSE"),
        "{table}"
    );
    // `may_unwind`, `quiet`, `may_unwind`, `cleanup` and `_Unwind_Resume`:
    // a record each, the two guarded ones to the pad.
    assert_eq!(table.matches("\t.uleb128\t.LEHB").count(), 5, "{table}");
    assert_eq!(table.matches("\t.uleb128\t.LBB").count(), 2, "{table}");
    assert!(text.contains("DW.ref.__gcc_personality_v0:\n\t.quad\t__gcc_personality_v0"));
    assert!(text.contains(",\"awG\",@progbits,DW.ref.__gcc_personality_v0,comdat"));
}

#[test]
fn fixed_position_code_names_the_personality_by_its_address() {
    let code = CodeOptions {
        relocation: Some(Relocation::Static),
        ..CodeOptions::default()
    };
    let text = assembly_with(GUARDED, Target::LinuxGnu, code);
    assert!(
        text.contains("\t.cfi_personality 0x3, __gcc_personality_v0\n\t.cfi_lsda 0x3, .LLSDA"),
        "{text}"
    );
    assert!(!text.contains("DW.ref"), "{text}");
    let shared = CodeOptions {
        relocation: Relocation::parse("-fPIC"),
        ..CodeOptions::default()
    };
    let text = assembly_with(GUARDED, Target::LinuxGnu, shared);
    assert!(text.contains("callq\t_Unwind_Resume@PLT"), "{text}");
    assert!(text.contains(".cfi_personality 0x9b"), "{text}");
}

/// With every value in a slot the pad still finds its arguments, and the
/// allocation checker, which starts the pad from the state right after the
/// guarded call, accepts both allocations.
#[test]
fn every_allocation_of_a_pad_live_value_survives_the_call() {
    let text = spilled(GUARDED, Target::LinuxGnu);
    equivalent(&text).unwrap();
    let text = assembly(GUARDED, Target::LinuxGnu);
    // The pad's argument lives where the unwinder restores it: never in a
    // caller-saved register, so the pad starts with no move but its own.
    let f = function_text(&text, "f");
    let pad = &f[f.find(".LBB").expect("blocks")..];
    assert!(!pad.contains("%rcx\n\tcallq\tcleanup"), "{f}");
}

/// The allocation checker starts a pad from the state right after its
/// guarded call: a value the pad reads, kept across the call in a register
/// the call clobbers, is missing there, even when no other path reads it.
#[test]
fn the_checker_rejects_a_pad_value_the_call_clobbers() {
    use crate::{
        backend::native::{
            mir::{
                MInst,
                PReg,
                Reg,
            },
            regalloc::{
                ErrorKind,
                Location,
            },
        },
        ir::Entity as _,
    };
    let mut pad = None;
    let error = check_corrupted(GUARDED, "f", Target::LinuxGnu, |func, allocation| {
        let unwind = func
            .blocks
            .iter()
            .find_map(|block| match block.insts.last() {
                | Some(&MInst::Try { unwind, .. }) => Some(unwind),
                | _ => None,
            })
            .expect("a guarded call");
        // The first virtual register the pad reads before writing it.
        let (mut written, mut live_in) = (Vec::new(), None);
        for inst in &func.blocks[unwind.index()].insts {
            let mut inst = *inst;
            inst.visit_registers(|reg, role| {
                if let Reg::Virt(vreg) = *reg {
                    if role.reads() && live_in.is_none() && !written.contains(&vreg) {
                        live_in = Some(vreg);
                    }
                    if role.writes() {
                        written.push(vreg);
                    }
                }
            });
        }
        pad = Some(unwind);
        allocation.force(
            live_in.expect("a value live into the pad"),
            Location::Reg(PReg::Rcx),
        );
    })
    .expect_err("the call clobbers %rcx");
    assert!(
        matches!(error.kind, ErrorKind::Missing { .. }) && Some(error.block) == pad,
        "{error}"
    );
}

/// A landing block with parameters gets a pad of its own for each unwind
/// edge, which takes the exception object from `%rax` before its copies.
#[test]
fn a_pad_takes_the_exception_object_first() {
    let text = assembly(GUARDED, Target::LinuxGnu);
    let f = function_text(&text, "f");
    let resume = f.find("_Unwind_Resume").expect("a resume");
    // The object reaches `_Unwind_Resume` in `%rdi`.
    assert!(f[..resume].rfind("%rdi").is_some(), "{f}");
    for pad in f.split(":\n").skip(1) {
        if pad.contains("%rax") && pad.contains("cleanup") {
            let first = pad.lines().next().unwrap_or("");
            assert!(first.contains("%rax"), "the pad reads %rax first:\n{f}");
        }
    }
}

#[test]
fn landing_pads_are_refused_where_no_elf_table_can_name_them() {
    for target in [Target::WindowsGnu, Target::WindowsMsvc] {
        let error = refusal(GUARDED, target);
        assert!(
            error.contains("does not emit landing pads for Windows"),
            "{error}"
        );
    }
    let arena = Bump::new();
    let module = crate::ir::parse_module(&arena, GUARDED).unwrap();
    let code = CodeOptions {
        omit_unwind_tables: true,
        ..CodeOptions::default()
    };
    let mut text = String::new();
    let error = emit_assembly_with(&module, Target::LinuxGnu, code, &mut text)
        .expect_err("no tables to name the pad in")
        .to_string();
    assert!(error.contains("without unwind tables"), "{error}");
    let handler = GUARDED.replace("-> i64 external {", "-> i64 external interrupt {");
    let error = refusal(&handler, Target::LinuxGnu);
    assert!(error.contains("an interrupt handler"), "{error}");
}

/// Cleanups in C around calls with stack arguments, dynamic allocations, a
/// realigned frame, a frame pointer, the stack protector and nested scopes,
/// in every relocation model: the direct objects equal the assembler's.
const CLEANUPS: &str = "
struct Q { long q[4]; } __attribute__((aligned(32)));
extern void g(long, long, long, long, long, long, long, long);
extern void h(int *);
extern long take(char *, struct Q);
long scopes(long a) {
    int x __attribute__((cleanup(h))) = (int) a;
    g(a, 1, 2, 3, 4, 5, 6, 7);
    {
        int y __attribute__((cleanup(h))) = (int) a + 1;
        for (long i = 0; i < a; i++) {
            int z __attribute__((cleanup(h))) = (int) i;
            g(i, a, 2, 3, 4, 5, 6, 7);
        }
    }
    return a;
}
long dynamic(long n) {
    int x __attribute__((cleanup(h))) = (int) n;
    char *p = __builtin_alloca(n);
    char v[n];
    struct Q q = { { n, 1, 2, 3 } };
    v[0] = 0;
    return take(p, q) + take(v, q);
}
";

#[test]
fn direct_objects_with_landing_pads_equal_the_assemblers() {
    let mut compared = 0;
    for optimize in [false, true] {
        for code in codes() {
            let text = listing(CLEANUPS, optimize, code, true).expect("the cleanups compile");
            assert!(text.contains(".cfi_lsda"), "{text}");
            equivalent(&text).unwrap();
            compared += 1;
        }
    }
    assert_eq!(compared, 10);
}

/// Cleanups in a function whose `FENV_ROUND` scope brackets its rounding
/// operations and its `rint` call with MXCSR and x87 control-word saves and
/// loads, which the direct writer once could not encode ("missing
/// instruction width"), so `--native-object` refused the unit.
const ROUNDED: &str = "
double rint(double);
extern void h(int *);
extern double g(double);
double rounded(double a, long double b) {
#pragma STDC FENV_ROUND FE_UPWARD
    int x __attribute__((cleanup(h))) = 1;
    double r = rint(a) + a / 3.0;
    long double w = b / 3;
    return r + g(r) + (double) w;
}
";

#[test]
fn direct_objects_with_rounding_brackets_and_landing_pads_equal_the_assemblers() {
    for optimize in [false, true] {
        for code in codes() {
            let text = listing(ROUNDED, optimize, code, true).expect("the unit compiles");
            assert!(
                text.contains(".cfi_lsda") && text.contains("ldmxcsr") && text.contains("fldcw"),
                "{text}"
            );
            equivalent(&text).unwrap();
        }
    }
}

/// Every call-site record covers one call instruction and nothing else:
/// its start label is right before the call and its end label right after
/// it, so no other instruction (a load outside the cleanup's scope that a
/// signal handler unwinds from, a spill reload) ever maps to a pad. Checked
/// on the cleanup shapes, a loop whose exit path `--opt=bcc` lays out
/// between two guarded calls, and every fixture, in every option set; the
/// direct objects encode the same records ([`equivalent`]).
#[test]
fn every_call_site_record_covers_one_call_alone() {
    let mut records = 0;
    let fixtures = PROGRAMS
        .iter()
        .map(|program| program.source)
        .chain(LOWERING_PROGRAMS.iter().map(|program| program.source));
    let sources = [CLEANUPS, LOOP_EXIT].into_iter().chain(fixtures);
    for source in sources {
        for optimize in [false, true] {
            for code in codes() {
                let Some(text) = listing(source, optimize, code, true) else {
                    continue;
                };
                records += check_records(&text);
                if source == LOOP_EXIT || source == CLEANUPS {
                    equivalent(&text).unwrap();
                }
            }
        }
    }
    assert!(records > 100, "only {records} records");
}

/// A loop whose exit leaves the cleanup's scope and reads through a
/// pointer outside it, between two calls into the same pad.
const LOOP_EXIT: &str = "
extern void g(int);
extern void bump(int *);
int f(int x, int *q) {
    int s = 0;
    while (1) {
        {
            int c __attribute__((cleanup(bump))) = x + 4;
            g(1);
            if (x) break;
            g(2);
        }
    }
    s = *q;
    return s + x;
}
";

/// Checks [`every_call_site_record_covers_one_call_alone`] on one listing;
/// returns how many records it holds.
fn check_records(text: &str) -> usize {
    let lines: Vec<&str> = text.lines().collect();
    let position = |label: &str| {
        lines
            .iter()
            .position(|line| *line == format!("{label}:"))
            .unwrap_or_else(|| panic!("no label {label}\n{text}"))
    };
    let mut records = 0;
    for (at, line) in lines.iter().enumerate() {
        let Some(start) = line.strip_prefix("\t.uleb128\t.LEHB") else {
            continue;
        };
        let start = start.split('-').next().unwrap();
        let length = lines[at + 1].strip_prefix("\t.uleb128\t.LEHE").unwrap();
        let end = length.split('-').next().unwrap();
        assert_eq!(start, end, "a record spans several calls\n{text}");
        let begin = position(&format!(".LEHB{start}"));
        let finish = position(&format!(".LEHE{end}"));
        // The call, after the prefixes of the TLS sequence.
        let covered = &lines[begin + 1..finish];
        let call = covered.last().copied().unwrap_or("");
        assert!(call.starts_with("\tcallq"), "{covered:?}\n{text}");
        assert!(
            covered[..covered.len() - 1]
                .iter()
                .all(|line| matches!(line.trim(), "data16" | "rex64") || line.contains("@TLS")),
            "{covered:?}\n{text}"
        );
        records += 1;
    }
    records
}

/// The relocation models, the stack protector and a frame pointer.
fn codes() -> [CodeOptions; 5] {
    let protected = Hardening {
        stack_protector: StackProtector::All,
        ..Hardening::NONE
    };
    let framed = Hardening {
        keep_frame_pointer: true,
        ..Hardening::NONE
    };
    [
        CodeOptions::default(),
        CodeOptions {
            relocation: Some(Relocation::Static),
            ..CodeOptions::default()
        },
        CodeOptions {
            relocation: Relocation::parse("-fPIC"),
            ..CodeOptions::default()
        },
        CodeOptions {
            hardening: protected,
            ..CodeOptions::default()
        },
        CodeOptions {
            hardening: framed,
            ..CodeOptions::default()
        },
    ]
}

/// `-fexceptions` changes nothing in a unit without a cleanup scope: the
/// fixtures' listings are the same with the option as without.
#[test]
fn units_without_landing_pads_keep_their_listings() {
    let mut compared = 0;
    let programs = PROGRAMS
        .iter()
        .map(|program| (program.name, program.source))
        .chain(
            LOWERING_PROGRAMS
                .iter()
                .map(|program| (program.name, program.source)),
        );
    for (name, source) in programs {
        if source.contains("cleanup") {
            continue;
        }
        for optimize in [false, true] {
            let code = CodeOptions::default();
            let Some(plain) = listing(source, optimize, code, false) else {
                continue;
            };
            let exceptions = listing(source, optimize, code, true)
                .expect("-fexceptions refuses nothing more without a cleanup");
            if exceptions.contains(".cfi_lsda") {
                continue;
            }
            assert_eq!(plain, exceptions, "{name} (optimized: {optimize})");
            compared += 1;
        }
    }
    assert!(compared > 100, "only {compared} listings compiled");
}

/// The native listing of C `source` under `code`, with `-fexceptions` if
/// `exceptions`, optimized or with the locals in memory; `None` if the
/// back end refuses it.
fn listing(source: &str, optimize: bool, code: CodeOptions, exceptions: bool) -> Option<String> {
    let tu = Bump::new();
    let source = tu.alloc_str(source);
    let configuration = CompilerConfiguration::default()
        .with_target(Target::LinuxGnu)
        .with_code_options(code)
        .with_exceptions(exceptions)
        .with_stack_locals(!optimize);
    let mut context = Context::with_configuration(&tu, configuration);
    let unit = parse_translation_unit(
        &mut context,
        std::path::Path::new("test.c"),
        source,
        HeaderSearch::default(),
    );
    let sema = analyze_translation_unit(&mut context, &unit);
    if !sema.lowerable(&context) {
        return None;
    }
    let ir = Bump::new();
    let options = OptimizerOptions::default();
    let optimizer = optimize.then_some(&options);
    let module =
        lower_translation_unit(&context, &unit, &sema, &ir, optimizer, Profile::PostAbi).ok()?;
    let mut text = String::new();
    emit_assembly_with(&module, Target::LinuxGnu, code, &mut text).ok()?;
    Some(text)
}
