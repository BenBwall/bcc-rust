//! The unwind-table options (`middle-end.md`, "Command line"):
//! `-f[no-]asynchronous-unwind-tables` and `-f[no-]unwind-tables` on both x86
//! back ends and under the personalities. The compile-only checks name their
//! target and read the objects' section tables themselves, so they hold on
//! any host; the programs run, and the linker scripts link, on an x86-64
//! Linux host.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests own process output, temporary files and expected strings."
)]
mod tests {
    use std::{
        path::PathBuf,
        process::{
            Command,
            Output,
        },
        sync::atomic::{
            AtomicU32,
            Ordering,
        },
    };

    use crate::native::run_native;

    const LINUX: &str = "--target=x86_64-unknown-linux-gnu";
    const WINDOWS: [&str; 2] = [
        "--target=x86_64-w64-windows-gnu",
        "--target=x86_64-pc-windows-msvc",
    ];

    /// A function that calls, so that every target gives it a table.
    const CALLS: &str =
        "extern int g(int);\nint f(int x) { int a[8]; a[x & 7] = x; return g(a[1]) + 1; }\n";

    /// The x86 back ends as the command line selects them: LLVM, and the
    /// native one with its listing assembled by the bundled clang or
    /// encoded directly.
    const BACK_ENDS: [&[&str]; 3] = [
        &[],
        &["--backend=native", "--no-native-object"],
        &["--backend=native", "--native-object"],
    ];

    /// Each option set, and whether it leaves the tables out, as GCC and
    /// Clang read them.
    const OPTIONS: [(&[&str], bool); 8] = [
        (&[], false),
        (&["-fasynchronous-unwind-tables"], false),
        (&["-fno-asynchronous-unwind-tables"], true),
        (&["-fno-unwind-tables"], false),
        (
            &["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"],
            true,
        ),
        (&["-funwind-tables"], false),
        (
            &["-fno-asynchronous-unwind-tables", "-funwind-tables"],
            false,
        ),
        (
            &[
                "-fno-asynchronous-unwind-tables",
                "-fasynchronous-unwind-tables",
            ],
            false,
        ),
    ];

    /// Linux objects hold `.eh_frame` unless the options leave it out, and
    /// then, under `-g`, the same frames in `.debug_frame`.
    #[test]
    fn linux_objects_hold_eh_frame_or_debug_frame() {
        let directory = Directory::new("linux");
        directory.write("a.c", CALLS);
        for back_end in BACK_ENDS {
            for (options, omitted) in OPTIONS {
                for debug in [false, true] {
                    let mut args = vec![LINUX, "-c", "a.c", "-o", "a.o"];
                    args.extend_from_slice(back_end);
                    args.extend_from_slice(options);
                    if debug {
                        args.push("-g");
                    }
                    directory.built(&args);
                    let sections = sections(&directory.read("a.o"));
                    let has = |name: &str| sections.iter().any(|section| section == name);
                    assert_eq!(has(".eh_frame"), !omitted, "{args:?}: {sections:?}");
                    assert_eq!(
                        has(".debug_frame"),
                        omitted && debug,
                        "{args:?}: {sections:?}"
                    );
                }
            }
        }
    }

    /// Windows objects lose `.pdata` and `.xdata` when the options leave the
    /// tables out, as Clang's do; the instructions stay the same.
    #[test]
    fn windows_objects_hold_pdata_unless_left_out() {
        let directory = Directory::new("windows");
        directory.write("a.c", CALLS);
        for target in WINDOWS {
            for back_end in [&[][..], &["--backend=native"]] {
                for (options, omitted) in OPTIONS {
                    let mut args = vec![target, "-c", "a.c", "-o", "a.o"];
                    args.extend_from_slice(back_end);
                    args.extend_from_slice(options);
                    directory.built(&args);
                    let sections = sections(&directory.read("a.o"));
                    for table in [".pdata", ".xdata"] {
                        assert_eq!(
                            sections.iter().any(|section| section.starts_with(table)),
                            !omitted,
                            "{args:?}: {sections:?}"
                        );
                    }
                }
                let assembly = |extra: &[&str]| {
                    let mut args = vec![target, "-S", "a.c", "-o", "-"];
                    args.extend_from_slice(back_end);
                    args.extend_from_slice(extra);
                    directory.output(&args)
                };
                let without = assembly(&["-fno-asynchronous-unwind-tables"]);
                assert!(!without.contains(".seh_"), "{target}: {without}");
                let instructions = |text: &str| {
                    text.lines()
                        .filter(|line| line.starts_with('\t') && !line.starts_with("\t."))
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                };
                assert_eq!(
                    instructions(&without),
                    instructions(&assembly(&[])),
                    "{target} {back_end:?}"
                );
            }
        }
    }

