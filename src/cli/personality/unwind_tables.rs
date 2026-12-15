//! Whether a compiler personality's command line keeps the unwind tables,
//! computed once as each driver computes it, and the options that make bcc's
//! own command line ([`crate::cli`]'s `omits_unwind_tables`) agree.
//!
//! Clang's driver gives its front end a level, `-funwind-tables=2`
//! (asynchronous), `=1` (synchronous) or none (Clang 23,
//! `clang/lib/Driver/ToolChains/Clang.cpp`, measured with `-###` against the
//! pinned Clang 23.1.5; the table in the tests is that capture):
//!
//! ```text
//! asynchronous = last of -f[no-]asynchronous-unwind-tables,
//!                else the target's default and not freestanding
//! synchronous  = last of -f[no-]unwind-tables, else false
//! level        = asynchronous ? 2 : synchronous ? 1 : 0
//! ```
//!
//! The default is asynchronous on every x86-64 target and none on
//! WebAssembly; freestanding is the last of `-ffreestanding` and `-fhosted`.
//! GCC's driver reads the same two pairs, with tables by default on x86-64
//! whether or not the code is freestanding (GCC manual, "Code Gen
//! Options"). Exceptions keep the tables of every function that may unwind
//! whatever the level, which is every bcc function: Clang's `-fexceptions`
//! (`/EHs`, `/EHa` or `/GX` under clang-cl) and GCC's `-fexceptions` or
//! `-fhandle-exceptions`.

use crate::target::Target;

/// Which driver's rule applies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Driver {
    /// Clang's, also clang-cl's, zig cc's and icx's.
    Clang,
    /// GCC's.
    Gcc,
}

/// What a command line says about the unwind tables, read in order.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct UnwindTables {
    /// The last of `-f[no-]asynchronous-unwind-tables`.
    asynchronous:          Option<bool>,
    /// The last of `-f[no-]unwind-tables`.
    synchronous:           Option<bool>,
    /// The last of `-ffreestanding` (true) and `-fhosted`.
    freestanding:          bool,
    /// Exceptions are enabled, by the personality's own reading.
    pub(super) exceptions: bool,
}

impl UnwindTables {
    /// The unwind-table state of bcc's options `options`, in order, with
    /// `exceptions` as the personality read them.
    pub(super) fn of<'a>(options: impl IntoIterator<Item = &'a str>, exceptions: bool) -> Self {
        let mut tables = Self {
            exceptions,
            ..Self::default()
        };
        for option in options {
            tables.read(option);
        }
        tables
    }

    /// Reads `option` if it is one of these.
    fn read(&mut self, option: &str) {
        match option {
            | "-fasynchronous-unwind-tables" => self.asynchronous = Some(true),
            | "-fno-asynchronous-unwind-tables" => self.asynchronous = Some(false),
            | "-funwind-tables" => self.synchronous = Some(true),
            | "-fno-unwind-tables" => self.synchronous = Some(false),
            | "-ffreestanding" => self.freestanding = true,
            | "-fhosted" => self.freestanding = false,
            | _ => {},
        }
    }

    /// The level `driver` gives the front end for `target`: 2 for
    /// asynchronous tables, 1 for synchronous ones, 0 for none.
    pub(super) fn level(self, driver: Driver, target: Target) -> u8 {
        let default = !target.is_wasm() && (driver == Driver::Gcc || !self.freestanding);
        if self.asynchronous.unwrap_or(default) {
            2
        } else {
            u8::from(self.synchronous.unwrap_or(false))
        }
    }

    /// Whether `driver` keeps the tables for `target`.
    fn kept(self, driver: Driver, target: Target) -> bool {
        self.level(driver, target) > 0 || self.exceptions
    }

    /// The options to add after the others so that bcc keeps the tables
    /// exactly when `driver` would. WebAssembly has none either way.
    pub(super) fn correction(self, driver: Driver, target: Target) -> Option<&'static str> {
        if target.is_wasm() {
            return None;
        }
        let bcc_omits = self.asynchronous == Some(false) && self.synchronous != Some(true);
        match (self.kept(driver, target), bcc_omits) {
            | (true, true) => Some("-funwind-tables"),
            // bcc would keep them only through an option the driver also
            // reads, so `-fasynchronous-unwind-tables` is not given and
            // `-funwind-tables` is not the last of its pair.
            | (false, false) => Some("-fno-asynchronous-unwind-tables"),
            | _ => None,
        }
    }
}

