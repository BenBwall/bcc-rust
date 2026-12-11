//! Debug information: the direct encoder's line table and debug sections
//! against the pinned clang assembler, byte for byte, and the DWARF the
//! emitter writes for C programs.

use std::{
    fmt::Write as _,
    path::Path,
    process::Command,
};

use super::{
    object::equivalent,
    programs::PROGRAMS,
};
use crate::{
    abi::tests::programs::PROGRAMS as BY_VALUE_PROGRAMS,
    backend::native::emit_assembly_with,
    configuration::{
        CompilerConfiguration,
        DebugOptions,
    },
    headers::HeaderSearch,
    ir::{
        DebugLevel,
        Profile,
    },
    lowering::tests::programs::PROGRAMS as LOWERING_PROGRAMS,
    optimizer::OptimizerOptions,
    pipeline::{
        InlineCopies,
        analyze_translation_unit,
        lower_translation_unit,
        lower_translation_unit_with_locals,
        parse_translation_unit,
    },
    target::{
        CodeOptions,
        Target,
    },
    test_support::TempDir,
    translation_phases::Context,
    util::bump::Bump,
};

/// Rows across relaxed branches and alignment, in three sections (one a
/// COMDAT group), with line advances and address advances at each
/// encoding's boundary: special opcodes, `DW_LNS_const_add_pc`,
/// `DW_LNS_advance_pc`, `DW_LNS_advance_line` and both ends of a sequence.
#[test]
fn line_tables_match_the_assembler() {
    let mut text = String::from(
        ".text\n.file 0 \"/work/dir\" \"main.c\"\n.file 1 \"/usr/include\" \"stdio.h\"\n.file 2 \
         \"/work/dir\" \"local.h\"\n.file 3 \"inc\" \"other.h\"\n.file 4 \"/usr/include\" \
         \"stdlib.h\"\nf:\n.cfi_startproc\n.loc 0 3 0\npushq %rbp\n.loc 0 4 7 prologue_end\nmovl \
         $1, %eax\n.loc 0 4 9 is_stmt 0\njmp .Lend\n",
    );
    for (step, (line, column, gap)) in [
        (5, 1, 0),
        (13, 2, 16),
        (14, 3, 17),
        (15, 4, 18),
        (2, 5, 30),
        (30, 6, 200),
        (31, 7, 255),
        (32, 8, 256),
        (32, 9, 300),
        (900, 10, 4),
        (1, 300, 1),
    ]
    .into_iter()
    .enumerate()
    {
        let file = step % 5;
        let stmt = if step % 3 == 0 { " is_stmt 1" } else { "" };
        let end = if step == 6 { " epilogue_begin" } else { "" };
        writeln!(
            text,
            ".loc {file} {line} {column}{stmt}{end}\nxorl %eax,%eax\n.zero {gap}\nje .Lend"
        )
        .unwrap();
    }
    text.push_str(
        ".p2align 4, 0x90\n.Lend:\n.loc 0 40 1\nretq\n.cfi_endproc\n.section \
         .text.g,\"ax\",@progbits\ng:\n.loc 2 300 0 is_stmt 1\nretq\n.loc 2 300 0\nretq\n.zero \
         17\n.section .text.h,\"axG\",@progbits,h,comdat\n.weak h\nh:\n.loc 1 1 \
         1\nretq\n.text\nk:\n.loc 3 5 5\nretq\n.section \
         .debug_line,\"\",@progbits\n.Lline_table_start0:\n",
    );
    equivalent(&text).unwrap();
}