    /// The LLVM module marks each definition `nounwind` without `uwtable`, as
    /// Clang does under the option, and is the plain module otherwise.
    #[test]
    fn llvm_definitions_are_nounwind_without_tables() {
        let directory = Directory::new("llvm");
        directory.write("a.c", CALLS);
        for target in [LINUX, WINDOWS[0], WINDOWS[1]] {
            let module = |extra: &[&str]| {
                let mut args = vec![target, "--emit=llvm", "a.c"];
                args.extend_from_slice(extra);
                directory.output(&args)
            };
            let plain = module(&[]);
            assert!(!plain.contains("nounwind }") && !plain.contains("uwtable"));
            let without = module(&["-fno-asynchronous-unwind-tables"]);
            let attributes = without
                .lines()
                .find(|line| line.starts_with("attributes #0"))
                .unwrap_or_else(|| panic!("{without}"));
            assert!(attributes.contains("nounwind"), "{target}: {without}");
            assert!(!without.contains("uwtable"), "{target}: {without}");
        }
    }

    /// WebAssembly has no unwind tables: the options are taken and the
    /// object is the one compiled without them.
    #[test]
    fn webassembly_takes_the_options_unchanged() {
        let directory = Directory::new("wasm");
        directory.write("a.c", CALLS);
        let module = |extra: &[&str]| {
            let mut args = vec!["--target=wasm32-unknown-unknown", "--emit=wat", "a.c"];
            args.extend_from_slice(extra);
            directory.output(&args)
        };
        let plain = module(&[]);
        for (options, _) in OPTIONS {
            assert_eq!(module(options), plain, "{options:?}");
        }
    }