/// clang-cl's exception handling switches, read as its driver reads them
/// (`parseClangCLEHFlags`): each `/EH` value's letters in order, `s` and
/// `a` each turning the other off, a trailing `-` negating a letter; `/GX`
/// and `/GX-` only without any `/EH`; `/kernel` turns them all off. C code
/// gets `-fexceptions` from synchronous or asynchronous handling.
#[derive(Clone, Copy, Default, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each is a separate switch of clang-cl's, read independently."
)]
pub(super) struct ClangClExceptions {
    synchronous:  bool,
    asynchronous: bool,
    any_eh:       bool,
    /// The last of `/GX` (true) and `/GX-`.
    gx:           Option<bool>,
    /// The last of `/kernel` (true) and `/kernel-`.
    kernel:       bool,
}

impl ClangClExceptions {
    /// Reads the `cl` option `option` (without its `/` or `-`); returns
    /// `Err` with the value clang-cl refuses (`invalid value 'r' in
    /// '/EH'`), and `Ok(true)` if it was one of these.
    pub(super) fn read<'a>(&mut self, option: &'a str) -> Result<bool, &'a str> {
        match option {
            | "GX" => self.gx = Some(true),
            | "GX-" => self.gx = Some(false),
            | "kernel" => self.kernel = true,
            | "kernel-" => self.kernel = false,
            | _ => {
                let Some(value) = option.strip_prefix("EH") else {
                    return Ok(false);
                };
                self.any_eh = true;
                let letters = value.as_bytes();
                let mut index = 0;
                while index < letters.len() {
                    let on = letters.get(index + 1) != Some(&b'-');
                    match letters[index] {
                        | b'a' => {
                            self.asynchronous = on;
                            if on {
                                self.synchronous = false;
                            }
                        },
                        | b's' => {
                            self.synchronous = on;
                            if on {
                                self.asynchronous = false;
                            }
                        },
                        | b'c' => {},
                        | _ => return Err(value),
                    }
                    index += if on { 1 } else { 2 };
                }
            },
        }
        Ok(true)
    }

    /// Whether C code gets `-fexceptions`.
    pub(super) fn enabled(self) -> bool {
        if self.kernel {
            return false;
        }
        if self.any_eh {
            self.synchronous || self.asynchronous
        } else {
            self.gx == Some(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ClangClExceptions,
        Driver,
        UnwindTables,
    };
    use crate::target::Target;

    /// `clang --target=T FLAGS -### -c t.c` with Clang 23.1.5: the
    /// `-funwind-tables=N` it passes, 0 for none.
    const CLANG: &[(Target, &[&str], u8)] = {
        use Target::{
            LinuxGnu as L,
            Wasm32Unknown as W,
            WindowsGnu as G,
            WindowsMsvc as M,
        };
        &[
            (L, &[], 2),
            (L, &["-ffreestanding"], 0),
            (L, &["-fno-asynchronous-unwind-tables"], 0),
            (L, &["-fno-unwind-tables"], 2),
            (
                L,
                &["-fno-asynchronous-unwind-tables", "-fno-unwind-tables"],
                0,
            ),
            (L, &["-funwind-tables"], 2),
            (
                L,
                &["-fno-asynchronous-unwind-tables", "-funwind-tables"],
                1,
            ),
            (L, &["-ffreestanding", "-fhosted"], 2),
            (L, &["-ffreestanding", "-fasynchronous-unwind-tables"], 2),
            (L, &["-ffreestanding", "-funwind-tables"], 1),
            (G, &[], 2),
            (G, &["-ffreestanding"], 0),
            (G, &["-fno-asynchronous-unwind-tables"], 0),
            (G, &["-fno-unwind-tables"], 2),
            (
                G,
                &["-fno-asynchronous-unwind-tables", "-funwind-tables"],
                1,
            ),
            (G, &["-ffreestanding", "-fhosted"], 2),
            (G, &["-ffreestanding", "-funwind-tables"], 1),
            (M, &[], 2),
            (M, &["-ffreestanding"], 0),
            (M, &["-fno-asynchronous-unwind-tables"], 0),
            (M, &["-fno-unwind-tables"], 2),
            (
                M,
                &["-fno-asynchronous-unwind-tables", "-funwind-tables"],
                1,
            ),
            (M, &["-ffreestanding", "-fhosted"], 2),
            (M, &["-ffreestanding", "-fasynchronous-unwind-tables"], 2),
            (W, &[], 0),
            (W, &["-funwind-tables"], 1),
            (
                W,
                &["-fno-asynchronous-unwind-tables", "-funwind-tables"],
                1,
            ),
            (W, &["-ffreestanding", "-fasynchronous-unwind-tables"], 2),
            (W, &["-ffreestanding", "-funwind-tables"], 1),
        ]
    };

    #[test]
    fn the_level_is_clangs() {
        for &(target, flags, level) in CLANG {
            let tables = UnwindTables::of(flags.iter().copied(), false);
            assert_eq!(
                tables.level(Driver::Clang, target),
                level,
                "{target:?} {flags:?}"
            );
        }
    }

    /// GCC 13.3 and 14.2: tables unless `-fno-asynchronous-unwind-tables`
    /// without a later `-funwind-tables`; `-ffreestanding` changes nothing.
    #[test]
    fn gcc_keeps_freestanding_tables() {
        for (flags, kept) in [
            (&[][..], true),
            (&["-ffreestanding"][..], true),
            (&["-fno-asynchronous-unwind-tables"][..], false),
            (
                &["-fno-asynchronous-unwind-tables", "-funwind-tables"][..],
                true,
            ),
        ] {
            let tables = UnwindTables::of(flags.iter().copied(), false);
            assert_eq!(
                tables.level(Driver::Gcc, Target::LinuxGnu) > 0,
                kept,
                "{flags:?}"
            );
        }
    }

    /// The correction makes bcc's rule agree, and exceptions keep the
    /// tables at level 0.
    #[test]
    fn the_correction_makes_bcc_agree() {
        for &(target, flags, level) in CLANG {
            for exceptions in [false, true] {
                let tables = UnwindTables::of(flags.iter().copied(), exceptions);
                let mut all = flags.to_vec();
                all.extend(tables.correction(Driver::Clang, target));
                let last = |pair: [&str; 2]| all.iter().rfind(|f| pair.contains(f)).copied();
                let bcc_omits = last([
                    "-fasynchronous-unwind-tables",
                    "-fno-asynchronous-unwind-tables",
                ]) == Some("-fno-asynchronous-unwind-tables")
                    && last(["-funwind-tables", "-fno-unwind-tables"]) != Some("-funwind-tables");
                if !target.is_wasm() {
                    assert_eq!(
                        !bcc_omits,
                        level > 0 || exceptions,
                        "{target:?} {flags:?} {exceptions}"
                    );
                }
            }
        }
    }

    /// `clang-cl /clang:-fno-asynchronous-unwind-tables FLAGS -### /c t.c`
    /// with Clang 23.1.5: whether it passes `-fexceptions`.
    #[test]
    fn clang_cl_exceptions_are_clang_cls() {
        for (flags, enabled) in [
            (&[][..], false),
            (&["EHsc"][..], true),
            (&["EHs"][..], true),
            (&["EHa"][..], true),
            (&["EHs-c-"][..], false),
            (&["EHsc", "EHs-"][..], false),
            (&["EHs", "EHs-"][..], false),
            (&["EHa-"][..], false),
            (&["EHsc-"][..], true),
            (&["EHc"][..], false),
            (&["GX"][..], true),
            (&["GX-"][..], false),
            (&["EHsc", "GX-"][..], true),
            (&["EHs", "EHc-"][..], true),
            (&["EHa", "EHs-"][..], true),
            (&["kernel", "EHsc"][..], false),
        ] {
            let mut exceptions = ClangClExceptions::default();
            for flag in flags {
                assert_eq!(exceptions.read(flag), Ok(true), "{flag}");
            }
            assert_eq!(exceptions.enabled(), enabled, "{flags:?}");
        }
        assert_eq!(ClangClExceptions::default().read("EHr"), Err("r"));
        assert_eq!(ClangClExceptions::default().read("W4"), Ok(false));
    }
}
