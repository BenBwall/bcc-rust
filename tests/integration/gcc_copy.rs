//! GCC's `copy` under its identity, against what GCC 14 does
//! (`attributes/copy.rs`, `catalog/copy.rs`): layout carried from an object
//! or a type, entity attributes applied as though written, and what bcc
//! cannot carry refused by name.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    reason = "Tests own command inputs and captured output."
)]
mod tests {
    use std::process::{
        Command,
        Output,
    };

    /// The layouts of `tests/fixtures/semantic/gcc-copy-layout.c`, whose
    /// assertions GCC 14 passes: a member copying an object of a packed,
    /// 2-aligned structure is packed and 2-aligned (`review/C/hand/
    /// copy-type.c`), and alignment carries from a variable, a type and a
    /// copy of a copy. Clang does not know `copy`, so its identity keeps
    /// the plain layout, as Clang does.
    #[test]
    fn copy_carries_layout_as_gcc_does() {
        let source = include_str!("../fixtures/semantic/gcc-copy-layout.c");
        let gcc = bcc("gcc", &["-fsyntax-only"], source);
        assert_eq!(gcc.status.code(), Some(0), "{}", text(&gcc.stderr));
        let clang = bcc("clang", &["-fsyntax-only", "-w"], source);
        assert_eq!(clang.status.code(), Some(1), "{}", text(&clang.stderr));
    }

    /// A copied `section`, `constructor` and function `aligned` take effect
    /// on the copy, as in GCC 14's assembly.
    #[test]
    fn copy_applies_entity_attributes_as_written() {
        let source = "__attribute__((section(\".text.s\"), used)) static int s(int a) { return a; \
                      }
__attribute__((copy(s))) static int d(int a) { return a + 1; }
__attribute__((constructor)) static void init(void) {}
__attribute__((copy(init))) static void init2(void) {}
__attribute__((aligned(64))) void al(void) {}
__attribute__((copy(al))) void al2(void) {}
";
        let output = bcc("gcc", &["-S", "--backend=native", "-o", "-"], source);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        let assembly = text(&output.stdout);
        let before = |label: &str| {
            let at = assembly
                .find(&format!("\n{label}:"))
                .unwrap_or_else(|| panic!("{label}"));
            assembly[..at]
                .rsplit_once(".section")
                .map(|(_, section)| section.to_owned())
        };
        assert!(
            before("d").is_some_and(|section| section.trim_start().starts_with(".text.s")),
            "{assembly}"
        );
        assert_eq!(
            assembly.matches(".section\t.init_array").count(),
            2,
            "{assembly}"
        );
        // The directives just before the label, after the one before it.
        let preamble = |label: &str| {
            let at = assembly
                .find(&format!("\n{label}:"))
                .unwrap_or_else(|| panic!("{label}"));
            let start = assembly[..at].rfind(":\n").map_or(0, |start| start + 2);
            assembly[start..at].to_owned()
        };
        assert!(preamble("al2").contains(".p2align\t6, 0x90"), "{assembly}");
    }

    /// What bcc cannot carry through `copy` is refused by name: a
    /// structure type's byte order, and an argument bcc does not resolve.
    #[test]
    fn copy_refuses_what_it_cannot_carry() {
        for source in [
            "struct __attribute__((scalar_storage_order(\"big-endian\"))) B { int i; };
struct __attribute__((copy((struct B *)0))) C { int i; } c = { 1 };
",
            "int t;\n__attribute__((copy(t + 1))) int u;\nint g(void) { return u; }\n",
        ] {
            let output = bcc("gcc", &["--emit=ir"], source);
            let stderr = text(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{source}: {stderr}");
            assert!(
                stderr.contains("the `copy` attribute"),
                "{source}: {stderr}"
            );
        }
    }

    fn bcc(identity: &str, flags: &[&str], source: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .args([
                "--target=x86_64-unknown-linux-gnu",
                &format!("--compiler-identity={identity}"),
                "-std=gnu17",
            ])
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CLICOLOR_FORCE")
            .output()
            .unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).replace("\r\n", "\n")
    }
}