/// A listing with files and no rows has a header alone. As MC places rows,
/// data that follows a `.loc` takes its row, so does a `.loc` that another
/// follows before any code, and a change of section drops a pending one,
/// even one changed back.
#[test]
fn line_tables_without_code_rows_match_the_assembler() {
    for body in [
        ".file 1 \"/w/x\" \"b.h\"\n",
        ".data\n.loc 0 2 3\n.byte 1\n.text\n.loc 0 5 1\nretq\n",
        ".loc 0 2 0\n.cfi_startproc\n.L0:\n.loc 0 2 9 prologue_end\nretq\n.cfi_endproc\n.loc 0 7 \
         1\n.loc 0 8 1\n.data\n.byte 1\n",
        ".loc 0 3 1\n.data\nretq\n.text\n.loc 0 4 1\n.data\n.text\nretq\n.loc 0 5 1\n.text\nretq\n",
    ] {
        equivalent(&format!(".file 0 \"/w\" \"a.c\"\n{body}")).unwrap();
    }
}

/// The data directives of the debug sections: LEB128 constants at their
/// size boundaries, strings with octal escapes, and the label differences
/// and relocations a compilation unit names.
#[test]
fn debug_section_data_matches_the_assembler() {
    let mut text = String::from(
        ".text\nf:\n.Lbegin:\nretq\n.Lend:\n.section .debug_abbrev,\"\",@progbits\n.Labbrev:\n",
    );
    for value in [0_u64, 1, 63, 64, 127, 128, 16383, 16384, u64::MAX] {
        writeln!(text, ".uleb128 {value}").unwrap();
    }
    for value in [
        0_i64,
        1,
        -1,
        63,
        64,
        -64,
        -65,
        8191,
        -8192,
        i64::MIN,
        i64::MAX,
    ] {
        writeln!(text, ".sleb128 {value}").unwrap();
    }
    text.push_str(
        ".section .debug_info,\"\",@progbits\n.Lunit:\n.long \
         .Lunit_end-.Lunit_start\n.Lunit_start:\n.short 5\n.byte 1, 8\n.long .Labbrev\n.asciz \
         \"bcc\\042x\\134y\\001\\377\"\n.ascii \"plain\"\n.asciz \"\"\n.quad .Lbegin\n.long \
         .Lend-.Lbegin\n.quad f+1\n.long .Lline\n.Lunit_end:\n.section \
         .debug_line,\"\",@progbits\n.Lline:\n",
    );
    equivalent(&text).unwrap();
}

/// Each native, lowering and by-value test program at `-O0` with its locals
/// in memory, and through the bcc optimizer: `-g` leaves the code as it was,
/// the direct object matches the assembler's byte for byte, and
/// `llvm-dwarfdump --verify`, where it is installed, accepts the object.
#[test]
fn c_programs_describe_themselves_without_changing_their_code() {
    let directory = TempDir::new("native-debug-info");
    let mut described = 0;
    for (name, source) in PROGRAMS
        .iter()
        .map(|program| (program.name, program.source))
        .chain(
            LOWERING_PROGRAMS
                .iter()
                .map(|program| (program.name, program.source)),
        )
        .chain(
            BY_VALUE_PROGRAMS
                .iter()
                .map(|program| (program.name, program.source)),
        )
    {
        for optimize in [false, true] {
            let Some(plain) = listing(source, optimize, false) else {
                continue;
            };
            let text = listing(source, optimize, true).expect("-g refuses nothing more");
            assert_eq!(
                code(&text),
                code(&plain),
                "{name} (optimized: {optimize}): -g changed the code"
            );
            assert!(text.contains(".loc\t"), "{name}: no rows\n{text}");
            equivalent(&text).unwrap();
            verify(&directory, name, &text);
            described += 1;
        }
    }
    assert!(described > 100, "only {described} programs compiled");
}

/// The native listing of `source` for x86-64 Linux, lowered with `-g` if
/// `debug` and with the locals in memory unless `optimize`, as the command
/// line keeps them under a compiler personality at `-O0`; `None` if the
/// back end refuses the program.
fn listing(source: &str, optimize: bool, debug: bool) -> Option<String> {
    listing_as(source, optimize, debug, InlineCopies::Keep)
}