    /// The personalities pass the options on with each driver's defaults:
    /// Clang's driver, and not GCC's, leaves the tables out for
    /// `-ffreestanding` unless an asynchronous-tables option says otherwise,
    /// and both keep them under `-fexceptions`. TCC's option is passed on.
    #[test]
    fn personalities_follow_their_drivers() {
        let directory = Directory::new("personalities");
        directory.write("a.c", CALLS);
        for (mode, options, kept) in [
            ("--gcc-mode", &[][..], true),
            (
                "--gcc-mode",
                &["-fno-asynchronous-unwind-tables"][..],
                false,
            ),
            ("--gcc-mode", &["-ffreestanding"][..], true),
            (
                "--gcc-mode",
                &["-fno-asynchronous-unwind-tables", "-fexceptions"][..],
                true,
            ),
            (
                "--gcc-mode",
                &[
                    "-fexceptions",
                    "-fno-asynchronous-unwind-tables",
                    "-fno-unwind-tables",
                ][..],
                true,
            ),
            (
                "--gcc-mode",
                &[
                    "-fexceptions",
                    "-fno-exceptions",
                    "-fno-asynchronous-unwind-tables",
                ][..],
                false,
            ),
            ("--clang-mode", &[][..], true),
            (
                "--clang-mode",
                &["-fno-asynchronous-unwind-tables"][..],
                false,
            ),
            ("--clang-mode", &["-ffreestanding"][..], false),
            ("--clang-mode", &["-ffreestanding", "-fhosted"][..], true),
            (
                "--clang-mode",
                &["-ffreestanding", "-fasynchronous-unwind-tables"][..],
                true,
            ),
            (
                "--clang-mode",
                &["-ffreestanding", "-funwind-tables"][..],
                true,
            ),
            (
                "--clang-mode",
                &["-ffreestanding", "-fexceptions"][..],
                true,
            ),
            // GCC's old name for `-fexceptions`, and its negation.
            (
                "--gcc-mode",
                &["-fno-asynchronous-unwind-tables", "-fhandle-exceptions"][..],
                true,
            ),
            (
                "--gcc-mode",
                &[
                    "-fhandle-exceptions",
                    "-fno-handle-exceptions",
                    "-fno-asynchronous-unwind-tables",
                ][..],
                false,
            ),
            ("--tcc-mode", &[][..], true),
            (
                "--tcc-mode",
                &["-fno-asynchronous-unwind-tables"][..],
                false,
            ),
        ] {
            // TCC's driver takes no `--target`: it compiles for the host.
            let tcc = mode == "--tcc-mode";
            if tcc && !host() {
                continue;
            }
            let mut args = vec![mode, "-c", "a.c", "-o", "a.o"];
            if !tcc {
                args.insert(1, LINUX);
            }
            args.extend_from_slice(options);
            let output = directory.bcc(&args);
            assert!(
                output.status.success(),
                "{args:?}: {}",
                text(&output.stderr)
            );
            let sections = sections(&directory.read("a.o"));
            assert_eq!(
                sections.iter().any(|section| section == ".eh_frame"),
                kept,
                "{args:?}: {sections:?}"
            );
        }
    }

