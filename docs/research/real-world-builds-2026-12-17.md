Research date: 2026-12-17.

# Real-world builds: open-source C projects with bcc as `CC`

The GCC testsuite surveys are saturated, so this campaign builds real
open-source C projects with bcc as the C compiler, the way a user would:
bcc is `CC` under the projects' own `configure` scripts, CMake and plain
Makefiles, against the host's glibc headers, linking real executables and
shared libraries, and the projects' own test suites decide. The reference
is the same build with the pinned Clang (and the host GCC for the GCC
personality). Reproducers for what is left are under
[`real-world-builds-reproducers-2026-12-17/`](real-world-builds-reproducers-2026-12-17/).

## Summary

- **22 project configurations (21 projects), every one with its own tests.**
  Under bcc's Clang personality (`--clang-mode`, bcc's default identity) with
  the LLVM back end, and again with the native back end, every project that
  builds passes exactly the tests the reference passes, with no configure
  answer different from Clang's: no wrong output, no crash, no internal
  error, no hang. The one native test failure (tcc's `tcctest`) is an inline
  assembly statement that reads its output operand where it means its input
  ("Explained test failure" below). The six smallest projects also pass with
  `--opt=bcc`, and hello, sed and xz under `--gcc-mode` against GCC. Programs
  the fixes do not touch compile byte for byte as on `main` (25 of 25 IR,
  LLVM IR, native assembly, `-E` and object comparisons). Results are in
  "Results" below.
- **Three bcc bugs found and fixed**, one commit each, with regression tests
  that fail before the fix:
  - **F1, wrong configure answer (zlib), link driver.** LLD refuses a version
    script that names a symbol the link does not define, which GNU ld (the
    reference's linker) ignores; zlib's configure concluded that shared
    libraries do not work and built no `libz.so`. ELF links now pass
    `-Wl,--undefined-version`, ahead of the user's own linker options.
  - **F2, wrong configure answer (every libtool project), driver.** Clang's
    `-v` quotes only the program and the words that need it; bcc's Clang
    identity quoted every word, so libtool's `grep " -lc "` over a shared
    link's `-v` output failed and `archive_cmds_need_lc` became `yes`
    (jansson, libyaml, expat, oniguruma, PCRE2, xz, SQLite).
  - **F3, wrong configure answer (gnulib), diagnostics.** Under Clang's
    rules, `#pragma clang diagnostic error "-Wc2x-extensions"` (or any
    pragma naming `-Wc11-extensions`/`-Wc23-extensions`) silenced every
    extension diagnostic it reached instead of mapping its own group, so
    gnulib's `static_assert` check (GNU sed 4.9) answered "yes, an
    `<assert.h>` macro" where Clang answers "no".
- **Left, with reproducers and estimates:** BearSSL needs the RDRAND
  intrinsics (`_rdrand32_step`), which bcc's headers and back ends lack (L1);
  jansson's shared library link passes GNU ld's `--default-symver`, which
  LLD does not know, and the personalities accept `-fuse-ld=bfd` without
  effect, so there is no way round it (L2); `sqlite3.c` peaks at 1.2-1.3 GB
  in the debug bcc against Clang's 0.5 GB (L3).
- **What bcc's own command line is not for.** It analyzes a bare `cc x.c`
  without linking, rejects `-v` without inputs, refuses binary constants
  under a strict `-std=c11` and warns about the warning options it does not
  model. All four are documented behaviour of bcc's own command line, not
  of a `CC`; the personalities behave as GCC and Clang do. Autoconf, CMake
  and most Makefiles therefore need `--clang-mode` (or `--gcc-mode`), as
  [driver-modes.md](../design/driver-modes.md) says.
- **Compile time.** The debug bcc takes a median 1.4-21 times the release
  Clang's CPU time per translation unit, per project and arm (the lowest,
  1.4 and 2.3, for SQLite, whose one large unit costs Clang 17 s at `-O2`,
  where bcc's native back end runs no optimizer); no unit is an
  outlier (more than 20 times its run's median ratio).

## What was covered before

The [13 October](conformance-testing-2026-10-13.md) and
[14 October](conformance-testing-2026-10-14.md) campaigns ran zlib 1.3.2,
Lua 5.4.9 and the SQLite 3.54.0 amalgamation through
`scripts/run_program_corpus.py`: each translation unit compiled by bcc,
linked with the reference's objects where bcc refused one, and run on
fixed workloads, not through the projects' build systems or test suites.
The [16 December](conformance-testing-2026-12-16.md) campaign ran
c-testsuite and the LLVM test-suite's `SingleSource` programs. The
[driver-modes](../design/driver-modes.md#build-systems) record compared what
CMake, Autoconf, libtool and Meson conclude about each personality on a
probe project, and built zlib 1.3.1 with CMake and xz 5.6.3 with Autoconf
under `--gcc-mode` and `--clang-mode`.

This campaign builds on those: the same three programs, but with their own
build systems and test suites (zlib's `configure` and `make test`, Lua's
`make linux` and its official test suite, SQLite's autoconf build), and
18 projects not built before, with the configure results compared answer by
answer, which is where all three bugs showed.

## Method

`scripts/real_world_builds.py` (with `scripts/real_world_builds.json`, the
manifest, and `scripts/test_real_world_builds.py`) runs one project in one
arm:

1. checks each pinned archive's SHA-256 and extracts it (Python's `data`
   filter) under `OUTPUT/work/PROJECT-ARM`;
2. writes a logging wrapper as `CC`, which runs the compiler with the arm's
   options and appends each invocation's arguments, exit status, CPU time
   and peak resident size (`wait4`) to `compiles.jsonl`;
3. runs the project's documented configure, build and test commands, each
   in a `systemd-run --user --scope` with `MemoryMax=3G` and
   `MemorySwapMax=0`, niced, under `timeout`, in a user and network
   namespace with no network (`unshare --user --map-current-user --net`),
   with `-j3`;
4. keeps the configure products (`config.h`, `config.log`'s cache,
   `CMakeCache.txt`, zlib's `configure.log`), the logs of failed tests and
   automake's `test-suite.log`s, and writes `OUTPUT/PROJECT-ARM.json`;
5. removes the work tree, also on SIGINT, SIGTERM and SIGHUP (stopping the
   step's scope first).

`compare` and `report` set each bcc arm against the reference of its
identity: configure answers (every `#define`/`#undef` of the generated
headers, every `ac_cv_`, `gl_cv_`, `am_cv_` and `lt_cv_` cache value, the
CMake cache's check results, leaving out program paths), test counts and
output hashes, and per-translation-unit CPU time (matched by working
directory, source and output; configure and CMake probes left out).

Arms: **clang** (the reference: the pinned Clang 23.1.5 at
`toolchains/llvm-23.1.5/bin/clang`, which links with the system's GNU ld
2.42); **gcc** (host GCC 13.3.0); **bcc** (bcc's own command line);
**bcc (clang)** (`--clang-mode`, LLVM back end, the project's default
optimization level); **bcc-native (clang)** (`--clang-mode -Xbcc
--backend=native`); **bcc-opt (clang)** (`--clang-mode -Xbcc --opt=bcc`);
**bcc (gcc)** (`--gcc-mode`, compared with GCC). bcc is the debug (`dev`)
build of the branch: the first round ran at `main` `a6fb92cbc` (SHA-256 of
the binary `3684a716...`), the reruns after the fixes at `56c838daa`
(`944bedb7...`). The preamble forbids `--release` builds, so the CPU-time
ratios compare a debug bcc with a release Clang.

Host: Ubuntu 24.04, glibc 2.39, GNU Make 4.3, CMake 3.31.3, Python 3.12.3,
Linux 6.8, 8 processors shared with other agents.

Reproduce, from the repository root (`SRC` holding the archives, `fetch`
downloads them):

```sh
python3 scripts/real_world_builds.py fetch --sources SRC
python3 scripts/real_world_builds.py run --sources SRC --output OUT \
    --cc target/x86_64-unknown-linux-gnu/debug/bcc-rust \
    --reference-cc target/llvm/bin/clang --project zlib --arm clang
python3 scripts/real_world_builds.py run ... --project zlib --arm bcc --personality clang
python3 scripts/real_world_builds.py compare OUT/zlib-clang.json OUT/zlib-bcc-clang.json
python3 scripts/real_world_builds.py report OUT
```

## Manifest

| Project | Version | Archive SHA-256 | Build system | Tests |
| --- | --- | --- | --- | --- |
| zlib | 1.3.1 | `9a93b2b7dfdac77c...` | own `configure`, make | `make test` (static, shared, 64-bit) |
| bzip2 | 1.0.8 | `ab5a03176ee106d3...` | Makefile | `make check` round trips |
| Lua | 5.4.7 (+ tests) | `9fbf5e28ef86c698...`, `8a4898ffe4c7613c...` | `make linux` | official suite, `_U=true` (portable) |
| SQLite | 3.47.2 autoconf | `f1b2ee412c28d747...` | Autoconf, libtool | a 40-statement SQL workload, output compared |
| cJSON | 1.7.18 | `3aa806844a03442c...` | CMake | ctest (22) |
| jansson | 2.14 | `5798d010e41cf8d7...` | Autoconf, libtool | `make check` |
| expat | 2.6.4 | `a695629dae047055...` | Autoconf, libtool | `make check` (its C++ driver with host g++) |
| libyaml | 0.2.5 | `c642ae9b75fee120...` | Autoconf, libtool | `make check` |
| PCRE2 | 10.44 | `d34f02e113cf7193...` | Autoconf, libtool | `make check` (RunTest, RunGrepTest) |
| xz | 5.6.3 | `db0590629b6f0fa3...` | Autoconf, libtool | `make check` |
| GNU sed | 4.9 | `6e226b732e1cd739...` | Autoconf, gnulib | `make check` (260) |
| GNU hello | 2.12.1 | `8d99142afd92576f...` | Autoconf, gnulib | `make check` |
| GNU m4 | 1.4.19 | `63aede5c6d33b6d9...` | Autoconf, gnulib | `make -k check` (267 gnulib tests, m4's checks) |
| gawk | 5.3.1 | `694db764812a6236...` | Autoconf, gnulib | `make check` (its own ~900 programs) |
| oniguruma | 6.9.9 | `60162bd3b9fc6f48...` | Autoconf, libtool | `make check` (21) |
| libpng | 1.6.44 | `60c4da1d5b7f0aa8...` | Autoconf, libtool, system zlib | `make check` (32) |
| lz4 | 1.10.0 | `537512904744b35e...` | Makefiles | `make check` |
| BearSSL | 0.6 | `6705bba1714961b4...` | Makefile | `testcrypto all`, `testx509` |
| chibicc | `90d1f7f` | `cadb44e823540020...` | Makefile | its tests, compiled by the chibicc bcc built, linked by `CC` (`-xc`) |
| tcc | `mob` `6b8bc7f` | `0ab627ecd62b8e9a...` | own `configure`, make | `make test` (tcctest against `CC`, tests2, pp) |
| QuickJS | 2024-01-13 | `3c4bf8f895bfa54b...` | Makefile (`CONFIG_LTO=`) | `make test` |

The full hashes and URLs are in `scripts/real_world_builds.json`. tcc 0.9.27,
its last release, no longer builds against glibc 2.34 and later
(`__malloc_hook`), with Clang either, so its development branch is pinned;
BearSSL is also run with `-DBR_RDRAND=0` (finding L1) for every arm.
QuickJS's default LTO is turned off for every arm: the reference's LTO
needs an LLVM linker plugin the system's `ld` does not have.

## Results

| Project | Arm | Status | Configure differences | Tests (reference → arm) | Compile CPU ratio (median) |
| --- | --- | --- | ---: | --- | ---: |
| bearssl | bcc | build-fail | 0 |  | 13.3 |
| bearssl | clang | pass | | testcrypto: 24/24; testx509: 53/53 | |
| bearssl-no-rdrand | bcc (clang) | pass | 0 | testcrypto: 24/24 → 24/24; testx509: 53/53 → 53/53 | 9.6 |
| bearssl-no-rdrand | bcc-native (clang) | pass | 0 | testcrypto: 24/24 → 24/24; testx509: 53/53 → 53/53 | 13.9 |
| bearssl-no-rdrand | clang | pass | | testcrypto: 24/24; testx509: 53/53 | |
| bzip2 | bcc (clang) | pass | 0 | test: 6/6 → 6/6 | 4.3 |
| bzip2 | bcc-native (clang) | pass | 0 | test: 6/6 → 6/6 | 4.8 |
| bzip2 | bcc-opt (clang) | pass | 0 | test: 6/6 → 6/6 | 3.5 |
| bzip2 | bcc | pass | 0 | test: 6/6 → 6/6 | 4.1 |
| bzip2 | clang | pass | | test: 6/6 | |
| chibicc | bcc (clang) | pass | 0 | test: 43/43 → 43/43 | 15.5 |
| chibicc | bcc-native (clang) | pass | 0 | test: 43/43 → 43/43 | 15.0 |
| chibicc | bcc-opt (clang) | pass | 0 | test: 43/43 → 43/43 | 15.9 |
| chibicc | bcc | build-fail | 0 |  | 12.2 |
| chibicc | clang | pass | | test: 43/43 | |
| cjson | bcc (clang) | pass | 0 | test: 22/22 → 22/22 | 11.9 |
| cjson | bcc-native (clang) | pass | 0 | test: 22/22 → 22/22 | 11.8 |
| cjson | bcc-opt (clang) | pass | 0 | test: 22/22 → 22/22 | 20.9 |
| cjson | bcc | pass | 14 | test: 22/22 → 22/22 | 10.2 |
| cjson | clang | pass | | test: 22/22 | |
| expat | bcc (clang) | pass | 0 | check: 2/2 → 2/2 | 6.8 |
| expat | bcc-native (clang) | pass | 0 | check: 2/2 → 2/2 | 6.5 |
| expat | clang | pass | | check: 2/2 | |
| gawk | bcc (clang) | pass | 0 | check: 1/1 → 1/1 | 10.4 |
| gawk | bcc-native (clang) | pass | 0 | check: 1/1 → 1/1 | 11.7 |
| gawk | clang | pass | | check: 1/1 | |
| hello | bcc (clang) | pass | 0 | check: 6/7 (1 skip) → 6/7 (1 skip) | 9.5 |
| hello | bcc (gcc) | pass | 0 | check: 6/7 (1 skip) → 6/7 (1 skip) | 6.3 |
| hello | bcc-native (clang) | pass | 0 | check: 6/7 (1 skip) → 6/7 (1 skip) | 5.8 |
| hello | bcc | configure-fail | 464 |  |  |
| hello | clang | pass | | check: 6/7 (1 skip) | |
| hello | gcc | pass | | check: 6/7 (1 skip) | |
| jansson | bcc (clang) | build-fail | 0 |  | 9.1 |
| jansson | bcc (gcc) | build-fail | 0 |  | 9.6 |
| jansson | bcc-native (clang) | build-fail | 0 |  | 7.8 |
| jansson | bcc | configure-fail | 60 |  |  |
| jansson | clang | test-fail | | check: 0/1 (1 fail) | |
| jansson | gcc | test-fail | | check: 0/1 (1 fail) | |
| libpng | bcc (clang) | pass | 0 | check: 32/32 → 32/32 | 6.9 |
| libpng | bcc-native (clang) | pass | 0 | check: 32/32 → 32/32 | 6.6 |
| libpng | clang | pass | | check: 32/32 | |
| libyaml | bcc (clang) | pass | 0 | check: 2/2 → 2/2 | 6.5 |
| libyaml | bcc-native (clang) | pass | 0 | check: 2/2 → 2/2 | 5.2 |
| libyaml | bcc | configure-fail | 63 |  |  |
| libyaml | clang | pass | | check: 2/2 | |
| lua | bcc (clang) | pass | 0 | test: 1/1 → 1/1 | 7.3 |
| lua | bcc-native (clang) | pass | 0 | test: 1/1 → 1/1 | 7.1 |
| lua | bcc-opt (clang) | pass | 0 | test: 1/1 → 1/1 | 6.3 |
| lua | bcc | pass | 0 | test: 1/1 → 1/1 | 7.6 |
| lua | clang | pass | | test: 1/1 | |
| lz4 | bcc (clang) | pass | 0 | check: exit status → exit status | 9.1 |
| lz4 | bcc-native (clang) | pass | 0 | check: exit status → exit status | 5.8 |
| lz4 | bcc-opt (clang) | pass | 0 | check: exit status → exit status | 8.3 |
| lz4 | bcc | pass | 0 | check: exit status → exit status | 5.5 |
| lz4 | clang | pass | | check: pass | |
| m4 | bcc (clang) | pass | 0 | check: 234/267 (33 skip) → 234/267 (33 skip) | 12.3 |
| m4 | bcc-native (clang) | pass | 0 | check: 234/267 (33 skip) → 234/267 (33 skip) | 12.7 |
| m4 | clang | pass | | check: 234/267 (33 skip) | |
| oniguruma | bcc (clang) | pass | 0 | check: 21/21 → 21/21 | 7.5 |
| oniguruma | bcc-native (clang) | pass | 0 | check: 21/21 → 21/21 | 6.4 |
| oniguruma | clang | pass | | check: 21/21 | |
| pcre2 | bcc (clang) | pass | 0 | check: 3/3 → 3/3 | 15.1 |
| pcre2 | bcc-native (clang) | pass | 0 | check: 3/3 → 3/3 | 13.9 |
| pcre2 | clang | pass | | check: 3/3 | |
| quickjs | bcc (clang) | pass | 0 | test: exit status → exit status | 5.0 |
| quickjs | bcc-native (clang) | pass | 0 | test: exit status → exit status | 5.2 |
| quickjs | clang | pass | | test: pass | |
| sed | bcc (clang) | pass | 0 | check: 211/260 (49 skip) → 211/260 (49 skip) | 9.6 |
| sed | bcc (gcc) | pass | 2 | check: 211/260 (49 skip) → 211/260 (49 skip) | 7.7 |
| sed | bcc-native (clang) | pass | 0 | check: 211/260 (49 skip) → 211/260 (49 skip) | 10.5 |
| sed | clang | pass | | check: 211/260 (49 skip) | |
| sed | gcc | pass | | check: 211/260 (49 skip) | |
| sqlite | bcc (clang) | pass | 0 | smoke: exit status → exit status (same output) | 2.3 |
| sqlite | bcc-native (clang) | pass | 0 | smoke: exit status → exit status (same output) | 1.4 |
| sqlite | clang | pass | | smoke: pass | |
| tcc | bcc (clang) | pass | 0 | test: 141/141 → 141/141 | 6.8 |
| tcc | bcc-native (clang) | test-fail | 0 | test: 141/141 → 139/141 (2 fail) | 6.7 |
| tcc | clang | pass | | test: 141/141 | |
| xz | bcc (clang) | pass | 0 | check: 19/19 → 19/19 | 16.5 |
| xz | bcc (gcc) | pass | 0 | check: 19/19 → 19/19 | 9.4 |
| xz | bcc-native (clang) | pass | 0 | check: 19/19 → 19/19 | 12.5 |
| xz | clang | pass | | check: 19/19 | |
| xz | gcc | pass | | check: 19/19 | |
| zlib | bcc (clang) | pass | 0 | test: 3/3 → 3/3 | 7.5 |
| zlib | bcc-native (clang) | pass | 0 | test: 3/3 → 3/3 | 8.2 |
| zlib | bcc-opt (clang) | pass | 0 | test: 3/3 → 3/3 | 7.3 |
| zlib | bcc | pass | 0 | test: 3/3 → 3/3 | 8.5 |
| zlib | clang | pass | | test: 3/3 | |

Each "bcc" row is compared with the reference of its identity (the `clang`
row, or `gcc` for `bcc (gcc)`); a ratio is the median over the project's
translation units of bcc's CPU time over the reference's, and "exit
status" marks a test step only its exit status judges. The rows of
bzip2, Lua, cJSON, lz4, chibicc and hello under `bcc (clang)`, and of bcc's
own command line, ran at `main`, which the fixes do not change for them;
every other bcc row ran on the fixed compiler (`56c838daa`). Before the fixes, the libtool projects'
`bcc (clang)` rows had one configure difference each
(`lt_cv_archive_cmds_need_lc`, F2), zlib's had none in `config.h` but built
no shared library (F1, 2 of 3 tests), and sed's had two (F3).

Configure differences that remain, all explained:

- **bcc's own command line** (`bcc` rows): Autoconf's first check runs
  `$CC conftest.c`, which bcc's own command line only analyzes (code
  generation needs `-c`, `-S` or `-o`), so every Autoconf project stops with
  "C compiler cannot create executables". zlib's `configure` asks `$CC -v`
  whether the compiler is GCC-like; bcc's own `-v` without inputs is an
  error, so zlib treats it as a generic `cc` (`-O`, no `-fPIC` shared
  library, no visibility check). cJSON's CMake checks 14 warning options
  bcc's own command line does not model, which it reports as unknown
  (`-Wunknown-warning-option`), so CMake drops them. chibicc's
  `-std=c11` refuses its binary constants (`0b1100_0000`), which only the
  GNU modes and C23 accept in bcc's own policy. BearSSL stops on L1.
- **sed under `--gcc-mode`**: `HAVE_STDCKDINT_H`, since bcc's GCC
  personality claims GCC 14.2, which ships `<stdckdint.h>`, and the host
  GCC is 13.3.
- **cJSON under bcc's own command line**: the warning flags above.

### Explained test failure: tcc's `tcctest` under the native back end

tcc's `make test` compiles `tests/tcctest.c` with `CC` (`-O0 -std=gnu99`) to
make the reference output its own build must match. The native back end's
program crashed after printing 925 of 1,057 lines, in `test_asm_call`:

```c
asm volatile ("push %%rdi; push %%rdi; mov %0, %%rdi;"
              "call getenv@plt;" "pop %%rdi; pop %%rdi"
              : "=a" (s) : "r" (str));
```

`%0` is the output `"=a"(s)`, which the template reads before writing; the
test means `%1`, the input. GCC and Clang happen to put the input in `%rax`
as well (an output without `&` may share an input's register), so `getenv`
gets `"PATH"`; bcc's native allocator put the input in `%rcx`, which GCC's
rules equally allow, and `getenv` read whatever `%rax` held. With `%1` in
the template the native build's output is identical to Clang's, all 1,057
lines. bcc's LLVM back end allocates as Clang does and passes unchanged. Not
a bcc bug, so not counted as one; the native row keeps the failure.

Reference failures, not bcc's: jansson's `check-exports` test fails with
every compiler (binutils 2.42's `nm -D` prints symbol versions the test
does not expect); m4's `198.sysval` check fails in every arm in this
sandbox; neither is counted.

## Findings

### F1. Version scripts naming undefined symbols (fixed, 7611c4dd0)

zlib 1.3.1's `configure` decides whether shared libraries work by linking
a one-function test library with `-Wl,--version-script,zlib.map`, which
names every exported zlib function. Under `--clang-mode` and `--gcc-mode`:

```text
ld.lld: error: version script assignment of 'ZLIB_1.2.0' to symbol 'compressBound' failed: symbol not defined
No shared library support; try without defining CC and CFLAGS
```

so zlib built only `libz.a` and skipped `testshared`. GNU ld, which GCC
and the pinned Clang run on Linux, ignores names a version script gives
that the link does not define; LLD has refused them since LLD 16
(`--no-undefined-version` by default). bcc links every ELF output with
LLD, so it now passes `-Wl,--undefined-version` before the command line's
linker options (`gnu_ld_defaults` in `src/backend/llvm/driver.rs`), and an
explicit `-Wl,--no-undefined-version` still wins. Regression test:
`code_generation_cli::version_scripts_may_name_undefined_symbols_as_with_gnu_ld`
(both back ends, Linux only, since it links), and the expected link
command lines in `backend::llvm::tests::clang`.

### F2. Clang's `-v` quoting (fixed, a2afa73dd)

libtool's `_LT_AC_LANG_C_CONFIG` decides `archive_cmds_need_lc` by linking a
shared library with `-v` and grepping the output for ` -lc `. Clang's `-v`
prints each command with the program quoted and an argument quoted only
when it holds a space, `"`, `\` or `$` (`llvm::sys::printArg` without
`Quote`); only `-###` quotes every word:

```text
 "/usr/bin/ld" -z relro --hash-style=gnu ... -lc -lgcc --as-needed ...
```

bcc's Clang identity printed `"-lc"`, so the grep failed and libtool added
`-lc` to every shared library link. A new `CommandStyle::ClangVerbose`
prints Clang's `-v` form; `-###` keeps quoting every word. Regression tests:
`backend::llvm::driver::tests::each_style_quotes_the_words_its_compiler_quotes`
and `personality_cli::verbose_and_dry_run_print_the_commands`, which now
checks that a shared link's `-v` output contains ` -lc ` under both
personalities.

### F3. Pragmas naming Clang's extension groups (fixed, 56c838daa)

gnulib's `static_assert` check (in `assert_h.m4`, here GNU sed 4.9)
compiles, in C17:

```c
#if defined __clang__ && __STDC_VERSION__ < 202311
 #pragma clang diagnostic error "-Wc2x-extensions"
 #pragma clang diagnostic error "-Wc++17-extensions"
#endif
#include <assert.h>
static_assert (2 + 2 == 4);
```

Clang reports the one-argument `_Static_assert` (glibc's `static_assert`)
as an error and gnulib supplies its own; bcc reported nothing and gnulib
used `<assert.h>`'s. Under Clang's rules a pragma naming an option that
maps extension diagnostics reaches all of them (`pragma_extension_reach`),
and a reached diagnostic's severity then came from the extension policy in
force (`extension_policy_at`), which without `-pedantic` reports nothing, so
`error`, `warning` and `ignored` of `-Wc11-extensions`,
`-Wc23-extensions` and Clang's `-Wvla` all silenced them. Clang maps the
named group's diagnostics as the command-line option of that name does
(`DiagnosticsEngine::setSeverityForGroup`) and leaves the rest to the
command line. `Context::pragma_extension_severity` now does the same: the
mapping the pragma left for the diagnostic's class when a pragma changed
it, the command line's classification for a diagnostic Clang warns of by
default, and the extension policy otherwise (`-Wpedantic` pragmas,
unchanged). Regression test:
`diagnostic_pragmas::clang_pragmas_map_their_own_extension_group`, 18 rows
(C99 and C17; `error`, `warning`, `ignored`; `c11`, `c23`, `c2x`), each
Clang 23's output; the old binary printed nothing for any of them.

### L1. RDRAND intrinsics (left)

[`rdrand.c`](real-world-builds-reproducers-2026-12-17/rdrand.c): BearSSL
0.6's `src/rand/sysrng.c` calls `_rdrand32_step` in a
`__attribute__((target("rdrnd")))` function after including
`<x86intrin.h>`. Clang's and GCC's headers declare `_rdrand16_step`,
`_rdrand32_step` and `_rdrand64_step` (and `<rdseedintrin.h>`'s
`_rdseed*_step`) over `__builtin_ia32_rdrand*_step`; bcc has neither the
declarations nor the builtins, so the call is an implicit declaration, an
error in C99 and later. The `rdrnd` target feature itself is known.
Supporting it needs the six builtins, an IR intrinsic with two results
(the value and the carry flag; LLVM's `llvm.x86.rdrand.32` returns
`{i32, i32}`), its LLVM lowering, native instruction selection and the
ELF and COFF encodings of `rdrand`/`rdseed` with `setc`, an interpreter
answer and a WebAssembly refusal: about 400-600 lines over eight files,
a feature rather than a fix. With `-DBR_RDRAND=0` BearSSL builds and passes
every test in all arms.

### L2. LLD and GNU ld options; `-fuse-ld=` without effect (left)

[`default-symver.sh`](real-world-builds-reproducers-2026-12-17/default-symver.sh):
jansson 2.14's `configure.ac` adds `-Wl,--default-symver` whenever
`__GLIBC__` is declared, and its shared library link then fails under every
bcc arm:

```text
ld.lld: error: unknown argument '--default-symver'
```

The pinned Clang links with the system's GNU ld and succeeds; Clang with
`-fuse-ld=lld` fails the same way, so this is LLD's gap rather than a
compiler bug. What makes it bcc's: the GCC and Clang personalities accept
`-fuse-ld=bfd` (and `gold`, `mold`) and ignore it (driver-modes.md files
it under "build mechanics"), still linking with LLD, so a user cannot work
round it. Two remedies, both left for a decision: honour `-fuse-ld=` by
passing it to the bundled clang's link (an option of bcc's own command
line, the personalities' translation, and `gnu_ld_defaults` only for LLD;
about 100 lines with tests), or link with the system's `ld` under the GCC
and Clang personalities on Linux, as those compilers do, which changes the
documented "the linker is LLD" behaviour.

### L3. `sqlite3.c` peak memory (left)

The 9.3 MB amalgamation (3.4 MB preprocessed), compiled as SQLite's build
compiles it (`-g -O2 -fPIC`), peaks at 1.27-1.30 GB in the debug bcc
against 0.49 GB for Clang (17.5 s CPU for Clang, 33.4 s for bcc). Measured
alone with `/usr/bin/time`: `-E` 78 MB, `-fsyntax-only` 521 MB, `-g -O0 -c`
774 MB, `-O2 -c` 800 MB, `-g -O2 -c` 1,174 MB. About 440 MB is the front
end's syntax tree, semantic facts and provenance (some 130 bytes per
preprocessed byte), and the rest is the LLVM module and its passes, built
while the front end's arenas are still held. No other unit of the campaign
exceeds 1 GB. The native back end, which builds no LLVM module, peaks at
1.05-1.07 GB on the same unit, so the front end's share is the part both
arms have. Not attempted: the front end's footprint is a design matter
(arena lifetimes), not a cheap fix.

## Not attempted

- musl and libc-test, MicroPython, mruby, libuv, mbedTLS, zstd,
  libjpeg-turbo, Csmith batches: not run, for time; mbedTLS 3.6's tests
  need Python packages and MicroPython's build Python.
- SQLite's TCL test suite and `speedtest1`: the autoconf tarball has
  neither, so a fixed SQL workload compared with the reference stands in.
- Lua's full (non-portable) suite, which needs its C test libraries.
- A release build of bcc (forbidden here), so no compile-time comparison
  of like with like.
- The Windows targets: every run is `x86_64-unknown-linux-gnu`.