/// [`listing`] with the inline definitions and `always_inline` calls
/// treated as `copies` says: the command line resolves them for this back
/// end.
fn listing_as(source: &str, optimize: bool, debug: bool, copies: InlineCopies) -> Option<String> {
    let tu = Bump::new();
    let source = tu.alloc_str(source);
    let configuration = CompilerConfiguration::default()
        .with_target(Target::LinuxGnu)
        .with_debug_info(debug.then_some(DebugOptions {
            level:         DebugLevel::Full,
            dwarf_version: None,
            columns:       true,
            physical:      false,
        }))
        .with_stack_locals(!optimize);
    let mut context = Context::with_configuration(&tu, configuration);
    let unit = parse_translation_unit(
        &mut context,
        Path::new("test.c"),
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
    let module = if copies == InlineCopies::Keep {
        lower_translation_unit(&context, &unit, &sema, &ir, optimizer, Profile::PostAbi).ok()?
    } else {
        lower_translation_unit_with_locals(
            &context,
            &unit,
            &sema,
            &ir,
            optimizer,
            Profile::PostAbi,
            (copies, false),
        )
        .ok()?
        .module
    };
    let mut text = String::new();
    let code = CodeOptions {
        debug_info: debug,
        ..CodeOptions::default()
    };
    emit_assembly_with(&module, Target::LinuxGnu, code, &mut text).ok()?;
    Some(text)
}

/// A listing without its debug information: its rows, files and labels,
/// and the debug sections that end it.
fn code(text: &str) -> String {
    let end = text.find("\t.section\t.debug_abbrev").unwrap_or(text.len());
    text[..end]
        .lines()
        .filter(|line| {
            !line.starts_with("\t.loc\t")
                && !line.starts_with("\t.file\t")
                && !line.starts_with(".Ldebug_")
        })
        .fold(String::new(), |mut code, line| {
            code.push_str(line);
            code.push('\n');
            code
        })
}

/// Runs `llvm-dwarfdump --verify` on the direct object of `text`, if the
/// tool is installed.
fn verify(directory: &TempDir, name: &str, text: &str) {
    let arena = Bump::new();
    let bytes = crate::backend::native::object::encode(text, &arena)
        .unwrap_or_else(|error| panic!("{error}\n{text}"));
    let path = directory.join(format!("{name}.o"));
    std::fs::write(&path, &*bytes).unwrap();
    match Command::new("llvm-dwarfdump")
        .arg("--verify")
        .arg(&path)
        .output()
    {
        | Ok(output) => assert!(
            output.status.success(),
            "{name}: {}\n{text}",
            String::from_utf8_lossy(&output.stdout)
        ),
        | Err(error) => eprintln!("SKIP llvm-dwarfdump --verify: {error}"),
    }
}

/// The entries of the direct object [`verify`] wrote for `name`, as
/// `llvm-dwarfdump` prints them, if the tool is installed.
fn entries(directory: &TempDir, name: &str) -> Option<String> {
    let output = Command::new("llvm-dwarfdump")
        .arg("--debug-info")
        .arg(directory.join(format!("{name}.o")))
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A call expanded into its caller, by the `-O0` walk for `always_inline`
/// or by the optimizer, is a `DW_TAG_inlined_subroutine` where the call
/// was, inside the copy of the call it was itself expanded for, and it
/// names its function's abstract instance. At `-O0` each copy's parameters
/// and locals are where the frame keeps them, block by block, so a
/// debugger shows the inlined frame as GCC's and LLVM's output has it.
/// Two calls on one line are two copies, and a static local is written
/// once, in the abstract instance. DWARF 5 §3.3.8.
#[test]
fn inlined_calls_describe_their_frames() {
    let directory = TempDir::new("native-debug-info-inlined");
    let source = "\
static inline __attribute__((always_inline)) int scale(int value, int factor)
{
  int product = value * factor;
  {
    int bias = product + 1;
    product = bias;
  }
  return product;
}
static inline __attribute__((always_inline)) int twice(int n)
{
  static int calls;
  int doubled = scale(n, 2);
  calls++;
  return doubled;
}
int main(int argc, char **argv)
{
  int local = argc + 4;
  int result = twice(local);
  result += scale(result, 3) + scale(local, 5);
  return result + (argv != 0);
}
";
    for optimize in [false, true] {
        let name = if optimize {
            "inlined-optimized"
        } else {
            "inlined"
        };
        let plain = listing_as(source, optimize, false, InlineCopies::Resolve)
            .expect("the back end compiles the program");
        let text = listing_as(source, optimize, true, InlineCopies::Resolve)
            .expect("-g refuses nothing more");
        assert_eq!(code(&text), code(&plain), "-g changed the code");
        equivalent(&text).unwrap();
        verify(&directory, name, &text);
        let Some(info) = entries(&directory, name) else {
            eprintln!("SKIP llvm-dwarfdump --debug-info");
            continue;
        };
        let count = |what: &str| info.matches(what).count();
        // Each function is abstract once; `main` holds no call any more.
        assert_eq!(count("DW_AT_inline\t(DW_INL_inlined)"), 2, "{info}");
        assert_eq!(count("DW_AT_name\t(\"calls\")"), 1, "{info}");
        assert!(!code(&text).contains("\tcall"), "{text}");
        // Neither has code of its own once every call is expanded, as with
        // GCC and LLVM; the abstract instances stay.
        for name in ["scale", "twice"] {
            assert!(!code(&text).contains(&format!("\n{name}:")), "{text}");
        }
        if optimize {
            // What the passes leave of each copy is theirs to decide.
            assert!(count("DW_TAG_inlined_subroutine") >= 1, "{info}");
            continue;
        }
        // In `main`: `twice` with its `scale`, and the two of line 21.
        let main = &info[info
            .find("DW_AT_name\t(\"main\")")
            .expect("main is described")..];
        assert_eq!(
            main.matches("DW_TAG_inlined_subroutine").count(),
            4,
            "{info}"
        );
        for (line, calls) in [(20, 1), (13, 1), (21, 2)] {
            assert_eq!(
                main.matches(&format!("DW_AT_call_line\t({line})")).count(),
                calls,
                "line {line}\n{info}"
            );
        }
        // Every copy places its variables: three copies of `scale` with
        // four each, and one of `twice` with two.
        let placed = main
            .lines()
            .zip(main.lines().skip(1))
            .filter(|(location, origin)| {
                location.contains("DW_AT_location\t(DW_OP_fbreg")
                    && origin.contains("DW_AT_abstract_origin")
            })
            .count();
        assert_eq!(placed, 14, "{info}");
    }
}

/// The offsets of the `DW_OP_fbreg` locations in `info` whose entry's next
/// attribute ends with `what`: a name, or an abstract origin's.
fn frame_offsets(info: &str, what: &str) -> Vec<i64> {
    info.lines()
        .zip(info.lines().skip(1))
        .filter(|(_, next)| next.trim_end().ends_with(what))
        .filter_map(|(location, _)| {
            let offset = location.split("DW_OP_fbreg ").nth(1)?;
            offset.trim_end_matches(')').parse().ok()
        })
        .collect()
}

/// A frame whose stack moves addresses its slots from `%rbp`, which a
/// linked frame sets 16 bytes below the canonical frame address; a slot's
/// place from that address is its `%rbp` offset less 16, not less the
/// distance from `%rsp` that a fixed frame counts. A variable-length array
/// in an `always_inline` function makes its caller's frame one: `x`, stored
/// to with `777`, and the copy's parameter, stored to with `9`, are where
/// those stores go.
#[test]
fn a_moving_frame_places_variables_from_its_frame_pointer() {
    let directory = TempDir::new("native-debug-info-moving");
    let source = "\
static volatile int sink;
static __attribute__((noinline)) void use(int *p) { sink += *p; }
static inline __attribute__((always_inline)) int g(int n)
{
  int a[n];
  a[0] = 4;
  use(a);
  return a[0];
}
int main(void)
{
  int x = 777;
  use(&x);
  int y = g(9);
  use(&x);
  return y != 4;
}
";
    let text = listing_as(source, false, true, InlineCopies::Resolve)
        .expect("the back end compiles the program");
    verify(&directory, "moving", &text);
    let Some(info) = entries(&directory, "moving") else {
        eprintln!("SKIP llvm-dwarfdump --debug-info");
        return;
    };
    for (value, variable) in [(777, "(\"x\")"), (9, "\"n\")")] {
        let store = format!("\tmovl\t${value}, ");
        let stored: i64 = text
            .lines()
            .find_map(|line| line.strip_prefix(&store)?.strip_suffix("(%rbp)"))
            .and_then(|offset| offset.parse().ok())
            .unwrap_or_else(|| panic!("{value} is stored from %rbp\n{text}"));
        assert_eq!(
            frame_offsets(&info, variable),
            [stored - 16],
            "{variable}\n{info}\n{text}"
        );
    }
}

/// Where the locals live in memory for a debugger, variables in scope
/// together keep a slot each: the entry of a variable places it there
/// wherever it is in scope, so with `n` and `doubled` at one offset, as
/// slot sharing by use alone put them, a debugger stopped in `stop` showed
/// `doubled`'s 14 as `n`. The same holds for the copy inlined into `f` and
/// for `plain`'s own variables, and `-g` does not decide it.
#[test]
fn variables_in_scope_together_do_not_share_slots() {
    let directory = TempDir::new("native-debug-info-slots");
    let source = "\
static volatile int sink;
static __attribute__((noinline)) void stop(int x) { sink = x; }
static inline __attribute__((always_inline)) int g(int n)
{
  int doubled = n * 2;
  stop(doubled);
  return doubled + 1;
}
__attribute__((noinline)) int f(int n) { return g(n); }
__attribute__((noinline)) int plain(int count)
{
  int tripled = count * 3;
  stop(tripled);
  return tripled + 1;
}
int main(void) { return f(7) + plain(7) != 37; }
";
    let plain = listing_as(source, false, false, InlineCopies::Resolve)
        .expect("the back end compiles the program");
    let text =
        listing_as(source, false, true, InlineCopies::Resolve).expect("-g refuses nothing more");
    assert_eq!(code(&text), code(&plain), "-g changed the code");
    verify(&directory, "slots", &text);
    let Some(info) = entries(&directory, "slots") else {
        eprintln!("SKIP llvm-dwarfdump --debug-info");
        return;
    };
    for (first, second) in [("\"n\")", "\"doubled\")"), ("(\"count\")", "(\"tripled\")")] {
        let (first, second) = (frame_offsets(&info, first), frame_offsets(&info, second));
        assert!(
            !first.is_empty() && !second.is_empty(),
            "both are placed\n{info}"
        );
        assert!(
            first.iter().all(|offset| !second.contains(offset)),
            "{first:?} {second:?}\n{info}"
        );
    }
}

/// Variables of sibling blocks are never in scope together and share a
/// slot, as GCC's do at `-O0`: with a slot for each of these eight arrays
/// the frame is over 2,048 bytes, and a function with 64 of them, whose
/// frame was 16,408 bytes where GCC's is 288, ran out of an 8 MiB stack
/// when it recursed 600 deep. `outer` is in
/// scope in every block and `inner` in the block around its own, so those
/// keep their slots; so does `copied`, in a copy inlined where a block's
/// array is in scope. `-g` does not decide it.
#[test]
fn variables_of_sibling_blocks_share_a_slot() {
    use std::fmt::Write as _;
    let directory = TempDir::new("native-debug-info-siblings");
    let mut source = String::from(
        "\
static volatile int sink;
static inline __attribute__((always_inline)) int g(int n)
{
  int copied = n + 1;
  sink = copied;
  return copied;
}
int f(int depth)
{
  int outer = depth & 63;
  if (depth == 0) return 0;
",
    );
    for block in 0..8 {
        writeln!(
            source,
            "  {{ int a{block}[64]; a{block}[outer] = depth; {{ int inner = a{block}[outer]; sink \
             = g(inner); }} }}"
        )
        .unwrap();
    }
    source.push_str("  return f(depth - 1) + 1;\n}\nint main(void) { return f(600) != 600; }\n");
    let plain = listing_as(&source, false, false, InlineCopies::Resolve)
        .expect("the back end compiles the program");
    let text =
        listing_as(&source, false, true, InlineCopies::Resolve).expect("-g refuses nothing more");
    assert_eq!(code(&text), code(&plain), "-g changed the code");
    let frame: u32 = plain
        .lines()
        .skip_while(|line| *line != "f:")
        .find_map(|line| line.strip_prefix("\tsubq\t$")?.strip_suffix(", %rsp"))
        .and_then(|bytes| bytes.parse().ok())
        .unwrap_or_else(|| panic!("f allocates its frame\n{plain}"));
    assert!((256..=320).contains(&frame), "{frame}\n{plain}");
    verify(&directory, "siblings", &text);
    let Some(info) = entries(&directory, "siblings") else {
        eprintln!("SKIP llvm-dwarfdump --debug-info");
        return;
    };
    let arrays = frame_offsets(&info, "(\"a0\")");
    assert_eq!(arrays.len(), 1, "{info}");
    for block in 1..8 {
        assert_eq!(
            frame_offsets(&info, &format!("(\"a{block}\")")),
            arrays,
            "{info}"
        );
    }
    let alone = |name: &str| {
        let offsets = frame_offsets(&info, name);
        assert!(!offsets.is_empty(), "{name}\n{info}");
        offsets
    };
    let (outer, inner) = (alone("(\"outer\")"), alone("(\"inner\")"));
    let copied = alone("\"copied\")");
    for (left, right) in [
        (&outer, &inner),
        (&outer, &copied),
        (&inner, &copied),
        (&outer, &arrays),
        (&inner, &arrays),
        (&copied, &arrays),
    ] {
        assert!(
            left.iter().all(|offset| !right.contains(offset)),
            "{left:?} {right:?}\n{info}"
        );
    }
}

/// A static local of a block is written once, in the block's entry in the
/// abstract instance. Each block with code names that entry, in the copy
/// inlined into `main` and in the function's own code, which is how a
/// debugger stopped in either finds `count`, as GCC and LLVM write them;
/// without the reference neither frame had the variable. DWARF 5 §3.3.8.2.
#[test]
fn a_block_names_its_abstract_block() {
    let directory = TempDir::new("native-debug-info-blocks");
    let source = "\
static inline __attribute__((always_inline)) int g(void)
{
  {
    static int count = 10;
    ++count;
    return count;
  }
}
static int (*volatile ptr)(void) = g;
int main(void)
{
  int direct = g();
  return ptr() != direct + 1;
}
";
    let text = listing_as(source, false, true, InlineCopies::Resolve)
        .expect("the back end compiles the program");
    verify(&directory, "blocks", &text);
    let Some(info) = entries(&directory, "blocks") else {
        eprintln!("SKIP llvm-dwarfdump --debug-info");
        return;
    };
    let blocks: Vec<&str> = info
        .split("\n\n")
        .filter(|entry| entry.contains("DW_TAG_lexical_block"))
        .collect();
    let abstract_block = blocks
        .iter()
        .find(|entry| !entry.contains("DW_AT_low_pc"))
        .and_then(|entry| entry.trim_start().split(':').next())
        .unwrap_or_else(|| panic!("the abstract instance has the block\n{info}"));
    let origin = format!("DW_AT_abstract_origin\t({abstract_block})");
    assert_eq!(blocks.len(), 3, "{info}");
    assert_eq!(
        blocks
            .iter()
            .filter(|entry| entry.contains(&origin))
            .count(),
        2,
        "{origin}\n{info}"
    );
    assert_eq!(info.matches("DW_AT_name\t(\"count\")").count(), 1, "{info}");
}

/// The abstract instance of a function with an assembler label has the
/// symbol's name, as the function's own entry has when nothing is inlined:
/// the entry of its code names the abstract one for it.
/// GNU extension: GCC manual, "Controlling Names Used in Assembler Code".
#[test]
fn an_abstract_instance_has_its_assembler_name() {
    let directory = TempDir::new("native-debug-info-linkage");
    let source = "\
static int f(int x) __asm__(\"my_f\");
static int f(int x) { volatile int v = x; return v + 1; }
static int (*volatile ptr)(int) = f;
int main(int argc, char **argv) { return f(argc) != ptr(argc) || !argv; }
";
    let text = listing_as(source, true, true, InlineCopies::Resolve)
        .expect("the back end compiles the program");
    assert!(code(&text).contains("\nmy_f:"), "{text}");
    verify(&directory, "linkage", &text);
    let Some(info) = entries(&directory, "linkage") else {
        eprintln!("SKIP llvm-dwarfdump --debug-info");
        return;
    };
    assert_eq!(
        info.matches("DW_TAG_inlined_subroutine").count(),
        1,
        "{info}"
    );
    let abstract_instance = info
        .split("\n\n")
        .find(|entry| entry.contains("DW_AT_inline\t(DW_INL_inlined)"))
        .unwrap_or_else(|| panic!("f has an abstract instance\n{info}"));
    assert!(
        abstract_instance.contains("DW_AT_linkage_name\t(\"my_f\")"),
        "{info}"
    );
    assert_eq!(info.matches("DW_AT_linkage_name").count(), 1, "{info}");
}

/// What the test programs may miss: code outside `.text`, which makes the
/// unit's code a range list; a block whose code comes in several runs;
/// files that `#line` names with a directory, with a quote and a
/// backslash, and with the main file's name; static locals; a
/// variable-length array; and a structure passed by value.
#[test]
fn unusual_programs_describe_themselves() {
    let directory = TempDir::new("native-debug-info-unusual");
    let source = "\
struct big { long a, b, c; };
__attribute__((section(\".text.hot\"))) int hot(int x) { return x * 3; }
long by_value(struct big b) { return b.a + b.c; }
int shadow(int n)
{
  int total = 0;
  for (int i = 0; i < n; i++) {
    int total = i * 2;
    if (total > 4)
      break;
    { static int seen; seen += total; }
  }
  return total;
}
#line 7 \"/abs/dir/header.h\"
static int in_header(int v) { return v + 1; }
#line 3 \"odd \\\"name\\\\.h\"
int odd(int v) { int vla[v + 1]; vla[v] = v; return vla[v] + in_header(v); }
#line 9 \"test.c\"
int main(void) { struct big b = { 1, 2, 3 }; return hot(1) + (int)by_value(b) + shadow(5) + \
                  odd(2); }
";
    for optimize in [false, true] {
        let text = listing(source, optimize, true).expect("the back end compiles the program");
        assert!(
            text.contains(".section\t.debug_rnglists"),
            "the unit's code is in two sections\n{text}"
        );
        assert!(
            text.contains("\"odd \\042name\\134.h\""),
            "the file name is escaped\n{text}"
        );
        // On a Windows host LLVM's assembler splits `odd "name\.h` at the
        // backslash into a directory and a file, as host paths go; the ELF
        // target's name is one file name, as the direct writer keeps it.
        if !cfg!(windows) {
            equivalent(&text).unwrap();
        }
        verify(&directory, "unusual", &text);
    }
}
