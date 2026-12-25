# bcc-rust

`bcc-rust` is an experimental Rust implementation of a C compiler
supporting C89/C90, C95, C99, C11, C17/C18, C23 and a documented C2y draft
subset, plus GNU and opt-in MSVC extensions. Its recursive descent language
parser builds syntax trees; semantic analysis covers declarations, expressions,
initializers, statements and functions. The middle end lowers the analyzed
program to its own IR, optimizes it and lowers the target's calling convention
(x86-64 System V, Win64 and WebAssembly). An interpreter runs the IR, and three
back ends compile it: LLVM through LLVM-C, bcc's own x86-64 code generator, and
bcc's own WebAssembly code generator. The bundled clang links native
executables. Lowering refuses what it does not translate (decimal floating
types and MSVC `__asm` blocks, among others) with a
diagnostic; see [middle-end.md](middle-end.md).

See [language-standards.md](language-standards.md) for language modes, extension
flags, shared configuration, implementation details and remaining semantic
boundaries. The CLI defaults to `gnu17`; library configuration defaults to strict
C99. Pass `-std=c23`, `-std=c2y`, or any documented GCC standard alias to select a
mode. `-pedantic`/`-Wpedantic` warn on extensions; `-pedantic-errors` makes them
errors. MSVC syntax is independently enabled with `-fms-extensions` or its ten
individual feature flags; later flags win. Translation targets a hosted
execution environment by default; `-ffreestanding` selects a freestanding one
and `-fhosted` restores hosted, the later flag winning.

## Current status

The CLI accepts a C source file or an input string, runs preprocessing, the
language parser, and semantic analysis, and prints diagnostics. Pass
`--semantic-types` for resolved declarations and types, `--syntax-tree` for a stable,
source-oriented tree, `--syntax-locations` to add locations to either, `--raw-syntax` for
the raw Rust debug form of the tree, or `--tokens` for parser-facing
preprocessing tokens. Normal operation does not dump internal storage. Every
view, like every other mode, exits with status 1 when it reported an error
(including `-pedantic-errors` and `-Werror` diagnostics) and 0 otherwise.

Code generation runs only when asked for, after the same diagnostics:

```sh
bcc-rust x.c --emit=ir                 # the bcc IR, to stdout
bcc-rust x.c --emit=ir-abi             # the bcc IR after ABI lowering
bcc-rust x.c --emit=llvm               # LLVM IR, to stdout
bcc-rust x.c --emit=llvm-opt -O2       # LLVM IR after LLVM's IR pipeline
bcc-rust -c --emit-llvm x.c            # x.bc, LLVM bitcode (Clang's -c -emit-llvm)
bcc-rust x.c --interpret               # run main in the IR interpreter
bcc-rust x.c --target=x86_64-w64-windows-gnu -o x.exe [--llvm-opt=O2]
bcc-rust x.c --target=x86_64-w64-windows-gnu -c -o x.o
bcc-rust x.c --target=x86_64-w64-windows-gnu --backend=native -o x.exe
bcc-rust x.c --target=x86_64-unknown-linux-gnu --backend=native --emit=asm
bcc-rust x.c --target=wasm32-wasip1 -o x.wasm     # WebAssembly (WASI)
bcc-rust x.c --target=wasm32-unknown-unknown --emit=wat
bcc-rust lib.c -fPIC -shared -o libx.so   # a shared library (Linux)
bcc-rust -c a.c b.c                    # a.o and b.o, as GCC names them
bcc-rust -S a.c                        # a.s, LLVM's assembly
bcc-rust a.c b.o -lm -o app            # compile, then link in order
bcc-rust -E a.c [-P] [-o a.i]          # the preprocessed source
bcc-rust -E -dM a.c                    # the macros defined at the end
bcc-rust -MM a.c / -c -MMD a.c         # make dependency rules
bcc-rust -fsyntax-only a.c             # check only; exit 1 after an error
```

The driver takes several inputs and runs one job per input, as GCC does: C
sources (`.c`, `.h`, or any file after `-x c`; `-` reads stdin), preprocessed
C (`.i`, or `-x cpp-output`), assembly (`.s`, or `.S` and `.sx`, which the C
preprocessor reads first with the `-D`, `-U`, `-include` and header search
options; `-x assembler` and `-x assembler-with-cpp` reach the bundled clang,
whose preprocessed text `-E` prints, with `-P` and `-dM` as for C),
and objects, archives and libraries, which go to the linker in order with
`-l`, `-L`, `-Wl,`, `-Xlinker`, `-static`, `-rdynamic`, `-pthread` and
`-nostdlib`; `-pthread` also defines `_REENTRANT`, as in GCC and Clang.
The bundled LLD links unless `--linker=NAME` (the personalities'
`-fuse-ld=`) names another, which the bundled clang finds as Clang does
(`bfd`, `gold`, a path), for Linux targets only.
`-Wa,` and `-Xassembler` options go to the assembly inputs; C
sources, which bcc assembles itself, warn about any but `--noexecstack`.
Assembly inputs use the bundled clang's integrated assembler, or the
system's `as` under `-fno-integrated-as` or `--assembler=system`
(`--assembler=auto`, which `--gcc-mode` selects, falls back to the integrated
one with a note); `-B PREFIX`, `COMPILER_PATH` and `PATH` are searched for it
in that order, as GCC searches them. An
output that is one of the input files, even through a symbolic or hard link,
is refused before any job runs. `--sysroot` also selects the libraries the
bundled clang links against. `-c` and `-S` name each output after its source
in the working directory unless `-o` names the only one, and `-o -` writes
`-S` or `-E` output to stdout. `-E` writes GCC's line markers (`# 3
"a.c"`), unless `-P`, and keeps `#pragma pack` and `#pragma weak`; bcc reads
such markers back, so a `.i` file compiles with its original locations.
Preprocessed input is read as GCC's `-fpreprocessed` reads it: no trigraph
is replaced and no line spliced again, no macro is replaced, `-D`, `-U` and
`-include` do not apply, only line markers, `#pragma`, `#ident`, `#define`
and `#undef` starting in the first column are read (any other directive is
an error), and `-E` skips it with a warning.
`-E -dM` lists the macros in effect at the end, sorted by name. `-M`, `-MM`,
`-MD`, `-MMD`, `-MF`, `-MT`, `-MQ` and `-MP` write make rules as GCC does; the
`-MM` forms leave out system headers. The `-MD` file and target follow the
stage and `-o` as in GCC: `-c -o x.o` writes `x.d` for `x.o`, `-S -o x.s`
`x.d` for `x.s`, `-E -o x.i` `x.d` for the source's `.o`, and linking one
source with `-o app` `app.d` for `app`. Linking several sources writes one
rule per source, named after it (`a.d` for `a.o`), where GCC would overwrite
one `app.d`. `-MF -` and `-o -` write the rules to stdout.
`--syntax-only` (`-fsyntax-only`) analyzes like the default view. Every
mode exits with status 1 after an error, as GCC and Clang do.

Every back end receives the module after ABI lowering, which fixes how the
`--target` passes structures by value and `va_arg`; `--emit=ir` prints the
module before it, as the optimizer leaves it, and `--emit=ir-abi` after it.
`--interpret` prints what the program writes and exits with `main`'s status
(or `exit`'s), 70 when the interpreter stops the program for undefined
behaviour or an unsupported operation, and 134 on `abort`. `-o` builds the LLVM
module in-process with LLVM-C, verifies it, and emits an object; the bundled
`target/llvm/bin/clang` drives only final executable linking. Linking
needs the C library of the `--target`, so pass the host's triple (the default
target is `x86_64-unknown-linux-gnu`). `--opt=bcc` runs the bcc optimizer
(off by default); `--passes=fold,dce,...` runs a pass list once,
`--opt-bisect-limit=N` stops after N rewrites, and `--print-after-all` prints
each function to stderr after every pass, each implying `--opt=bcc`.
`bcc-rust --print-default-passes` prints the default pass list in `--passes`
syntax (it needs no input file), so scripts need not keep a copy.

`-O`/`-O1`, `-O2`, `-O3`, `-Os`, `-Oz` and `-Og` enable bcc's optimizer
and select the corresponding LLVM pipeline (`-Og` uses O1). `-O0` disables
both by default. The last `-O` wins; explicit `--opt` and `--llvm-opt`
override their respective defaults. Numeric levels accept leading zeros;
`-O4` and larger levels use O3 with Clang-compatible warning text.
`__OPTIMIZE__` is 1 when either optimizer is enabled, `__OPTIMIZE_SIZE__`
is 1 for size optimization, and `__NO_INLINE__` is 1 when optimization is
disabled. `-ffast-math` and its relatives give LLVM Clang's fast-math flags, and
the GCC and Clang personalities read `-Ofast` as `-O3 -ffast-math`
(see `language-standards.md`).

