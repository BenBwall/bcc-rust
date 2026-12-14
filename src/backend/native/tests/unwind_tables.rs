//! `-fno-asynchronous-unwind-tables` on the native back end: the C programs'
//! listings without call-frame information, or with it in `.debug_frame`
//! under `-g`, against their listings with unwind tables. Only directives
//! differ, so the machine code is byte-identical, including the stack
//! protector, sibling calls, dynamic allocations, realigned frames and leaf
//! frames in the red zone; the direct ELF and COFF objects match the pinned
//! clang assembler's.

use super::{
    object::equivalent,
    object_coff,
    programs::PROGRAMS,
};
use crate::{
    abi::tests::programs::PROGRAMS as BY_VALUE_PROGRAMS,
    backend::native::{
        emit_assembly_with,
        machine_code,
    },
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
        analyze_translation_unit,
        lower_translation_unit,
        parse_translation_unit,
    },
    target::{
        CodeOptions,
        Hardening,
        StackProtector,
        Target,
    },
    translation_phases::Context,
    util::bump::Bump,
};

#[test]
fn programs_without_unwind_tables_keep_their_code() {
    let mut compared = 0;
    for (name, source) in sources() {
        for optimize in [false, true] {
            for code in shapes() {
                let Some(tables) = listing(source, optimize, Target::LinuxGnu, code) else {
                    continue;
                };
                let omitted = CodeOptions {
                    omit_unwind_tables: true,
                    ..code
                };
                let none = listing(source, optimize, Target::LinuxGnu, omitted)
                    .expect("leaving the tables out refuses nothing more");
                assert!(
                    !none.contains(".cfi_"),
                    "{name}: call-frame information without tables\n{none}"
                );
                assert_eq!(
                    none,
                    without(&tables, "\t.cfi_"),
                    "{name} (optimized: {optimize}, {code:?}): more than the directives changed"
                );
                assert_same_machine_code(name, &tables, &none);
                equivalent(&none).unwrap();
                compared += 1;
            }
        }
    }
    assert!(compared > 300, "only {compared} listings compiled");
}

/// Under `-g`, the same directives describe the frames in `.debug_frame`,
/// which the direct writer encodes as the assembler does.
#[test]
fn debug_information_keeps_the_frames_in_debug_frame() {
    let mut compared = 0;
    for (name, source) in sources() {
        for optimize in [false, true] {
            let code = CodeOptions {
                debug_info: true,
                ..CodeOptions::default()
            };
            let Some(tables) = listing(source, optimize, Target::LinuxGnu, code) else {
                continue;
            };
            let omitted = CodeOptions {
                omit_unwind_tables: true,
                ..code
            };
            let debug = listing(source, optimize, Target::LinuxGnu, omitted)
                .expect("leaving the tables out refuses nothing more");
            assert_eq!(
                without(&debug, "\t.cfi_sections"),
                tables,
                "{name} (optimized: {optimize}): more than the CFI section changed"
            );
            assert!(debug.contains("\t.cfi_sections .debug_frame\n"), "{name}");
            equivalent(&debug).unwrap();
            compared += 1;
        }
    }
    assert!(compared > 100, "only {compared} listings compiled");
}

/// Windows code loses its `.pdata` and `.xdata` as under Clang, and keeps
/// its instructions, including the epilogue shapes the unwinder reads.
#[test]
fn windows_programs_without_unwind_tables_keep_their_code() {
    let mut compared = 0;
    for target in [Target::WindowsGnu, Target::WindowsMsvc] {
        for (name, source) in sources() {
            let code = CodeOptions::default();
            let Some(tables) = listing(source, true, target, code) else {
                continue;
            };
            let omitted = CodeOptions {
                omit_unwind_tables: true,
                ..code
            };
            let none = listing(source, true, target, omitted)
                .expect("leaving the tables out refuses nothing more");
            assert!(
                !none.contains(".seh_"),
                "{name}: SEH without tables\n{none}"
            );
            assert_eq!(
                none,
                without(&tables, "\t.seh_"),
                "{name} ({target:?}): more than the directives changed"
            );
            object_coff::equivalent(&none, target).unwrap();
            compared += 1;
        }
    }
    assert!(compared > 100, "only {compared} listings compiled");
}

/// The constructs whose frames differ most: a guarded array, a sibling
/// call, `alloca` and a variable length array, an over-aligned local, a
/// leaf in the red zone, and an early return.
const SHAPES: &str = "\
extern int take(char *, int);
extern int other(int);
int guarded(int n) { char buffer[64]; return take(buffer, n); }
int sibling(int n) { return other(n + 1); }
int dynamic(int n) { char *p = __builtin_alloca(n); int v[n]; v[0] = take(p, n); return v[0]; }
int aligned(int n) { _Alignas(64) char a[64]; return take(a, n); }
int leaf(int a, int b) { int local[4] = { a, b, a, b }; return local[a & 3] * 3; }
int early(int n) { if (n < 0) return take(0, n); char b[16]; return take(b, n) + n; }
";

/// The fixtures' programs, with [`SHAPES`].
fn sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    PROGRAMS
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
        .chain([("shapes", SHAPES)])
}

/// The default code options, and the stack protector on every function
/// with sibling calls at every level.
fn shapes() -> [CodeOptions; 2] {
    [
        CodeOptions::default(),
        CodeOptions {
            hardening: Hardening {
                stack_protector: StackProtector::All,
                ..Hardening::NONE
            },
            sibling_calls: Some(true),
            ..CodeOptions::default()
        },
    ]
}

/// `text` without its lines that start with `prefix`.
fn without(text: &str, prefix: &str) -> String {
    text.lines()
        .filter(|line| !line.starts_with(prefix))
        .fold(String::new(), |mut kept, line| {
            kept.push_str(line);
            kept.push('\n');
            kept
        })
}

/// Each function's encoded bytes are the same in both ELF listings.
fn assert_same_machine_code(name: &str, tables: &str, none: &str) {
    let arena = Bump::new();
    let (Ok(tables), Ok(none)) = (machine_code(tables, &arena), machine_code(none, &arena)) else {
        // A listing the encoder does not handle, such as one with
        // file-scope assembly, is compared as text above.
        return;
    };
    assert_eq!(tables.len(), none.len(), "{name}");
    for (tables, none) in tables.iter().zip(none) {
        assert_eq!(tables.name, none.name, "{name}");
        assert_eq!(tables.bytes, none.bytes, "{name}: {}", tables.name);
    }
}

/// The native listing of `source` for `target` under `code`, lowered with
/// its debug information and code options, and with the locals in memory
/// unless `optimize`; `None` if the back end refuses the program.
fn listing(source: &str, optimize: bool, target: Target, code: CodeOptions) -> Option<String> {
    let tu = Bump::new();
    let source = tu.alloc_str(source);
    let configuration = CompilerConfiguration::default()
        .with_target(target)
        .with_code_options(code)
        .with_debug_info(code.debug_info.then_some(DebugOptions {
            level:         DebugLevel::Full,
            dwarf_version: None,
            columns:       true,
            physical:      false,
        }))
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
    emit_assembly_with(&module, target, code, &mut text).ok()?;
    Some(text)
}