    /// GCC takes `-fhandle-exceptions` as `-fexceptions`, with its warning.
    #[test]
    fn gcc_renames_handle_exceptions() {
        let directory = Directory::new("handle-exceptions");
        directory.write("a.c", CALLS);
        let output = directory.bcc(&[
            "--gcc-mode",
            LINUX,
            "-fno-asynchronous-unwind-tables",
            "-fhandle-exceptions",
            "-c",
            "a.c",
        ]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        assert!(
            text(&output.stderr).contains(
                "warning: '-fhandle-exceptions' has been renamed '-fexceptions' (and is now on by \
                 default)"
            ),
            "{}",
            text(&output.stderr)
        );
    }

    /// clang-cl decides as its driver does: `/EHs`, `/EHa` and `/GX` give C
    /// exceptions, which keep the tables of a function that calls (`/kernel`
    /// is refused), and `/clang:-ffreestanding` drops them unless a later
    /// `/clang:-fhosted` or an unwind-table option says otherwise; the bare
    /// Clang spellings are ignored, as clang-cl ignores them. Measured with
    /// clang-cl 23.1.5.
    #[test]
    fn clang_cl_follows_its_driver() {
        let directory = Directory::new("clang-cl");
        directory.write("a.c", CALLS);
        const OFF: &str = "/clang:-fno-asynchronous-unwind-tables";
        for (options, kept) in [
            (&[][..], true),
            (&[OFF][..], false),
            (&["/EHsc", OFF][..], true),
            (&["/EHs", OFF][..], true),
            (&["/EHa", OFF][..], true),
            (&["/EHs-c-", OFF][..], false),
            (&["/EHsc", "/EHs-", OFF][..], false),
            (&["/EHa", "/EHs-", OFF][..], true),
            (&["/GX", OFF][..], true),
            (&["/EHs-", "/GX", OFF][..], false),
            (&["/clang:-ffreestanding"][..], false),
            (&["/clang:-ffreestanding", "/clang:-fhosted"][..], true),
            (
                &[
                    "/clang:-ffreestanding",
                    "/clang:-fasynchronous-unwind-tables",
                ][..],
                true,
            ),
            (
                &["/clang:-ffreestanding", "/clang:-funwind-tables"][..],
                true,
            ),
            (&["/EHsc", "/clang:-ffreestanding"][..], true),
            (&["-ffreestanding"][..], true),
            (&["-fno-asynchronous-unwind-tables"][..], true),
        ] {
            let mut args = vec!["--clang-cl-mode", "/c", "a.c", "/Fo:a.obj"];
            args.extend_from_slice(options);
            let output = directory.bcc(&args);
            assert!(
                output.status.success(),
                "{args:?}: {}",
                text(&output.stderr)
            );
            let sections = sections(&directory.read("a.obj"));
            assert_eq!(
                sections.iter().any(|section| section.starts_with(".pdata")),
                kept,
                "{args:?}: {sections:?}"
            );
        }
        let output = directory.bcc(&["--clang-cl-mode", "/EHr", "/c", "a.c"]);
        assert!(!output.status.success());
        assert!(
            text(&output.stderr).contains("invalid value 'r' in '/EH'"),
            "{}",
            text(&output.stderr)
        );
    }

    /// File-scope assembly that selects `.eh_frame`, selects `.debug_frame`,
    /// or defines a function with its own call-frame directives: the
    /// assembler's last `.cfi_sections` decides for the whole file, and the
    /// compiler writes its own selector before its first function, as LLVM
    /// does, so the counts of FDEs in each section are Clang 23.1.5's on
    /// every path.
    #[test]
    fn file_scope_assembly_meets_the_selector_as_in_clang() {
        let directory = Directory::new("file-scope");
        let f = "int f(int x) { return x + 1; }\n";
        directory.write(
            "eh.c",
            &format!("__asm__(\".cfi_sections .eh_frame\");\n{f}"),
        );
        directory.write(
            "debug.c",
            &format!("__asm__(\".cfi_sections .debug_frame\");\n{f}"),
        );
        directory.write(
            "own.c",
            &format!("__asm__(\".globl g\\ng:\\n.cfi_startproc\\nret\\n.cfi_endproc\");\n{f}"),
        );
        let off = "-fno-asynchronous-unwind-tables";
        for (source, options, eh_frame, debug_frame) in [
            ("eh.c", &[][..], 1, 0),
            ("eh.c", &[off][..], 0, 0),
            ("eh.c", &["-g", off][..], 0, 1),
            ("debug.c", &[][..], 0, 1),
            ("debug.c", &[off][..], 0, 0),
            ("debug.c", &["-g", off][..], 0, 1),
            ("own.c", &[][..], 2, 0),
            ("own.c", &[off][..], 1, 0),
            ("own.c", &["-g", off][..], 0, 2),
        ] {
            for back_end in [&[][..], &["--backend=native"]] {
                let mut args = vec![LINUX, "-c", source, "-o", "a.o"];
                args.extend_from_slice(back_end);
                args.extend_from_slice(options);
                directory.built(&args);
                let object = directory.read("a.o");
                assert_eq!(
                    (fdes(&object, ".eh_frame"), fdes(&object, ".debug_frame")),
                    (eh_frame, debug_frame),
                    "{args:?}"
                );
            }
        }
    }

    /// What a program without tables still does: it runs, `longjmp` leaves
    /// a deeper frame, a `cleanup` handler runs at the end of its scope, and
    /// `__builtin_return_address` names the caller; glibc's `backtrace`,
    /// which reads the tables, stops early. Objects with and without tables
    /// link together.
    #[test]
    fn programs_without_tables_run() {
        if !host() {
            return;
        }
        let directory = Directory::new("programs");
        directory.write("main.c", PROGRAM);
        directory.write("other.c", OTHER);
        for back_end in [&["--llvm-opt=O0"][..], &["--backend=native"]] {
            let mut depths = Vec::new();
            for omitted in [false, true] {
                let mut args = vec![LINUX, "main.c", "other.c", "-o", "program"];
                args.extend_from_slice(back_end);
                if omitted {
                    args.push("-fno-asynchronous-unwind-tables");
                }
                directory.built(&args);
                let output = run_native(&mut Command::new(directory.path("program"))).unwrap();
                assert_eq!(output.status.code(), Some(0), "{args:?}");
                let printed = text(&output.stdout);
                let depth = printed
                    .strip_prefix("ok ")
                    .and_then(|depth| depth.trim().parse::<u32>().ok())
                    .unwrap_or_else(|| panic!("{args:?}: {printed}"));
                depths.push(depth);
            }
            assert!(depths[1] < depths[0], "{back_end:?}: {depths:?}");
            // One object with tables and one without.
            for (main, other) in [(true, false), (false, true)] {
                for (source, omitted) in [("main.c", main), ("other.c", other)] {
                    let mut args = vec![LINUX, "-c", source];
                    args.extend_from_slice(back_end);
                    if omitted {
                        args.push("-fno-asynchronous-unwind-tables");
                    }
                    directory.built(&args);
                }
                directory.built(&[LINUX, "main.o", "other.o", "-o", "mixed"]);
                let output = run_native(&mut Command::new(directory.path("mixed"))).unwrap();
                assert_eq!(output.status.code(), Some(0), "{back_end:?}");
            }
        }
    }

    /// A linker script that places only code and data, and refuses any
    /// other section, links freestanding objects only without tables.
    #[test]
    fn a_linker_script_without_eh_frame_links_only_without_tables() {
        if !host() {
            return;
        }
        let directory = Directory::new("script");
        directory.write(
            "start.c",
            "int counter;\nstatic int step(int x) { return x + 1; }\nvoid _start(void) { counter \
             = step(counter); for (;;) {} }\n",
        );
        directory.write(
            "link.ld",
            "ENTRY(_start)\nSECTIONS {\n  . = 0x400000;\n  .text : { *(.text*) }\n  .rodata : { \
             *(.rodata*) }\n  .data : { *(.data*) }\n  .got : { *(.got) }\n  .bss : { *(.bss*) \
             *(COMMON) }\n  .symtab 0 : { *(.symtab) }\n  .strtab 0 : { *(.strtab) }\n  .shstrtab \
             0 : { *(.shstrtab) }\n  /DISCARD/ : { *(.note.GNU-stack) *(.comment) \
             *(.llvm_addrsig) }\n}\n",
        );
        for back_end in [&[][..], &["--backend=native"]] {
            for omitted in [false, true] {
                let mut args = vec![
                    LINUX,
                    "-ffreestanding",
                    "-fno-pic",
                    "-nostdlib",
                    "-static",
                    "-no-pie",
                    "-Wl,-T,link.ld,--orphan-handling=error",
                    "start.c",
                    "-o",
                    "start",
                ];
                args.extend_from_slice(back_end);
                if omitted {
                    args.extend(["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"]);
                }
                let output = directory.bcc(&args);
                assert_eq!(
                    output.status.success(),
                    omitted,
                    "{args:?}: {}",
                    text(&output.stderr)
                );
                if !omitted {
                    assert!(text(&output.stderr).contains(".eh_frame"), "{args:?}");
                }
            }
        }
    }

    /// Under `-g` without tables, `readelf` decodes a call-frame rule for
    /// every function from `.debug_frame`, when it is installed.
    #[test]
    fn debug_frame_describes_every_function() {
        let directory = Directory::new("debug-frame");
        directory.write("main.c", FRAMES);
        for back_end in BACK_ENDS {
            let mut args = vec![
                LINUX,
                "-g",
                "-fno-asynchronous-unwind-tables",
                "-c",
                "main.c",
                "-o",
                "main.o",
            ];
            args.extend_from_slice(back_end);
            directory.built(&args);
            let Some(frames) = directory.tool("readelf", &["--debug-dump=frames-interp"], "main.o")
            else {
                eprintln!("skipping: readelf cannot read the object");
                return;
            };
            assert!(frames.contains(".debug_frame"), "{back_end:?}: {frames}");
            assert!(!frames.contains(".eh_frame"), "{back_end:?}: {frames}");
            // The five functions of `FRAMES`, each with its CFA at `rsp+8`
            // on entry: the first row after its header.
            let entries = frames
                .split(" FDE ")
                .skip(1)
                .map(|fde| fde.lines().nth(2).unwrap_or_default())
                .collect::<Vec<_>>();
            assert_eq!(entries.len(), 5, "{back_end:?}: {frames}");
            for entry in entries {
                assert!(entry.contains(" rsp+8 "), "{back_end:?}: {entry}\n{frames}");
            }
        }
    }

    /// A program whose frames `backtrace`, `longjmp` and a `cleanup` handler
    /// cross. It prints `ok` and how many frames `backtrace` found.
    const PROGRAM: &str = "\
#include <execinfo.h>
#include <setjmp.h>
#include <stdio.h>
extern int other(int);
static jmp_buf target;
static int released;
static int depth;
__attribute__((noinline)) static void walk(void)
{
  void *frames[64];
  depth = backtrace(frames, 64);
}
__attribute__((noinline)) static void jump(int value) { longjmp(target, value); }
__attribute__((noinline)) static void *deeper(int n)
{
  if (n > 0)
    return deeper(n - 1);
  walk();
  jump(other(2));
  return __builtin_return_address(0);
}
static void release(int *p) { released += *p; }
int main(void)
{
  {
    int __attribute__((cleanup(release))) held = 5;
  }
  if (released != 5)
    return 1;
  if (setjmp(target) != 3)
    deeper(3);
  else
    printf(\"ok %d\\n\", depth);
  return 0;
}
";

    /// Five functions of different frame shapes, without the C library's
    /// headers, which a compile-only check cannot assume.
    const FRAMES: &str = "\
extern int take(char *, int);
int leaf(int a) { return a * 3; }
int framed(int n) { char b[32]; return take(b, n); }
int dynamic(int n) { char v[n]; return take(v, n); }
int early(int n) { if (n < 0) return 0; char b[16]; return take(b, n) + n; }
int main(void) { return leaf(1) + framed(2) + dynamic(3) + early(4); }
";

    const OTHER: &str = "int other(int x) { return x + 1; }\n";

    /// The programs run on an x86-64 Linux host.
    fn host() -> bool {
        let runs = cfg!(all(target_arch = "x86_64", target_os = "linux"));
        if !runs {
            eprintln!("skipping: the programs run on an x86-64 Linux host");
        }
        runs
    }

    /// How many FDEs an ELF64 object's section `name` holds, 0 if it has
    /// none: `.eh_frame` records whose CIE pointer is not 0 (LSB 5.0
    /// §10.6.1), or `.debug_frame` records whose CIE id is not `0xffffffff`
    /// (DWARF 5 §6.4.1), 32-bit DWARF.
    fn fdes(object: &[u8], name: &str) -> usize {
        let u16_at = |at: usize| u16::from_le_bytes(object[at..at + 2].try_into().unwrap());
        let u32_at = |at: usize| u32::from_le_bytes(object[at..at + 4].try_into().unwrap());
        let u64_at = |at: usize| u64::from_le_bytes(object[at..at + 8].try_into().unwrap());
        let table = usize::try_from(u64_at(0x28)).unwrap();
        let size = usize::from(u16_at(0x3A));
        let names = table + size * usize::from(u16_at(0x3E));
        let names = usize::try_from(u64_at(names + 0x18)).unwrap();
        let Some(header) = (0..usize::from(u16_at(0x3C)))
            .map(|index| table + size * index)
            .find(|&header| {
                let at = names + u32_at(header) as usize;
                object[at..].starts_with(name.as_bytes()) && object[at + name.len()] == 0
            })
        else {
            return 0;
        };
        let start = usize::try_from(u64_at(header + 0x18)).unwrap();
        let end = start + usize::try_from(u64_at(header + 0x20)).unwrap();
        let cie = if name == ".debug_frame" { u32::MAX } else { 0 };
        let mut at = start;
        let mut count = 0;
        while at + 8 <= end {
            let length = u32_at(at) as usize;
            if length == 0 {
                break;
            }
            if u32_at(at + 4) != cie {
                count += 1;
            }
            at += 4 + length;
        }
        count
    }

    /// The names of an ELF64 or AMD64 COFF object's sections.
    fn sections(object: &[u8]) -> Vec<String> {
        let u16_at = |at: usize| u16::from_le_bytes(object[at..at + 2].try_into().unwrap());
        let u32_at = |at: usize| u32::from_le_bytes(object[at..at + 4].try_into().unwrap());
        let u64_at = |at: usize| u64::from_le_bytes(object[at..at + 8].try_into().unwrap());
        let name_at = |at: usize| {
            let end = object[at..].iter().position(|&byte| byte == 0).unwrap();
            String::from_utf8_lossy(&object[at..at + end]).into_owned()
        };
        if object.starts_with(b"\x7fELF") {
            // ELF gABI, "ELF Header" and "Sections".
            let table = usize::try_from(u64_at(0x28)).unwrap();
            let size = usize::from(u16_at(0x3A));
            let count = usize::from(u16_at(0x3C));
            let names = table + size * usize::from(u16_at(0x3E));
            let names = usize::try_from(u64_at(names + 0x18)).unwrap();
            (0..count)
                .map(|index| name_at(names + u32_at(table + size * index) as usize))
                .filter(|name| !name.is_empty())
                .collect()
        } else {
            // PE Format, "COFF File Header" and "Section Table".
            assert_eq!(u16_at(0), 0x8664, "not an AMD64 COFF object");
            let count = usize::from(u16_at(2));
            let strings = u32_at(8) as usize + 18 * u32_at(12) as usize;
            let table = 20 + usize::from(u16_at(16));
            (0..count)
                .map(|index| {
                    let header = &object[table + 40 * index..table + 40 * index + 8];
                    let short = header.split(|&byte| byte == 0).next().unwrap();
                    let short = String::from_utf8_lossy(short).into_owned();
                    match short.strip_prefix('/') {
                        | Some(offset) => name_at(strings + offset.parse::<usize>().unwrap()),
                        | None => short,
                    }
                })
                .collect()
        }
    }

    struct Directory(PathBuf);

    impl Drop for Directory {
        fn drop(&mut self) {
            drop(std::fs::remove_dir_all(&self.0));
        }
    }

    impl Directory {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let directory = std::env::temp_dir().join(format!(
                "bcc-unwind-tables-{}-{}-{name}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&directory).unwrap();
            Self(directory)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }

        fn write(&self, name: &str, contents: &str) {
            std::fs::write(self.path(name), contents).unwrap();
        }

        fn read(&self, name: &str) -> Vec<u8> {
            std::fs::read(self.path(name)).unwrap()
        }

        fn bcc(&self, args: &[&str]) -> Output {
            run_native(
                Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
                    .args(args)
                    .current_dir(&self.0)
                    .env("NO_COLOR", "1")
                    .env_remove("CLICOLOR_FORCE")
                    .env_remove("CPATH")
                    .env_remove("C_INCLUDE_PATH"),
            )
            .unwrap()
        }

        /// Runs bcc, which must succeed.
        fn built(&self, args: &[&str]) {
            let output = self.bcc(args);
            assert!(
                output.status.success(),
                "{args:?}: {}",
                text(&output.stderr)
            );
        }

        /// The standard output of a compilation that must succeed.
        fn output(&self, args: &[&str]) -> String {
            let output = self.bcc(args);
            assert!(
                output.status.success(),
                "{args:?}: {}",
                text(&output.stderr)
            );
            text(&output.stdout)
        }

        /// The stdout of `tool` on the file `name` here, or `None` if the tool
        /// is missing or cannot read the file.
        fn tool(&self, tool: &str, args: &[&str], name: &str) -> Option<String> {
            let output = Command::new(tool)
                .args(args)
                .arg(self.path(name))
                .current_dir(&self.0)
                .output()
                .ok()?;
            output
                .status
                .success()
                .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
        }
    }

    /// Output bytes as text, with Windows line ends made plain.
    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }
}