`--llvm-opt=none|O0|O1|O2|O3` selects the LLVM IR pipeline and code-generation level and `--llvm-codegen-only`
runs no LLVM IR passes, so `--opt=bcc --llvm-opt=O2
--llvm-codegen-only` is comparison arm A1 of
[middle-end.md](middle-end.md#comparison-arms). Errors, constructs lowering
does not support yet (such as returning an atomic structure by value) and clang failures exit
with status 1.

As in Clang, Linux code is position-independent executable code by default
(`-fPIE`). `-fpic`/`-fPIC` makes code a shared library can contain and
`-fno-pic` fixed-address code, which links with `-no-pie`; `-shared` links a
shared library. `-ftls-model=global-dynamic|local-dynamic|initial-exec|local-exec`
names the least specific thread-local access model, as in GCC and Clang
([middle-end.md](middle-end.md#module) has the rules). The native back end
builds shared libraries too: its `-fpic`/`-fPIC` code reaches preemptible
symbols through the GOT and PLT and thread-locals through `__tls_get_addr`.

`--backend=native` replaces LLVM with bcc's own x86-64 code generator
([design](docs/design/native-backend.md)): it writes AT&T assembly for System V
or Win64, which `--emit=asm` prints. For `-o` it encodes COFF objects itself on
the Windows targets, while on Linux the bundled clang assembles that assembly;
`--native-object` asks for direct objects on any target (ELF on Linux) and
`--no-native-object` for the assembler, and the last of the two wins. A module
with file-scope or inline `asm`, or a listing the encoder cannot represent (such as a
section name outside `[A-Za-z0-9_.$-]`), is assembled by default, and
`--native-object` refuses it. The bundled clang links executables. A dense
`switch` jumps through a position-independent table in read-only data, and
`-fno-jump-tables` keeps compare chains (in the LLVM and WebAssembly back ends
too). It compiles integer, pointer, `__int128`, `float`, `double`, x87 `long double`
and `__float128` (through libgcc's soft-float routines) code, variadic
definitions and variable length arrays; a module that uses anything else is
refused with `error: not yet supported by the native back end: ...` and status
1 before any output is written. bcc's x86 intrinsic headers run on every back
end, AVX-512's included ([design](docs/design/avx512.md)); the native back
end compiles them as scalar code and refuses a function that passes a
64-byte vector in a ZMM register.

Diagnostics are rendered like `rustc`'s: a lowercase message, the
`file:line:column` location, the quoted source line with `^` under the problem
and `-` under related input, and `= note:` / `= help:` lines, which cite the
C99 clause (N1256) where a rule was broken. Messages quote source spellings, so
output never depends on interned-string handles, arena indices, or host
`long double` layout. An error at exactly the same place as the one before it
is folded into that error, and the run ends with a summary such as
`2 errors and 1 warning generated.` Color is used on terminals unless
`NO_COLOR` is set; `CLICOLOR_FORCE` forces it.

`--tokens` prints one line per token: its location, kind, source spelling, and
for constants the value and C type (for example
`` <input>:1:1: floating constant `1.5L` = 0x1.8p+0 (long double) ``).
`long double` values print as exact hexadecimal without the C library's
`printf`. `--syntax-tree` spells operators, qualifiers, storage classes, and
constants as C, and `--syntax-locations` names the file for nodes outside the
main source.

`Parser::parse_translation_unit` returns an ordered `ParsedTranslationUnit`
whose roots borrow the syntax tree from the translation-unit arena. Declarations, prototype-style and old-style
function definitions, blocks, every C99 statement family, expressions, type
names, and initializers are parsed by recursive descent on the compilation
worker's reserved stack.
Malformed input retains repaired syntax where meaningful, produces a
provenance-only external error node for pure top-level garbage, and emits
structured FIFO diagnostics with recovery context.

Parser resource limits follow representation bounds: `usize` for root and
syntax-node counts and each provenance arena's `u32` index space. Nesting depth
is bounded by `--max-nesting-depth=N` (default 2^18 active productions), which
keeps recursion far inside the reserved stack: deeper input stops with a
resource diagnostic rather than a stack overflow. There is no fixed aggregate source-segment budget. Flat syntax
lists collect provenance once instead of repeatedly copying their growing prefix.

Phase 05 is complete. The parser meets the parser-relevant C99 minimum
translation floors, diagnoses invalid phase-7 input, and has deterministic
truncation/property coverage. The integrated language modes also cover C23
attributes and feature queries, resource embedding into initializers, modern
literals, GNU macros/keywords/imaginary constants, and MSVC macro pragmas and
empty variadic calls through the CLI. Semantic analysis follows parsing in the default CLI mode;
`--semantic-types` inspects resolved declaration types, linkage and duration.
See [semantic-analysis.md](semantic-analysis.md) for implemented boundaries and
validation gaps. [middle-end.md](middle-end.md) describes code generation,
with ABI lowering for x86-64 System V, Win64 and WebAssembly; lowering and
each back end refuse the constructs they do not translate.
This is not yet a production-ready or conforming C99 compiler.

### Driver personalities

bcc's command line can mimic another compiler's. `--gcc-mode`,
`--clang-mode`, `--msvc-mode` (`cl.exe`), `--clang-cl-mode`, `--tcc-mode`,
`--zig-cc-mode`, `--icx-mode` and `--icx-cl-mode` (Intel oneAPI's `icx` and
`icx-cl`), or running bcc under the name `gcc`, `cc`, `clang`, `cl`,
`clang-cl`, `tcc`, `zig-cc`, `icx`, `icx-cc` or `icx-cl` (a symbolic link; also
`bcc-gcc`, `gcc-14`, or a target prefix such as `x86_64-w64-mingw32-gcc`), or
as `zig cc`, select a personality. It reads that compiler's
options, including `cl`'s `/c /Fo /Fe /link` and `tcc -run`. Of the options
the compiler knows and bcc does not implement, it ignores those that cannot
change the program (warnings, diagnostics, tuning), warns
about hardening it does not apply (`-fstack-protector`, `/GS`), and refuses
the rest (`-fpack-struct=3`, `-mno-sse`, `/Gv`) with the compiler's kind of
error. It diagnoses unknown options as the compiler does, and claims the
compiler: `__GNUC__` 14 and the `_Float32`-family keyword types for GCC,
`_MSC_VER` 1933 with every Microsoft extension for `cl`, `__TINYC__` for
TCC, Clang 22.1.8 with zig's target queries, `-mcpu` and per-`-O` defaults
(UBSan and the stack protector in Debug, `NDEBUG` in release) for zig cc,
`__INTEL_LLVM_COMPILER` with Intel's `-O2` and fast floating-point defaults,
`-x` processor codes and `#10430` warning about classic `icc` options for icx,
the compiler's spelling of an unsigned plain `char` (`-funsigned-char`,
`cl /J`), and the compiler's diagnostic
format, default target, system header directories, output names and version
banners, which still name bcc. bcc's own `--compiler-identity` and
`--diagnostic-format` select the identity and format alone. bcc's own command
line names an option it does not know in the identity's words (`error:
unknown argument: '-fbogus'`, or GCC's `unrecognized command-line option`),
takes the `-m` options of the baseline x86-64 instruction set (`-msse2`,
`-mfxsr`, `-m64`) and refuses those that take one away (`-mno-sse2`, `-m32`);
its error limit (`-ferror-limit=N`, `-fmax-errors=N`) defaults to Clang's 20
reported errors under the Clang identities and to none under GCC's
([language-standards.md](language-standards.md#error-limit)).
[docs/design/driver-modes.md](docs/design/driver-modes.md) records each
compiler's conventions, the mapping, and every deviation.

## Prerequisites

- Rust 1.100.0, pinned in [`rust-toolchain.toml`](rust-toolchain.toml) and declared
  as the minimum supported version in [`Cargo.toml`](Cargo.toml).
- Clippy and Rust's `llvm-tools` component, both selected automatically by
  `rust-toolchain.toml`.
- Git, CMake 3.20 or newer, Ninja, Python, and a C++17 compiler for building
  Clang, libclang, and LLD from Rust's pinned LLVM sources. On Windows GNU,
  installed Visual Studio C++ Build Tools are preferred for this host-tool
  build; MinGW GCC/G++ can also bootstrap it. The first Cargo build compiles
  LLVM; later builds reuse the Ninja cache under ignored `target/llvm/`.
- For Windows GNU, MinGW headers. The build finds the installation through
  `gcc.exe` on `PATH`, or accepts `MINGW_ROOT` explicitly. GCC does not compile
  the C helper. MinGW must also supply G++ headers and static `libstdc++.a`,
  `libgcc_eh.a` and `libwinpthread.a`. A separate library-only LLVM build
  uses bundled Clang with the GNU ABI in `target/llvm-libs`, never the MSVC
  libraries in the tool cache. The cold build takes several minutes with
  eight jobs and about 1 GB of extra build/install storage on this host; later builds reuse the stamped
  installation. For MSVC, the Visual Studio C headers and SDK are required.
- On Linux, the target's static C runtime development libraries. Instead of
  building LLVM, a Linux host can use LLVM's official prebuilt release of the
  same version (`LLVM-23.1.5-Linux-X64` from the `llvmorg-23.1.5` GitHub
  release). Unpack it, point `target/llvm` at it, and write `23.1.5` to its
  `.installed-version`; the build then skips compiling LLVM and still checks
  every tool's version. If the release's `ld.lld` cannot load its ICU
  libraries (23.1.1's could not on Ubuntu 26.04; 23.1.5's links none), replace it with a link to the pinned
  toolchain's `lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld`, which is
  LLD 23.1.5 from the same LLVM revision as rustc. The build uses only
  `clang`, `llvm-ar`, `ld.lld`, `libclang`, and Clang's resource headers from
  the release. LLVM-C additionally uses its static LLVM libraries and
  `llvm-config`; distributions without them need the source library build.
- Nightly Rustfmt for the repository's unstable formatting options.
- A 64-bit host and target. Every arena and growable compiler buffer
  reserves 100 GiB of address space, which costs no memory until it is
  written, so 32-bit targets are not supported.

## Source submodules

[`vendor/rust`](vendor/rust) is a shallow, filtered submodule pinned to the
same commit as Rust 1.100.0 (`0ef1bc386059596dada8fb65b50425aab2ea637a`). Its
LLVM submodule pins `0a5579eb649d3634a9c30ac873300cc2944fa070` (LLVM 23.1.5).
Git pins both source revisions; the native build checks that Clang, libclang,
and the archiver report the same LLVM version as rustc.
Upgrading Rust requires updating the Rust submodule to the new compiler's
commit and checking out the LLVM revision that it pins. Then regenerate the
builtins Clang declares `const` or `pure` (`src/builtins/clang_purity.rs`)
with `python3 scripts/generate_clang_builtin_purity.py --llvm DIR`, where
`DIR` is the new toolchain with Clang's generated `include/clang/Basic`
headers; `--check` reports a stale file instead. No CI job checks it: the
distribution `build_support/llvm/tools.rs` installs has no Clang
development headers. A unit test does check that the file lists every
builtin bcc knows, so adding a builtin means regenerating it too.

Sparse patterns in [`build_support/rust.sparse`](build_support/rust.sparse)
retain Rust's LLVM gitlink, submodule metadata, and license files.
[`build_support/llvm.sparse`](build_support/llvm.sparse) retains the LLVM,
Clang, LLD, supporting build sources, the LLVM libc sources that LLVM's
configuration requires for its shared utilities, and LLD's required libunwind
header; tests, documentation, and examples are excluded except for small CMake
entrypoints required by configuration.
Git stores sparse-checkout settings locally, so prepare a fresh checkout with
these PowerShell commands:

```powershell
git clone --filter=blob:none --no-checkout --depth 1 --branch 1.100.0 https://github.com/rust-lang/rust.git vendor/rust
Get-Content build_support/rust.sparse | git -C vendor/rust sparse-checkout set --no-cone --stdin
git submodule update --init --checkout vendor/rust
git -C vendor/rust submodule init src/llvm-project
git init vendor/rust/src/llvm-project
git -C vendor/rust/src/llvm-project remote add origin https://github.com/rust-lang/llvm-project.git
git -C vendor/rust/src/llvm-project config remote.origin.promisor true
git -C vendor/rust/src/llvm-project config remote.origin.partialclonefilter blob:none
$llvmCommit = git -C vendor/rust rev-parse HEAD:src/llvm-project
git -C vendor/rust/src/llvm-project fetch --depth 1 --filter=blob:none origin $llvmCommit
Get-Content build_support/llvm.sparse | git -C vendor/rust/src/llvm-project sparse-checkout set --no-cone --stdin
git -C vendor/rust/src/llvm-project checkout --detach $llvmCommit
git submodule absorbgitdirs vendor/rust
```

## Build, test, and inspect

Run checks from the repository root:

```sh
cargo build
cargo test --all-targets
cargo test --features benchmarking-internals --test allocation_count
cargo +nightly fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features benchmarking-internals -- -D warnings
```

With `benchmarking-internals`, the `allocation_count` test asserts that
compiling a translation unit allocates nothing from the global allocator;
[its module documentation](tests/allocation_count.rs) lists what it covers.

On Windows, Cargo starts every test and binary through
[`scripts/cargo_runner.py`](scripts/cargo_runner.py) (so Python must be on
`PATH`), and `scripts/run.py` does the same for repository scripts. Both set
the process error mode that keeps a crashing C program, which tests and
benchmark harnesses compile and run, from opening a Windows Error Reporting
dialog; every process they start inherits it.

Cargo explicitly targets the host so build scripts and proc macros do not
receive the executable's LTO flags. Artifacts are consequently under
`target/<host-triple>/debug/` or `target/<host-triple>/release/`.
Explicit `embed-bitcode=yes` keeps this configuration compatible with Cargo's
debug and test profiles as well as release builds.
`RUSTFLAGS` and `CARGO_ENCODED_RUSTFLAGS` override Cargo configuration, even
when empty; unset them for the standard build. The native build rejects
overrides that remove linker LTO.

### The explorer and WebAssembly

The `explorer` feature builds the compiler without LLVM, the bundled clang,
the command line or host threads: preprocessing, parsing, semantic analysis,
the bcc IR and optimizer, ABI lowering, and the native x86-64 back end's
assembly and in-process ELF encoding. Its
[`bcc_rust::explorer`](src/explorer.rs) interface compiles one source and
returns each stage's output as the command line prints it (`--tokens`,
`--syntax-tree`, `--emit=ir|ir-abi|asm --backend=native`), each function's
machine code instruction by instruction, a per-function line map, and
structured diagnostics; the `serde` feature derives `Serialize` and
`Deserialize` for those types. `native` (the default) implies `explorer` and
adds `explorer::llvm_ir`, the `--emit=llvm` text. Without `native`, the C
floating bridge is replaced by a pure-Rust model of it
([`src/float_parsing/soft.rs`](src/float_parsing/soft.rs)), which native tests
compare with the bridge, `__DATE__` and `__TIME__` default to the Unix epoch,
and arena regions on WebAssembly are fixed 32 MiB allocations from linear
memory. The site's build needs only rustup's wasm32 target:

```sh
cargo build --lib --target wasm32-unknown-unknown --no-default-features --features explorer
(cd scripts/wasm_explorer_smoke && cargo build --release --target wasm32-unknown-unknown)
node scripts/wasm_explorer_smoke/run.mjs \
  scripts/wasm_explorer_smoke/target/wasm32-unknown-unknown/release/wasm_explorer_smoke.wasm
```

The smoke test runs the explorer in Node. In WebAssembly the explorer runs on
the module's own stack, so its default nesting limit is
`explorer::WASM_MAX_NESTING_DEPTH` (500) instead of the command line's 2^18;
it fits the default 1 MiB stack, and input past it is a diagnostic. Overflowing
the stack or a region instead traps, after which the instance must be
replaced. The smoke test needs the optimized (`--release`) build, on which
its time limits and stack budget are measured, and refuses an unoptimized
one. A dev build's frames are two to five times larger: with 1 MiB of stack
it traps ("memory access out of bounds") after 222 nested calls, so the
smoke module's `build.rs` links its dev build with an 8 MiB stack.

### Native C, static linking, and cross-language LTO

[`build_support/native.rs`](build_support/native.rs) compiles the C helper,
[`build_support/float_parsing.c`](build_support/float_parsing.c), with the `cc` crate and Clang `-flto=full` into a static archive of LLVM bitcode.
[`build_support/llvm/tools.rs`](build_support/llvm/tools.rs) uses the `cmake` crate and
LLVM's `install-distribution` target to build only Clang, its resource headers,
libclang, `llvm-ar`, and LLD from Rust's exact LLVM source revision. Only the
host's backend is enabled. Rust uses
`-C linker-plugin-lto -C lto=fat`, allowing the final linker to optimize across
the Rust/C boundary. The [Rust LTO documentation](https://doc.rust-lang.org/rustc/linker-plugin-lto.html)
describes this combination and why matching LLVM versions matters.

Under this combination, code generation can introduce calls to
`compiler_builtins` functions after LTO has already discarded
`rust_eh_personality`, which their unwind tables reference. Signed 128-bit
division and binary128 `fma`, `fmod` and `sqrt` are examples. The linker would then fail with
`undefined symbol: rust_eh_personality`. The Windows GNU and Linux flags in
[`.cargo/config.toml`](.cargo/config.toml) therefore force those objects in
before LTO, and
[`tests/integration/late_builtins.rs`](tests/integration/late_builtins.rs)
fails to link if the list stops covering them.

Cargo selects the source-built linker directly from `target/llvm/bin/`.
The C compiler, archiver, libclang, and linker all come from that pinned
build; no setup script or linker wrapper is needed. The shared LLVM cache is
locked while CMake builds and installs the tools, so
independent Cargo builds cannot write its outputs simultaneously.
Rust libraries and the native C helper are statically linked into the executable.
On Windows GNU, Windows' system DLLs—including `msvcrt.dll`—remain OS
dependencies; no LLVM, libclang, Rust, GCC, or pthread DLL needs to accompany
the executable. Linux uses the
matching Clang/LLD driver and requests a static CRT; MSVC also requests a static
CRT. The complete build and executable verification have been exercised on
`x86_64-pc-windows-gnu`; Linux and MSVC configurations require validation on
their respective hosts.

The backend uses `llvm-sys` 231.0.1 declarations and a thin scoped LLVM-C
wrapper. Cargo runs dependency build scripts first, so llvm-sys's
`no-llvm-linking` and `disable-alltargets-init` features let our build script
bootstrap the installation, then query `llvm-config --link-static --libnames`
for Core, Passes and X86 code generation. On Linux the tool installation
includes those libraries and `llvm-config`, so CI reuses its existing cache.
On Windows GNU, bundled `clang++ --target=x86_64-w64-windows-gnu` uses the
MinGW sysroot found through `MINGW_ROOT` or `gcc.exe` on PATH. Static runtime
archives are located with that GCC's `-print-file-name`; emulated TLS matches
GCC's libstdc++. LLVM's own allocations use the C++ heap; Rust compilation
buffers still use arenas. LLVM owners live outside arenas and dispose their
objects on every return path.

A small C++ bridge selects ELF initialization arrays, a target-machine option
LLVM-C does not expose. This makes constructor and destructor registrations use
the Linux runtime's `.init_array` and `.fini_array` sections.

libclang is loaded only by the binding generator during the build. It is not
linked into the resulting executable. Rust's `llvm-tools` component supplies
optional symbol and disassembly tools for inspecting the executable.

The source pin matters as well as the reported LLVM version: Rust may carry
LLVM changes that a same-version external Clang does not contain. Keep Clang,
libclang, the archiver, and LLD on Rust's pinned LLVM revision. When changing
this setup, verify that the C archive contains LLVM bitcode, inspect the linked
executable for cross-language optimization and dynamic dependencies, and run
float, double, and long-double hex-literal inputs with only the intended system
runtime available. A successful link alone does not demonstrate cross-language
LTO or a self-contained executable.

Float and double conversions go through the C helper as well. On MinGW it
selects the C99 conversion routines explicitly, so hex floats keep working
without relying on the linker's choice of a legacy Windows `strtod` symbol.

These are the canonical Phase 05 gates. Exercise the parser with either input
form, and opt into the desired inspection view:

```sh
cargo run -- --input 'typedef int T;
T *value;'
cargo run -- --syntax-tree --syntax-locations test-programs/test.c
cargo run -- --raw-syntax --input 'int value = 1;'
cargo run -- test-programs/test.c
cargo run -- --tokens --input '#define N 3
N + 1'
```

Header lookup follows Clang. `#include "name"` looks beside the including
file (the working directory for `--input`), then in each `-iquote` directory;
both forms then search, in order, each `-I` directory, `CPATH`, each
`-isystem` directory, `C_INCLUDE_PATH`, the embedded `<built-in>` resource
directory, the C library's directories, and each `-idirafter` directory. User
headers therefore take precedence over resource headers, and a resource header
can `#include_next` the C library's header of the same name. Compiling for
the host on an x86-64 Linux host (the default target on a glibc system), the
C library's directories are the host's, as Clang searches them:
`/usr/local/include`, the multiarch `/usr/include/x86_64-linux-gnu` and
`/usr/include`, so `#include <stdio.h>` needs no option, and the link finds
the host's C library as before. `--sysroot <dir>` replaces them with
`<dir>/usr/local/include`, `<dir>/usr/include/<multiarch>` (for a Linux
target, when it exists) and `<dir>/usr/include`, and is also the root the
bundled clang links against. Any other target is a cross target and searches
no library directory without `--sysroot`, so a C library elsewhere
(MinGW-w64, the MSVC UCRT, musl on a glibc host) is added with `--sysroot`,
`-idirafter` or `-isystem`. `-nostdinc`
removes the resource and library directories, `-nostdlibinc` only the library
directories, and `-nobuiltininc` only the resource directory; `-idirafter`
directories stay. The GCC single-dash spellings `-iquote`, `-isystem` and
`-idirafter` take their directory separately or joined, as `-I` does;
`--iquote`/`-q` and `--isystem`/`-s` remain. The working directory is never
searched implicitly. The environment variables use the platform path separator,
and, as in GCC, an empty element names the working directory. A missing
header's diagnostic lists every directory searched.

Build-system options `-D NAME`, `-DNAME`, `-D NAME=VALUE`, `-DNAME=VALUE`,
`-U NAME`, `-UNAME`, and `-include FILE` are supported. An omitted value means
`1`; an explicit empty value stays empty, and values may contain spaces and
additional `=` characters. Quote each argument for your shell. Function-like
definitions such as `'-DF(x)=((x)+1)'` use the normal macro parser. Definitions
and undefinitions run in their command-line order after predefined macros;
forced includes then run in their command-line order, as in GCC/Clang. A forced
include starts lookup in the working directory and then uses the quoted include
search path. Definitions and startup diagnostics have stable `<command line>`
provenance. Builtin protections still apply. `-imacros` is not implemented.

Headers found through `-isystem`, `C_INCLUDE_PATH`, the resource directory, the
C library's directories or `-idirafter`, and headers that use `#pragma GCC
system_header`, are system headers, as in GCC: their warnings and extension
diagnostics are withheld, even under `-pedantic-errors`, while errors are
still reported. See
[language-standards.md](language-standards.md#system-headers) for the rule,
including how macro expansions are attributed. Macro redefinitions are
warnings, and errors under `-pedantic-errors`, as in GCC and Clang. `__DATE__` and `__TIME__` are fixed once per translation unit. For reproducible output, `--source-date-epoch <seconds>` or the `SOURCE_DATE_EPOCH` variable pins them to that UTC time, and `__TIMESTAMP__` too under the Clang and clang-cl identities, as Clang does (GCC 14 and `cl` keep the file's time); the flag wins, a malformed variable is ignored, and a malformed flag value is an error. Files under [`test-programs/`](test-programs/) are useful manual inspection inputs, but they are not an automated conformance suite.

The resource directory holds the seven headers a freestanding implementation
provides: `<float.h>`, `<iso646.h>`, `<limits.h>`, `<stdarg.h>`, `<stdbool.h>`,
`<stddef.h>` and `<stdint.h>` (C99 §4p6, printed p. 7; PDF p. 19). `<stdalign.h>`
and `<stdnoreturn.h>` are also available, with the Clang language-mode macro
gates documented in [language-standards.md](language-standards.md), and so is
C23's `<stdbit.h>`, which defers to the C library's header where it has one
(glibc 2.39 and later) and otherwise, for the identities other than Clang's,
maps each function onto bcc's type-generic bit builtins.
`<mm_malloc.h>`, which GCC and Clang ship and MinGW-w64's `<malloc.h>`
includes, defines `_mm_malloc` and `_mm_free` over the C library's aligned
allocators. These are
embedded compiler resources; with `-ffreestanding`, or when no C library is
configured, no on-disk include directory is required. Hosted, each behaves like
Clang's resource header of the same name: `<limits.h>` and `<stdint.h>` chain
to the C library's header with `#include_next` (`<float.h>` too for MinGW-w64
and the MSVC runtime), and `<stddef.h>` and `<stdarg.h>` answer the partial
`__need_*` requests that glibc's headers make. Diagnostics and token dumps name
them `<built-in>/name.h`.

Select the C ABI with `--target`: `x86_64-unknown-linux-gnu` (default),
`x86_64-unknown-linux-musl`, `x86_64-w64-windows-gnu`,
`x86_64-pc-windows-msvc`, `wasm32-wasip1` or `wasm32-unknown-unknown`.
MinGW also accepts `x86_64-w64-mingw32` and `x86_64-pc-windows-gnu`, and
WASI `wasm32-wasi`. The `wasm32` targets compile with bcc's own WebAssembly
back end: `bcc-rust x.c --target=wasm32-wasip1 -o x.wasm` writes a WASI
command module linked with bcc's bundled C library (whose headers are
embedded as `<wasi-libc>/name.h`), which `node --no-warnings
scripts/wasm/run.mjs x.wasm` runs, and `--emit=wat` prints its text
(`middle-end.md`, "WebAssembly back end"). The features are Clang 23's
default CPU's; `-mtail-call` adds the tail-call proposal, as in Clang, for
`musttail` (`docs/research/wasm-arm-triage-2026-12-19.md` compares the rest
with Clang). The selected ABI controls long widths, long-double
precision, wide literals, record bit-fields, stdarg types and the
target-description and OS/ABI macros, in all language modes and independently
of the compiler host and language-extension flags. Compiler identity is a
separate contract that follows Clang: every language mode, including strict
ISO modes, claims GCC 4.2.1 (`__GNUC__` `4`), with `__GNUC_GNU_INLINE__`
before C99 and `__GNUC_STDC_INLINE__` from C99 on. `__STRICT_ANSI__` is
defined only in strict modes. Every mode also claims the pinned Clang 23.1.5
(`__clang__`, `__clang_major__` `23`, `__clang_version__`), so headers take
their Clang paths. On the MSVC target, `-fms-extensions` claims MSVC 19.33
(`_MSC_VER` `1933`), as Clang does; unlike Clang's driver, which turns the
extensions on for that target by default, bcc's own command line leaves them
to the flag (the Clang personality follows the driver). Other targets never
claim MSVC,
and every mode defines `__bcc__`, which tells bcc from Clang. See
[language-standards.md](language-standards.md) for the full list.
`offsetof` and the varargs intrinsics have semantic types; this front end does
not generate the code that performs varargs operations.

The preprocessor permits 200 simultaneously nested included headers, excluding
the main source file. An include beyond that limit produces a diagnostic and
processing continues with the remaining input. This exceeds C99's required
minimum of 15 nested includes; the ceiling also makes an unguarded recursive
include terminate without exhausting the process.

`__STDC__` is `1` and `__STDC_VERSION__` is `199901L` (or the selected
revision's value). `__STDC_HOSTED__` is `1` in the default hosted execution
environment and `0` with `-ffreestanding` (C99 §4p6, §5.1.2). A hosted
translation checks the portable signatures of `main` (§5.1.2.2.1); a
freestanding one leaves its startup function implementation-defined.
`__STDC_MB_MIGHT_NEQ_WC__` is `1`, permitting multibyte and wide-character
codes to differ. These predefined values describe the front end's selected
language and execution model; runtime support and code generation remain
unfinished.

Literal values use UTF-8 for source characters in ordinary strings and 8-bit
codes for numeric escapes (`\xFF` is one byte). Wide literals use 32-bit
codes, including non-scalar values from numeric escapes; UCNs still require
valid Unicode scalar values. Ordinary multi-character constants pack the last
four execution bytes into a signed 32-bit `int`, most-significant byte first;
the same value is used in syntax nodes and `#if` expressions. Adjacent
literals retain numeric codes separately from source characters; a wide member
makes the result wide. Literal values are interned separately from UTF-8 source
spellings. Identifier UCNs follow C99 Annex D and share identity with their
UTF-8 spellings.

### Pipeline order and benchmarks

The front end runs its translation phases in order over the whole
translation unit: each source file is lexed completely when it is opened, the
whole unit is preprocessed, as a standalone preprocessor would, and only then
is it parsed. Every preprocessing diagnostic is therefore reported before any
parser diagnostic. The parser CLI renders each consecutive same-file run of
parser diagnostics and preprocessing warnings in physical source order, using
invocation positions for macro errors. Preprocessing errors and include-file
transitions retain their reporting order. `--tokens` prints each token after
the diagnostics reported while it was produced.

An `#include` operand is lexed as ordinary preprocessing tokens; the
directive takes the header name from the source text between `<` and `>` or
between the string literal's quotes. It reports `'`, `//` and `/*` in either
form, and `\` or `"` in the `<…>` form, which C99 §6.4.7p3 leaves undefined,
as well as a missing closing delimiter. A `\` in a `"…"` name is accepted as a
path character, an extension that the configured extension policy can turn
into a warning or an error. While the extension is accepted, a quoted name
ends at its first `"`: `#include "dir\"` names `dir\`, and the lexer's
unterminated-string error for that operand is withdrawn.

Compilation takes its memory from arenas built directly on the operating
system's virtual memory, each dropped when its lifetime ends. The
translation-unit arena keeps source text, interned strings, diagnostics, and
the syntax tree; the preprocessing arena keeps lexed files and macros until
preprocessing ends; an expansion arena is reset between top-level macro
expansions; and the parse arena keeps the parser's scratch pools and scopes until
parsing ends. The token array, source provenance, string cache, parsed roots,
and file-scope typedef set each grow in a dedicated region of their own and
never move. An arena allocation of 1 MiB or more, such as a table with an
entry for each expression of a large translation unit, natively gets a
region of its own too (a large block), where it grows without leaving the
copies it outgrew behind as it would in the arena; it moves only when it
outgrows that region's reservation, and a block that reaches 1 MiB by
growing in place as the arena's latest block stays in the arena. Every region reserves its address space when first used and commits memory
only as far as it is written. Compiler code allocates from nothing else:
the `disallowed-types`, `disallowed-macros`, and `disallowed-methods` lists
in [`.clippy.toml`](.clippy.toml) reject global-allocator types and calls,
and the `allocation_count` test checks it at run time. The
[glossary](GLOSSARY.md#storage-and-lifetimes) defines each lifetime.

The lexer's byte-class scans use `std::simd` when the nightly-only
`portable-simd` feature is enabled and scalar loops otherwise. Criterion
benchmarks measure the lexer, the preprocessor, and the full pipeline over
generated plain, mixed, and macro-heavy inputs, and the back half over the
`benches/c` programs. The `memory` harness runs
each input and phase range (1-3, 1-6, 1-7) in a fresh process and reports
the operating system's peak commit and peak working set (peak resident
memory on Unix, where peak commit is unavailable). It then reports each
arena's high-water mark and the peak region count, reserved address space,
and arena commit. On Linux, an arena region that needs more than 8 MiB
requests transparent huge pages for the rest and from then on commits whole
2 MiB pages, which removes most of a large unit's page faults where the
kernel grants them. Smaller regions, and so every region of a small
compilation, use ordinary pages: a huge page for each cost every compilation
of a small file several milliseconds, and on a host whose free memory is
fragmented a large unit pays for failed compactions instead
([start-up cost](docs/research/startup-cost-2026-12-20.md)). That large
inputs are no slower under this rule was measured on one host whose memory
was partly fragmented (some huge pages granted, many falling back); large
units on a host where nearly every huge-page fault succeeds remain
unmeasured. Measure start-up
cost as the processor time of many interleaved runs against a `main` binary,
with the host's huge-page state recorded. Measure Linux performance on Linux
itself where possible: under WSL 2, each page fault also goes through the
hypervisor's nested page tables (about 2 µs per minor fault in WSL
measurements), which exaggerates fault-heavy differences.

The `Parser only` group measures phase 7 with preprocessing in untimed setup.
It also includes expression-heavy and declaration-heavy inputs to exercise
nested expressions, declarators, aggregates, and initializers. The
`Preprocessor allocations` group isolates single strings, empty macro calls,
and nested reused arguments.

The back half has groups of its own over the seventeen programs of
[`benches/c`](benches/c), each compiled as its own translation unit, with
the front end and the earlier stages prepared untimed: `Lowering`, the
`bcc optimizer` (the default pipeline, verification excluded in the
optimized build), `IR verification` (once, on the module a back end
receives), `ABI lowering`, `Native assembly`, `Native object` (encoding the
listing as a direct object, without writing it) and `LLVM module
construction` (bcc's LLVM-C calls, without LLVM's passes, code generator
or printer). `bcc optimizer pass` times each pass alone, as
`--passes=<pass>` runs it after the passes before it in the default order;
each number includes lifting every function into the optimizer's draft and
lowering it back, about 1.5-2 ms of each in CI. The `memory` harness adds the
back half's arena high-water marks over the same programs.

```sh
cargo +nightly bench --features benchmarking-internals,portable-simd --bench bench
cargo +nightly bench --features benchmarking-internals,portable-simd --bench memory
```

### Performance changes

Record the commit, toolchain, input, and feature set for each baseline. On a noisy shared machine, compare at least seven interleaved
runs and report their minimum alongside Criterion estimates. Separate full
pipeline time from `Parser only` time; preprocessing changes can otherwise look
like parser improvements. Track peak commit and peak working set from the
`memory` harness, the arena high-water marks, source-vector growth, and driver
steps per token when changing storage, provenance, or parser scheduling.
For what each arena and region holds at each phase, build with
`--features memory-trace` and set `BCC_MEMORY_TRACE=1` on Linux (`=types` adds the
bytes by type and the call sites of large blocks); the
[compile-memory audit](docs/research/compile-memory-audit-2026-12-17.md)
describes the trace and its findings.

Keep syntax trees, diagnostics, recovery, and ordered source provenance
equivalent. Exercise macro/include locations, malformed-input continuation,
deep nesting, and resource boundaries; never weaken limits or drop provenance
to make a benchmark pass. Keep temporary counters out of production changes.
Run the checks listed under [Build, test, and inspect](#build-test-and-inspect),
including both `benchmarking-internals` commands.

A test that pins an algorithm's growth (linear, not quadratic) compares
processor time, never a wall-clock budget, which a loaded machine exceeds
whatever the algorithm: `tests/support/processor_time.rs` times a workload on
the test's thread and checks it against a reference measured beside it, the
same workload at a quarter of the size (`assert_linear_cost`: at most eight
times, where a square would be sixteen) or another of the same size
(`assert_cost_ratio`), in one of three tries. A test of a whole compilation
reads the child's processor time from `wait4` instead, in pairs of a smaller
and a larger run whose median ratio counts, and its memory from the compiler's
own `--memory-report=FILE`
(`tests/integration/compile_resources.rs`). A wall-clock limit stays only to
stop a run that never ends.

`--memory-report[=FILE]` makes bcc write one line as it exits, whether its
jobs succeeded, reported errors or hit a resource limit: `bcc: memory report:
peak-committed-bytes=N peak-resident-bytes=N`. With a file the line is the
file's whole content; bcc creates or truncates the file before any job, and a
file it cannot create is an error before any job, whatever the command line
runs (a compilation, a link, an archive, an assembly). A process killed by a
signal leaves the file empty. Without a file the line is the last thing bcc
writes to stderr; a program bcc ran (`--interpret`, TCC's `-run`) may leave
its last line of stderr unfinished, so after one the report starts with a
newline of its own. A file that is stderr itself (`/dev/stderr`, or the file
stderr is redirected to) is not opened, which would truncate it: the report
goes to stderr as without a file (on Windows, which names no such file, a
file is always a file of its own). A file that is stdout itself
(`/dev/stdout`, or the file stdout is redirected to) is not truncated either:
the line follows everything else bcc writes there (`bcc -E a.c
--memory-report=/dev/stdout > a.i` keeps the preprocessed text and ends with
the report), except where bcc writes binary output there (an object, an
executable or bitcode to `-o -`, `--emit=llvm-bc`), which a line would
corrupt: the option is then an error before any job. So is a file the command
line reads or writes: an input, the `-o` output, the `-MF` dependency file,
and the files bcc names itself (the object or assembly `-c` and `-S` write
after each input without `-o`, the `.d` file of `-MD`, the import library
and program database of an MSVC-target link, and under a personality its
default executable and `-save-temps` files), for example `cannot write the
memory report to 'a.o': it is the output file 'a.o'`. bcc decides before it
creates or truncates anything: an existing report file is compared with each
of those files by identity, so a link or another spelling counts, and one
that does not exist yet by its canonical directory and name (through a
symbolic link that dangles, to the file it would create; without case on
Windows and macOS), so `sub/../a.o` is found too. Only a regular file is
truncated, so `/dev/null` or a FIFO takes the line as `open` gives it. bcc
never removes a report file. It creates a new one exclusively; a file or link
that appears at the name meanwhile (another bcc writing the same report, as
in a parallel build) is opened as an existing file: compared with those files
by identity, so a link to one of them is refused, and a regular file is
truncated. Processes that write one report file at once each append their
whole line in a single `write` (`O_APPEND`, on Unix), so the file holds one
complete line from each process that writes after the last one to open it,
and never a partial or interleaved line. A
report file that is stdout itself is refused the same way when stdout is
redirected to one of those files (`-o x.o > x.o`). A report that cannot be
written (`/dev/full`) is an error that fails a run which otherwise
succeeded; the compilation's outputs are kept, since they were written in
full before the report. A report on stderr, by the bare option or a file
that is stderr itself, is refused the same way when stderr is redirected to
one of those files (`-o x.o 2> x.o`). (Natively `bcc a.c` without `-o` only checks the program and
writes no `a.out`, so a report file of that name is the report's own.)
Known limits: files only the linker names are not protected, such as a map
file `-Wl,-Map=FILE` writes, nor files a step's program opens on its own. Given more than once, the last option wins
and the files of the earlier ones are not created. One process writes one
line, however many units, `-save-temps` files, assembler inputs and link
steps its command line has. The first field is the most bytes the arenas and
regions of every thread held committed at once over the whole process (an
earlier unit's peak stays in it), counted where regions reserve, commit and
release, never per allocation; the same command line gives the same number on
every run of one build and host. A thread records a commit just after making
it and a release just before making it, so the figure can fall short of the
true peak by what other threads were committing at that very moment, and
never exceeds it. It leaves out thread stacks, what libraries allocate
outside the arenas, and the assembler, linker or program bcc runs as a
process of its own. The second field, the process's peak resident set
(`VmHWM`), is present only where `/proc/self/status` gives it (Linux) and
varies a little between runs. An argument error, `--help` and `--version`
write no report. Under a driver personality the option reaches bcc as `-Xbcc
--memory-report[=FILE]`, as every bcc option does, wherever the personality's
own parser reads `-Xbcc` as an option (not among a program's arguments after
TCC's `-run FILE`, for example); the report covers every exit once the
personality's plan runs, with 0 where no step of bcc's ran, and none where
the personality refused its command line (an unknown option, Clang's missing
input), where bcc's own parser refuses a step's options (`-Xbcc --bogus`: the
file is not created, and the step reports the argument error with status 2)
or where the plan only prints an answer (`--help`, `--version`, `-v` alone, a
query). The checks above cover every step's files, and their errors are the
personality's own (`gcc: error: ...` with status 1, `cl : Command line error :
...` with status 2); so is an empty name (`-Xbcc --memory-report=`), which
natively is an argument error of bcc's parser (status 2). GCC's `-fmem-report`
prints its own allocator's statistics in prose; bcc's option is its own. How each stage of the native back end grows on
one huge function is recorded in
[`docs/research/native-backend-scaling-2026-12-17.md`](docs/research/native-backend-scaling-2026-12-17.md);
the debug-only allocation checker, which grew with the square of the number of
values live at once, nested attributes, the end of semantic analysis and the
interpreter's memory are followed up in the
[compile-memory audit](docs/research/compile-memory-audit-2026-12-17.md#follow-up-2026-12-18).

`bcc-rust` is the normal CLI in every feature set. For causal profiling, the
`coz_preprocessing` example (`--features benchmarking-internals`) repeats a
preprocessing workload; its Unix `coz` progress point measures preprocessing,
not parser time. Use the parser benchmark groups for parser measurements.

### External torture corpus

`cargo test --test integration torture_regressions` runs the reduced
regressions found in the corpus, including literal values, macro expansion, native long-double
conversion, and bounded recovery. The parser unit tests also check that long
syntax lists retain source provenance with linear storage growth.

After `cargo build --bin bcc-rust`, run
`python scripts/run_gcc_torture.py --output target/compiler-corpus/new-run`
to download and checksum-verify the pinned GCC 15.2.0 torture corpus, then survey
its compile and execute sources through this front end. Use a fresh output
directory for each run. `--limit 30` runs a smoke sample; `--match` selects
corpus-relative globs. Sources and detailed results stay in ignored `target/`.
The runner reports crashes/timeouts with a nonzero exit status and does not
execute C programs. It is a corpus survey rather than a conformance gate.
See the [compiler corpus research](docs/research/compiler-test-corpus-research.md) and
[recorded parser results](docs/research/gcc-torture-parser-results.md) for comparison profiles,
known discrepancies, and interpretation limits.

To survey code generation against an already extracted GCC release, build the
ordinary release binary with `cargo build --release`, then run:

```sh
python scripts/run_gcc_torture_execute.py --source <gcc-15.2.0> --output target/compiler-corpus/execute-run --jobs 8 --timeout 10
```

This runner makes no downloads and executes the top-level `execute/*.c` sources
through the unoptimized and bcc-optimized interpreter, A0 native code, A1
native code, and the native back end's arms B0 (`--backend=native`) and B1
(`--opt=bcc --backend=native`); `--arms B0,B1` selects a subset, and the
native back end's refusals are classified as `native-unsupported`. It targets `x86_64-w64-windows-gnu`
unless `--target` names another triple the host can run, such as
`x86_64-unknown-linux-gnu`; `--bcc-option` adds a compiler option to every arm
(`--bcc-option=--compiler-identity=gcc` reads the suite as GCC does). See the
[optimizer comparison harness](#optimizer-comparison-harness) for the native
arm definitions. Each process has a deadline, each generated program on a POSIX
host an address-space limit (`--memory-limit-mb`), and each test has its own
working directory beneath `target/` (`--output-anywhere` lifts that rule). JSON Lines retain per-arm commands, source hashes,
diagnostics, trap kinds, and program exit statuses; the Markdown summary records
unsupported constructs, crashes, and every arm disagreement. Differences and
wrong results produce a nonzero survey exit. `--match`, `--limit`, and
`--recursive` select samples or include the nested `ieee/` and `builtins/` tests.
GCC target skips are recorded without applying them, and only the `dg-options`
bcc implements are applied, so read the
[October 2026 execute results](docs/research/gcc-torture-execute-results.md) (Windows), the
[December 2026 Linux results](docs/research/gcc-torture-execute-linux-2026-12-06.md) and their
[2026-12-11 rerun](docs/research/gcc-torture-execute-linux-2026-12-11.md), which adds `gcc.dg` run tests,
the [2026-12-12 rerun](docs/research/gcc-torture-execute-linux-2026-12-12.md) of all three surveys
(torture, `gcc.dg` and `gcc.dg/dfp`) on `main` after #507, the
[2026-12-14 rerun](docs/research/gcc-torture-execute-linux-2026-12-14.md) on `main` after #520,
which adds the four-arm `gcc.dg` run with every runner flag and the WebAssembly survey,
the [2026-12-16 rerun](docs/research/gcc-torture-execute-linux-2026-12-16.md) on `main` after #528,
the [2026-12-17 rerun](docs/research/gcc-torture-execute-linux-2026-12-17.md) on `main` after #534
(1,615 of 1,677 top-level sources pass in all six arms under the GCC identity, and 2,006 of
2,117 `gcc.dg` run tests in all four arms with every runner flag; with `--implemented-options`
and that record's fixes, 1,616 and 2,016), and the
[2026-12-18 rerun](docs/research/gcc-torture-execute-linux-2026-12-18.md) on `main` after #541,
part of a [regression sweep](docs/research/regression-sweep-2026-12-18.md) (every count unchanged),
the [2026-12-20 rerun](docs/research/gcc-torture-execute-linux-2026-12-20.md) after #556, part of the
[2026-12-20 sweep](docs/research/regression-sweep-2026-12-20.md), and the
[2026-12-24 sweep](docs/research/regression-sweep-2026-12-24.md) after #564 (torture 1,534 and 1,616
with `--implemented-options` under the Clang and GCC identities; `gcc.dg` 2,016 in all four arms),
before treating a failure as a miscompile.
`--x-file-options` applies the flags a source's DejaGnu `.x` file sets with a
top-level `set additional_flags` or `lappend additional_flags` (such as
`ieee/compare-fp-3.x`'s `-fno-trapping-math`) and records the rest of the
file as unapplied; without it no `.x` file is read.

`scripts/run_gcc_dg_execute.py` runs GCC's `gcc.dg` and `gcc.dg/torture`
`dg-do run` tests the same way, with the same arms, classes, output files and
process limits:

```sh
python scripts/run_gcc_dg_execute.py --source <gcc-15.2.0> --arms A0,B0 \
    --bcc-option=--compiler-identity=gcc --target x86_64-unknown-linux-gnu \
    --output target/compiler-corpus/dg-run --jobs 4 --timeout 60
```

Its selection is the surveys' since 2026-12-11 (2,117 tests of GCC 15.2,
leaving out nine for other architectures), each test compiled alone with the
unconditional `dg-options` bcc implements. Three flags bring a run closer to
DejaGnu, each off by default so that earlier counts stay reproducible:
`--additional-sources` compiles the files of `dg-additional-sources` with the
test; `--target-selectors` evaluates the target selectors of option, source
and `dg-shouldfail` directives for x86-64 Linux LP64 (triplet globs, `lp64`,
`int128`, `ia32`, `ilp32`, `!`, `&&`, `||`; anything else stays unapplied and
is listed in the summary) and expands `${srcdir}`; and `--shouldfail` expects
a `dg-shouldfail` test's program to fail. `dg-require-effective-target`,
`dg-skip-if` and GCC's default `-ansi -pedantic-errors` are not applied.

### libc header survey

The header survey measures how many of a C library's public headers bcc
compiles, taking Clang for the same target as the reference. It covers four
configurations: `glibc-x86_64-linux`, `musl-x86_64-linux`, `mingw-w64`, and
`msvc-ucrt`.

```sh
python scripts/fetch_libc_sysroots.py
cargo build --bin bcc-rust
python scripts/libc_header_survey.py --output target/libc-survey/new-run
```

`fetch_libc_sysroots.py` downloads about 10 MB of pinned distribution packages:
Debian 13 `libc6-dev` and `linux-libc-dev` from `snapshot.debian.org`, and
Alpine 3.20 `musl-dev` and `linux-headers`. It checks each against its recorded
SHA-256 before reading it, then extracts only `usr/include/` into
`target/sysroots/<configuration>/`, where a `sysroot.json` manifest records
the packages. Python reads the archives directly, and nothing from a package
is executed. Links inside the header tree become copies of their targets;
links that leave the sysroot abort the extraction. A few Linux headers differ
only in case (`xt_MARK.h` and `xt_mark.h`); on a case-insensitive file system
the second is skipped and listed in the manifest. `--list` prints the pinned
URLs, versions, sizes, and hashes.

The MinGW-w64 configuration takes its include directories from
`gcc -xc -E -v` on `PATH`, leaving out GCC's private `lib/gcc/...` directories.
The MSVC configuration takes them from `INCLUDE` when it is set, and otherwise
from `vswhere.exe` and the Windows Kits registry key (the Visual C++ `include`
directory, then the SDK's `ucrt`, `shared`, `um`, and `winrt` directories).
A configuration whose headers are missing is skipped unless `--config` names
it.

Each selected header becomes a translation unit holding only its `#include`
and one declaration. The selection is the C17 standard headers, the C23
headers the library ships, the common POSIX headers for glibc and musl, and
`windows.h` with other common Win32 and CRT headers for MinGW-w64 and MSVC
(Win32 headers such as `shellapi.h`, which need `windows.h`'s types, include
it first).
`--all-headers` adds every `.h` under the library's include roots. One more
unit includes all the standard headers together. Clang runs first with the
configuration's target and include flags and `-fsyntax-only`, in `-std=gnu17`
and, for the standard headers, also `-std=c17`. Clang's verdict decides which
headers are valid: bcc does not run on headers that Clang rejects, and the
results record why Clang rejected them. bcc exits 1 when it reported an
error, and the survey also counts its rendered diagnostics; any other exit,
or exit 1 without an error, is a process failure. A crash or
timeout makes the survey exit nonzero. `--config`, `--match` (a header glob),
`--jobs`, and `--timeout` narrow or tune a run.

bcc's arguments come from a template. The default,
`--target={triple} {flags} --std={std} "-idirafter {dir}"`, selects each
configuration's target and passes the library's include directories after
bcc's built-in resource headers, the order Clang uses, so the resource
headers can wrap the library's (`#include_next`). The separate word
`{flags}` expands to the configuration's equivalent bcc flags: `--sysroot`
for glibc and musl (as their Clang command passes), `-fms-extensions` for
MSVC, and no extra flags for MinGW-w64.
The other placeholders are `{triple}`, `{sysroot}`, `{std}`, `{config}`, `{dir}`,
and `{input}`. A word containing `{dir}` repeats once for each include directory, and a word
whose placeholder is empty is dropped (the MSVC configuration has no sysroot;
MinGW-w64's is the GCC installation root). The translation unit is appended
unless `{input}` appears. Override the template for every configuration or
for one, for example to rely on `--sysroot` lookup alone:

```sh
python scripts/libc_header_survey.py --output target/libc-survey/hosted \
  --bcc-args "--target={triple} {flags} --sysroot={sysroot} --std={std}" \
  --bcc-args-for msvc-ucrt "--target={triple} {flags} --std={std} '--isystem {dir}'" \
  --compare target/libc-survey/baseline/results.json
```

Each output directory holds `results.json` (run metadata, a per-configuration
summary, and one row per header and language mode), `results.jsonl` (rows as
they finish), the generated units under `tu/`, and the Clang and bcc output
under `logs/`. The metadata records the bcc binary's SHA-256, the Git head,
the Clang version, each configuration's flags and include directories, and
the package versions and hashes. The printed table gives, per configuration
and mode, the headers surveyed, those Clang accepts, those bcc also accepts,
and the combined unit's verdicts, followed by bcc's most common first errors.
The survey refuses an output directory that already has results.
`--compare OLD/results.json` lists the headers that bcc newly accepts or newly
rejects relative to an earlier run, and adding `--against NEW/results.json`
compares two finished runs without surveying. Run the scripts' tests with
`python -m unittest discover -s scripts -p "test_*.py"`.

### Optimizer comparison harness

[`scripts/compare_optimizers.py`](scripts/compare_optimizers.py) times the
comparison arms of [middle-end.md](middle-end.md#comparison-arms) on the C
programs in [`benches/c`](benches/c) (design and statistics:
[methodology note](docs/research/optimizer-comparison-methodology.md)). It
uses only the standard library and the bundled `target/llvm/bin/clang`.

```sh
cargo build --release
python scripts/run.py compare_optimizers                       # A0 N A1 A2 A3 R, 7 repetitions
python scripts/run.py compare_optimizers --reps 11 --match 'sort*' --arms A2,A3,R
python scripts/run.py compare_optimizers --ablate leave-one-out --arms none
python scripts/run.py compare_optimizers --summarize target/optimizer-bench/RUN/results.jsonl
```

Arm N sends bcc's unoptimized IR through LLVM's `-O2` code generator with
every LLVM IR pass disabled:
`bcc-rust x.c --target=<triple> --llvm-opt=O2 --llvm-codegen-only -o x.exe`.
Comparing A1 to N isolates what the bcc optimizer adds on top of that code
generator; N/A2 measures the work left to it. N is included by default and
recorded in the JSON output alongside the other arms.

The harness finds `bcc-rust` under `target/*/release` (then `debug`; `--bcc`
overrides) and builds for the host's triple (`--target` overrides; on Windows
it is `x86_64-w64-windows-gnu`). Each run writes a fresh directory,
`target/optimizer-bench/<time>/`, holding `results.jsonl` (one JSON object per
line, appended as the run proceeds), `summary.md` and the built programs.

For each program and arm it builds once and records the build's wall time
(`compile_s`: the whole bcc process including the clang invocation, or clang
alone for arm R). It then checks every arm's binary: exit status 0 (the
programs return 0 only when their checksum matches a constant) and the same
stdout as arm R. Unless `--no-interpreter-check` is given, it also builds each
program with `-DBENCH_REDUCED`, a workload small enough for the IR interpreter,
and requires each arm's binary to print what `bcc-rust --interpret` prints; a
disagreement is a miscompile or an interpreter bug and is listed under
"Excluded or failed", never dropped silently. Verified cells are then timed
for `--reps` repetitions, interleaved so that drift in machine state hits every
arm, with the arm order rotated each repetition.

Records have a `kind`: `meta` (arms, clang version, start-up floor of an empty
program), `oracle` and `interpreter_check` (reduced workload), `build_failed`,
`verify` (the checked warm-up run) and `run` (one timed repetition: `benchmark`,
`arm`, `rep`, `compile_s`, `run_s`, `cpu_user_s`, `cpu_sys_s`, `exit`,
`output_ok`). Every record carries the compiler commit (`-dirty` if the tree
differs from it) and the host. The harness warns if `src/` is newer than the
`bcc-rust` it found.

`summary.md` gives, per benchmark, the median and minimum seconds of each arm;
each arm's ratio to the baseline (`--baseline`, default A2, below 1 is faster);
the geometric mean of those ratios with a 95% percentile-bootstrap interval
(resampling the repetitions of both arms within each benchmark), the geometric
mean of the minima, and how many benchmarks the arm wins; a separate A1/N
comparison with the same statistics when both arms are present; the build
times; and every excluded cell with its reason. Below 1 in A1/N means the bcc
optimizer improves run time over N, regardless of `--baseline`.
The statistic is user plus system CPU time on POSIX and whole-process wall
time on Windows (`--metric` overrides):
`GetProcessTimes` ticks every 15.6 ms there, too coarse for 0.2 s runs. Wall
time includes process start-up, which the summary reports.

`--ablate leave-one-out` adds arm `A1-all` (the pass list printed by
`bcc-rust --print-default-passes`, repeated `--ablate-rounds` times, default 2,
because `--passes` runs a list once while the default pipeline repeats to a
fixpoint) and `A1-no-<pass>` for each pass, compared with `A1-all`;
`--ablate prefix` adds `A1-prefix-<k>` (the first k passes, k = 0 to n-1)
beside `A1-all` instead. `--pin-cpu N` pins the harness and its programs to one
CPU and `--high-priority` raises their priority on Windows. Nothing here isolates a CPU or fixes the clock, so a
Windows run shows trends only; take final generated-code numbers on native
Linux, as the methodology note's section 4.2 says. Run the harness's tests
with `python -m unittest discover -s scripts -p "test_compare_optimizers.py"`;
`cargo test --test integration bench_corpus` runs the reduced programs in the
interpreter.

### Branch cleanup

[`scripts/branch-cleanup.rs`](scripts/branch-cleanup.rs) is a nightly Cargo
script that deletes finished local branches. It needs an authenticated GitHub
CLI (`gh`). Run it through [`scripts/run.py`](scripts/run.py), which clears the
repository's rustflags: their relative linker path does not resolve for a
script package rooted in `scripts/`:

```sh
python scripts/run.py branch-cleanup                   # Update main and delete the latest merged PR's local branch.
python scripts/run.py branch-cleanup --all             # Also delete other clearly finished local branches.
python scripts/run.py branch-cleanup --all --dry-run   # Preview without switching, pulling, or deleting.
```

Cleanup reads every PR to find the most recent merge into `main`, fetches and
prunes `origin`, switches to `main`, and runs `git pull --ff-only origin main`
before deleting anything. The `--all` mode also removes merged PR branches,
closed PR branches whose local tip still matches the PR head, and branches
contained in `origin/main` whose upstream is missing or unset. Branches with open
PRs, extra local commits, protected names (`main`, `master`, `develop`, `dev`,
`production`, `staging`), or another worktree checkout are kept, and fork PRs
never authorize deleting a same-named local branch. Comparing the local tip with
the merged PR's head commit recognizes squash merges. Commit or stash changes
before a real cleanup; only local branches are deleted. Run its tests with
`CARGO_ENCODED_RUSTFLAGS= cargo +nightly -Zscript test --manifest-path scripts/branch-cleanup.rs`.

### CodeGraph index

[CodeGraph](https://github.com/colbymchenry/codegraph) gives coding agents a
local symbol and call graph of the repository sources. The project configuration in
`.mcp.json` (Claude Code), `.codex/config.toml` (Codex), and `.vscode/mcp.json`
(VS Code) starts its MCP server only when CodeGraph resolves the checkout or
worktree's own root as an initialized project, so an empty index directory
(without CodeGraph's database) or an enclosing checkout's index is not used.
Claude Code's `UserPromptSubmit` hook in `.claude/settings.json` adds the
graph's context to code questions under the same condition, and adds nothing
otherwise. Agents can then query the graph instead of searching file by file.
It is optional: install the `codegraph` CLI, then run `codegraph init` in each
checkout or worktree:

```sh
npm install -g @colbymchenry/codegraph
codegraph init --yes
```

CodeGraph chooses the index directory, including `.codegraph-wsl/` on Windows
drives under WSL and `CODEGRAPH_DIR` overrides. The index follows file changes
automatically; `codegraph sync` catches up after edits made while no server ran.
[`codegraph.json`](codegraph.json) leaves the C inputs under `tests/fixtures/`
and `test-programs/` out of the graph, since they are compiler test data rather
than code. Without an index at the checkout's own root, or without the CLI,
agents report the server as failed to start and search as before. The guard in
[`scripts/codegraph_mcp.py`](scripts/codegraph_mcp.py) makes that check; its
tests run with `python -m unittest discover -s scripts -p "test_codegraph_mcp.py"`.
CodeGraph's agent installer rewrites these entries to run `codegraph` directly,
which bypasses the guard; restore them with `git restore` if it does.

## Pipeline and code map

Every module's entry file (`parsing.rs` for `parsing/`) opens with a map of the
module and then its main loop, so start reading there; [CONTRIBUTING.md](CONTRIBUTING.md#source-layout)
describes the layout.

| Area | Role |
| --- | --- |
| [`src/translation_phases/initial_processing.rs`](src/translation_phases/initial_processing.rs) | Defines the phase 1-2 diagnostics (a missing or escaped final newline) and recognizes a line splice at the end of a file. |
| [`src/translation_phases/preprocessor_tokenizer.rs`](src/translation_phases/preprocessor_tokenizer.rs) and [`preprocessor_tokenizer/`](src/translation_phases/preprocessor_tokenizer/) | Lexes each source buffer completely when it is opened (phases 1-3: trigraphs, line splices, comments, and preprocessing tokens) and replays its tokens to preprocessing, retaining source provenance. The entry file holds the lexing loop; `splicing.rs`, `positions.rs`, `storage.rs`, and `scanning/` hold the details. |
| [`src/translation_phases/preprocessing.rs`](src/translation_phases/preprocessing.rs) and [`preprocessing/`](src/translation_phases/preprocessing/) | Handles macros, directives, includes, conditional preprocessing, literals, and conversion to parser-facing tokens. It owns the preprocessor-expression evaluator and its values and diagnostics. The entry file holds the macro-replacing reader; `runtime/` holds the preprocessor's working state, and `directives/` and `macro_expansion/` hold one file per concern. |
| [`src/translation_phases/parsing.rs`](src/translation_phases/parsing.rs) and [`parsing/`](src/translation_phases/parsing/) | Contains the parser's root loop in the entry file; the recursive-descent productions in `grammar/` (declarations, specifiers, declarators, parameter lists, tags, type names, statements, expressions with their operator table and lookahead helpers, initializers, and the GNU, MSVC, and newer-standard extension productions); the extension syntax types in `extensions/`; syntax nodes, which live in the translation-unit arena; scopes; and parser diagnostics. |
| [`src/translation_phases/semantic_analysis.rs`](src/translation_phases/semantic_analysis.rs) and [`semantic_analysis/`](src/translation_phases/semantic_analysis/) | Analyzes the finished syntax tree: types and the target data model, scopes, bindings and linkage, expressions and constant evaluation, initializers, statements, and function definitions, with semantic diagnostics. The entry file holds the work-list loop; `builtins/` holds the builtin and intrinsic families. |
| [`src/translation_phases.rs`](src/translation_phases.rs) | Maps the whole compiler and re-exports the shared translation-phase interface and diagnostic plumbing from `interface.rs` and `errors.rs`; [`context.rs`](src/translation_phases/context.rs) and [`provenance.rs`](src/translation_phases/provenance.rs) hold the compilation context and source provenance. |
| [`src/util/`](src/util/) | Provides the virtual-memory regions, the arena allocator and its vectors, strings, queues, and lists (in `memory/`), the per-compilation region vector and bit set and interned strings (in `collections/`), and the lexer's byte scans. |
| [`src/diagnostics.rs`](src/diagnostics.rs) | Builds diagnostics (message, labelled source ranges, notes, help) and renders them as annotated source snippets. Each phase's error type explains itself through a `ToDiagnostic` implementation. |
| [`src/target.rs`](src/target.rs) and [`src/target/`](src/target/) | Select the translation target and its scalar data model, and hold the target macros frozen from the pinned Clang. |
| [`src/headers.rs`](src/headers.rs) and [`src/headers/`](src/headers/) | Embed the resource headers and configure header search. |
| [`src/float_parsing.rs`](src/float_parsing.rs) and [`build_support/`](build_support/) | Convert floating constants and print host `long double` values through the native C helper, which the build script compiles with the pinned Clang. |
| [`src/lib.rs`](src/lib.rs), [`src/cli.rs`](src/cli.rs), and [`src/pipeline.rs`](src/pipeline.rs) | Wire the CLI to semantic analysis by default, to the syntax views with `--syntax-tree` and `--raw-syntax`, to the token dump with `--tokens`, and to the middle end and back ends with `--emit`, `--interpret` and `-o`; create each phase's arenas in order; and report diagnostics. |
| [`src/lowering.rs`](src/lowering.rs), [`src/ir.rs`](src/ir.rs), [`src/optimizer.rs`](src/optimizer.rs), [`src/backend.rs`](src/backend.rs), and their directories | Lower the analyzed unit to the bcc IR, optimize it, and interpret it or compile it through LLVM-C, the native x86-64 back end, or the WebAssembly back end, after [`src/abi.rs`](src/abi.rs) lowers the target's calling convention; [middle-end.md](middle-end.md) is the design and IR specification. |

## Parser direction

The language parser is a recursive descent parser: each production is a
`parse_*` method on `Parser` that calls the productions it is built from.
`Parser` borrows the translation context and owns the token cursor, nesting
depth, scratch pools, syntax-node count, scope and label state, recovery state,
and resource ceilings. The command line always compiles on a worker thread whose
100 GiB stack is reserved but committed only as recursion touches it, so the
parser never checks for or grows its stack. Every production entry counts
against `--max-nesting-depth` (default 2^18); that limit is far deeper than GCC
or Clang compile on their default stacks, and far shallower than what would
exhaust the reservation. Production parsing allows as many external
declarations and syntax nodes as their `usize` counters can represent.
There is no aggregate source-segment ceiling: each provenance arena checks its
own `u32` index space. Source-vector range starts use all 32 index bits; their
lengths use 30 bits because the top two bits identify the arena. The parser's
working state lives in the parse arena; the syntax nodes it builds are immutable
and live in the translation-unit arena.

The expression production owns Double-E-style operator/operand reduction
alongside the type-name and initializer productions, and all supported statement and
declaration expression sites contain parsed expressions. The preprocessor evaluator
retains its independent reducer. Phase 05 closes the parser through structured
diagnostics, cross-family recovery, syntax provenance, compatibility fixtures,
translation floors, and opt-in inspection. See the [project glossary](GLOSSARY.md)
for canonical terms.

## Parser roadmap

All six syntax-parser phases are complete. Phase 05 audited the full grammar
and closed cross-family recovery, provenance, inspection, phase-7 totality,
diagnostics, and translation limits. Phase 06 replaced the explicit frame
machine of the earlier phases with the recursive descent parser.

The [language parser roadmap](parser-roadmap.md) records the completed phase
boundaries, ongoing maintenance contracts, and remaining compiler work. The
[C99 parser compliance checklist](c99-parser-compliance-checklist.md) records
grammar ownership, supported behavior, and evidence.

## Further reading

- [`CONTRIBUTING.md`](CONTRIBUTING.md) — commit-message format and hook setup.
- [`GLOSSARY.md`](GLOSSARY.md) — canonical compiler-domain and parser vocabulary.
- [`parser-roadmap.md`](parser-roadmap.md) — authoritative Phase 01–06 language-parser sequence and exit gates.
- [`c99-parser-compliance-checklist.md`](c99-parser-compliance-checklist.md) — C99 grammar, ownership, and regression evidence.
- [`semantic-analysis.md`](semantic-analysis.md) — semantic analysis interfaces, implementation choices, validation, and roadmap.
- [`language-standards.md`](language-standards.md) — language modes, the extension feature matrix, and target macro exclusions.
- [`docs/research/`](docs/research/) — compiler test-corpus research and recorded GCC torture parser results.
- [`tests/fixtures/diagnostics/COVERAGE.md`](tests/fixtures/diagnostics/COVERAGE.md) — diagnostic golden corpus, review criteria, and remaining output issues.
- [`.agents/AGENTS.md`](.agents/AGENTS.md) — compact operational guidance for coding agents; `.claude/CLAUDE.md` imports the same file.
- [`scripts/agentbus/README.md`](scripts/agentbus/README.md) — agentbus, the Rust crate that lets coding agents working in this repository coordinate.
- [The Double-E Method](https://erikeidt.github.io/The-Double-E-Method.html) — background for the expression reducer. Use the algorithm description as a conceptual reference; verify source licensing before copying any reference implementation.

## License

See [`LICENSE`](LICENSE).
