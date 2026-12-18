Research date: 2026-12-18.

# Regression sweep after #537 to #541

Five pull requests merged on 17 December after the last full survey (the
[2026-12-17 torture record](gcc-torture-execute-linux-2026-12-17.md), measured
on `e9c75d604`, and its branch binary after #538): #537 (the error limit
with Clang's default of 19, `-ffp-contract`, unknown-option messages,
`#pragma ms_struct` and Microsoft bit-field layout, `#pragma clang fp`,
`__GCC_HAVE_DWARF2_CFI_ASM`), #538 (`-finstrument-functions`,
`-fshort-enums`, enumeration `mode`, `__alignof__` of incomplete arrays),
#539 (the real-world build driver, `-fuse-ld=`, `--undefined-version` for
LLD, `-E`/`-M`/`-fsyntax-only` with `--backend=native`, Clang's
extension-group pragmas, `-v` quoting), #540 (x86 intrinsics: RDRAND,
RDSEED, FMA, F16C, SHA, MOVBE, the XSAVE family and more, `-m<feature>`,
constrained FMA under `FENV_ACCESS`) and #541 (arena large blocks from
1 MiB, attribute token retention, parser stack release). Each was reviewed
alone. This sweep reran everything that has a recorded baseline on the
combined `main`, ran every tracked differential generator, a sample of the
real-world campaign and the compile-time and memory measurements, and
tested the features of different pull requests together.

**Result.** No survey, differential or real-world count moved against its
baseline except where a pull request moved it on purpose, and none of the
three numbers that could have regressed in cost did (CPU time, peak memory,
exact instruction counts). The sweep found four defects, all fixed in this
branch, each with a check that fails on `main`:

- **F1** (#538, widened by #540): under the GCC identity,
  `-finstrument-functions` instrumented bcc's intrinsic header functions,
  which GCC's headers declare GNU `extern inline` and GCC never instruments.
  A program using `_mm_add_ps` and `_rdrand32_step` reported 19 hook calls
  where GCC 13.3 reports 1, and each intrinsic got an out-of-line copy.
- **F2** (older than all five; the error limit and the pragma mapping of
  #537 and #539 made it reachable from more places): under Clang's rules a
  missing `return` was not reported once any error had been, a warning that
  `-Werror`, `-Werror=`, `-pedantic-errors` or a `#pragma clang diagnostic`
  promoted included. `-Werror` with one literal conversion hid every later
  `-Wreturn-type`; Clang reports them.
- **F3** (older than all five; found by comparing the layouts #537 and #538
  changed): for `x86_64-pc-windows-msvc`, a record with
  `__declspec(align(N))` or `aligned(N)` below its natural alignment,
  nested under `#pragma pack`, was packed to N; `cl` and Clang keep its
  whole alignment (12 bytes where they lay out 16).
- **F4** (#537 with #539): `generate_extension_pragma_matrix.py --main
  --check` reported its committed fixture stale on `main`, because its runs
  met the new error limit, which the test replaying them lifts.

The branch's review then found two defects in the first versions of F1
and F2, a gap in F3 and a wrong cause in this record, all fixed in the
review round (each section below says how): F1 recognized embedded
headers by a path prefix; F2's cutoff was the closing brace, where Clang
has read one token more; F3 missed a request on a declaration before the
definition; and the `sqrt(1.0q)` failure this record had put down to
glibc's header was the test giving Clang and bcc different header
searches, which also showed that bcc's GCC identity read its own
`<tgmath.h>` where GCC reads the C library's (now fixed). With the
review round's binary (`9bfd9322d`), the four top-level torture runs and
the three `gcc.dg` countings give `main`'s class in every arm and every
failing arm `main`'s message (the `gcc.dg` tests that include
`<tgmath.h>` under the GCC identity now read glibc's and pass as before);
outputs of the byte-identity corpus are identical to the reviewed head's
(4,477 of 4,477); the review's 48 instrumentation probes give the reviewed
head's results; and over 2,000 records per target the layout comparison
shows no record newly different from Clang (below, F3).

Unless a line says otherwise, everything was measured on the dev-profile
(`cargo build`) binary of `main` at `ea6fac64d` (#541's merge). #543
(native back-end scaling, script tests in CI, C2y diagnostic groups,
`musttail` and Clang's attribute namespace under the GCC identity, `-E`
spacing of GNU comma pastes) merged (`ffb9eb053`) after Parts 1 to 4 had
run; the branch merged it (`95cc64dca`), and "After #543" below reran on
that tree what #543 can reach. The fixes were checked on the branch's
binary before the merge (`3132ae704`) and again after it. Host: Linux 6.8
x86-64, 8 processors shared with other agents (load average 15 to 30
throughout), host GCC 13.3.0, the pinned Clang 23.1.5, GCC 14.2 as a
compile-only reference, Node 26.13.1 for WebAssembly. Scratch data, scripts
and every log are in `build/scratch.sweep1218/`.

## What was run, against what

### Part 1: surveys (the 2026-12-17 method)

`build/scratch.sweep1218/runs.sh` is the 2026-12-17 `runs.sh` and
`after3.sh` with the binary, worktree and output changed: four workers and
a 60-second deadline for the torture runs, three for `gcc.dg`, each run in
its own memory-capped scope. The baselines are the 2026-12-17 branch
binary's runs (`after3`, #538's final binary) and, for the
`--x-file-options` run, which `after3` did not repeat, the 2026-12-17 run
on `e9c75d604`.

| Survey | Baseline (2026-12-17) | `main` at `ea6fac64d` | Per-test diff |
| --- | ---: | ---: | --- |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,533 | 1,533 | none; 646 failing arms, same messages |
| the same, `--implemented-options` | 1,534 | 1,534 | none; 640 failing arms, same messages |
| Torture top level, GCC identity | 1,615 | 1,615 | none; 138 failing arms |
| the same, `--implemented-options` | 1,616 | 1,616 | none; 132 failing arms |
| Torture recursive, Clang identity (of 1,890) | 1,601 | 1,601 | none; 1,512 failing arms |
| Torture recursive, GCC identity | 1,683 | 1,683 | none; 1,006 failing arms |
| Torture recursive, GCC identity, `--x-file-options` | 1,683 | 1,683 | none; 1,004 failing arms |
| Torture recursive, `--implemented-options`, Clang / GCC identity | not run | 1,602 / 1,684 | `eeprof-1` the only change from the plain runs (#538) |
| `gcc.dg`, no runner flags, A0 / B0 (of 2,117) | 1,988 / 1,990 | 1,988 / 1,990 | none; 256 failing arms |
| `gcc.dg`, all three flags, all four arms | 2,007 | 2,007 | none (A0/B0/A1/B1 2,010 / 2,012 / 2,017 / 2,019); 410 failing arms |
| `gcc.dg`, all flags and `--implemented-options`, all four arms | 2,016 | 2,016 | none (2,019 / 2,025 / 2,026 / 2,032); 366 failing arms |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 79/79/80/80/80/80 | 79/79/80/80/80/80 | none |
| WebAssembly torture, Clang / GCC identity | 1,481 / 1,547 | 1,481 / 1,547 | none in class; 13 messages changed (below). The four GCC-identity tests the baseline run timed out under load and recounted as passes (`pr61375`, `pr61517`, `pr61673`, `pr61682`) passed in the run |

"Per-test diff" is `compare-m0.py` (the six-arm signature of every source)
and `msgdiff.py` (status, message with paths normalized, and program exit
of every arm failing in both runs) for torture, `count4.py` and
`dgmsgdiff2.py` for `gcc.dg`, and `wasmdiff.py`, all from
`build/scratch.survey1217/tools/`. Every torture and `gcc.dg` run exits 1,
as before, because wrong results remain in the raw output.

What the brief asked to watch for:

- **The error limit.** Two torture sources stop at it under the Clang
  identity, `cmpsi-2` and `divmod-1` (implicit declarations and implicit
  `int`): `fatal error: too many errors emitted` after 19 errors in every
  arm. Both were front-end errors before, Clang 23 rejects both and stops at
  the same limit, and the runners classify the run by its first errors, so
  neither class nor message changed. The `gcc.dg` runner uses the GCC
  identity, whose default is no limit, as GCC's is; the option list keeps
  `-fmax-errors=` out of what it passes. Nothing for the runners to change:
  a test that expects many diagnostics would need `-ferror-limit=0` only
  under the Clang identity, and no run test does.
- **Options the runners pass.** `-ffp-contract=`, `-m<feature>` and
  `-fuse-ld=` changed no result: #537 put the three `-ffp-contract=` values
  on the list `--implemented-options` passes, but no run test the runners
  select names one, none names `-fuse-ld=`, and the `-m` options #540 made
  known change no test's class. The WebAssembly survey's message for an unknown `-f` option
  changed in 13 front-end errors under each identity (`lto-tbaa-1`, `pr111863-1`, `pr114396`,
  `pr40386`, `pr43236`, `pr68381`, `pr68532`, `pr79388`, `pr93213`,
  `pr97421-1`, `-2`, `-3`, `wchar_t-1`), from clap's "unexpected argument
  '-f' found" to "unknown argument: '-fno-early-inlining'" and the like:
  #537's unknown-option messages; the class is the same.
- **Memory (#541).** No test reached its deadline or a memory cap, and no
  arm crashed.

### Part 2: differential generators

Each ran on `main`'s binary, two workers, in a scope of 2 or 3 GB without
swap (`diffs.sh`, `diffs2.sh`):

| Script | Run | Result | Baseline |
| --- | --- | --- | --- |
| `gcc_identity_differential.py` | round one, seeds 1-1,000 | no finding: 1,000 programs under the GCC identity and 543 under Clang's on bcc's eight arms, 529 against GCC 13.3 | the same counts and no finding on 2026-12-17 |
| | `--shapes r2`, seeds 1-300 | no finding (300 and 282; 223 against GCC 13.3) | the same |
| | `--shapes r3`, seeds 1-300 | no finding (259 and 300; 118 against GCC 13.3; 45 refused by name by the GCC-identity reference) | the same |
| `tail_call_differential.py` | 500 programs; `--deep` 100; `--family struct-result` 300 | every program passes on A0, A1, B0, B1 and B1 with the stack protector; 702 sibling calls emitted and 798 kept by the native back end in the first, nothing refused by name | |
| `rounding_differential.py` | 60 programs × 6 (`--access round,pragma,option --extended`, both identities), 432,000 lines; `--types f128,f16`, 30 × 4, 144,000 lines | no disagreement among bcc's arms; 484 and 64 lines where bcc agrees with neither reference, which the script reports apart | |
| `unwind_differential.py` | 150 programs (a first run of 300 was stopped at 76 by the session's time limit and discarded) | every program passes on all 16 arms (I0, I1, A0 to A3, A0 and B1 with the stack protector, A1 and B1 under the GCC identity, B0, B0 without PIE, B0 and B1 through the object writer, B1 with `-fPIC`); GCC 13.3 and Clang 23 at `-O0` and `-O2` agree with the reference on all 150 | |
| `layout_fuzz.py --target linux` | Clang identity 5,000 records; GCC identity 5,000; Clang identity with `--zero-width 0.4` 3,000 and `--plain` 3,000 | no failure: every record matches GCC 13.3 and the pinned Clang, or the references disagree and bcc follows its identity's compiler (76, 76 and 14 records) | |
| `record_layout_sweep.py` | the 1,135 programs of the integration test | gcc 741, refused 251, rejected 20, documented 123: the fixture is unchanged | the committed `record_layout_sweep.expected` |
| `libc_header_survey.py` | glibc 2.41 sysroot, `--all-headers`, both identities | 1,302 of 1,486 headers (`gnu17`) and 30 of 30 (`c17`) accepted, every one Clang accepts | the 2026-12-17 binary: the same 1,332 |
| `x86_intrinsics_differential.py` | full audit, both identities | Clang identity: the per-arm table equals the audit's after table family for family (1,129 intrinsics, no wrong result). GCC identity (the audit ran only #540's families under it): where it differs from the Clang identity, GCC 13.3 does the same, as `bmi` (`_bextr2_u32`, `_bextr2_u64`, `_mm_tzcnt_32`, `_mm_tzcnt_64`), `bmi2` (`_mulx_u32`) and `movbe` (`_loadbe_*`, `_storebe_*`) are names GCC's headers lack, `lzcnt` needs `-mlzcnt` or a `target` GCC's inlining checks, and `_MM_PICK_OUT_PS` with an index of 78 is an immediate out of range, which GCC rejects and Clang truncates | the 2026-12-17 audit's after column: 1,068 of 1,129 |
| `malformed_input_sweep.py` | seeds 1-8,000 | 8,000 inputs, 8,000 and 7,705 semantic runs under the Clang and GCC identities, every lowering mode and back end for the 886 and 1,036 inputs accepted; no signal, panic, internal error, verifier failure or LLVM error. 20 memory findings and 32 timeouts, below | the 2026-12-17 run, seeds 1-8,000 |
| `generate_extension_pragma_matrix.py` | `--check` with `--main`; `--known --check` | `clang_extension_pragmas.known` up to date; `extension_pragmas_main.matrix` **stale**: **F4** (fixed, below) | the committed fixtures |

`layout_fuzz.py` and `random_program_conformance.py` drive their Linux
references through WSL (`wsl.exe`) from Windows. `layout_fuzz.py` ran here
with a stand-in `wsl.exe` on `PATH` (`build/scratch.sweep1218/shim/`) that
runs the command after `--` on this host and maps the script's
`/mnt/<drive>` paths back, which needs no change to the script; its
`gnu` and `msvc` targets need MinGW-w64 GCC and `cl.exe` and did not run.
Its Windows layouts were compared with Clang's instead (Part 4).
`random_program_conformance.py` reads its generators from a Windows path
and has no Linux platform; the 2026-12-16 campaign's Linux driver for the
same arms (`build/scratch.conf3/conf3.py`, copied to `tools/`) ran
instead: Csmith seeds 3,000,000-3,000,299 (242 tested, 58 discarded where
Clang's `-O0` and `-O2` disagree) and YARPGen seeds 3,000,000-3,000,149 (150
tested), on the ten arms I0, I1, A0 to A3, B0 to B3 with a variant (stack
protector, PIC, split stack, exceptions, rounding math, no sibling calls,
`-fwrapv`) on every tenth program: every arm passes but 10 interpreter
refusals by name in each, and every result equals the 2026-12-16
campaign's for the same seed.
`libc_header_survey.py` surveyed only glibc: the musl sysroot's pinned
package (`musl-dev-1.2.5-r3.apk`) is gone from Alpine's v3.20 repository,
which now serves `-r4` (`fetch_libc_sysroots.py` stops with HTTP 404), and
the MinGW-w64 and MSVC configurations need Windows tools.

### Part 3: real-world builds and cost

`scripts/real_world_builds.py` built zlib, Lua, cJSON, libyaml, xz, GNU
sed, SQLite and BearSSL in its default configuration under the Clang
personality, on the LLVM and native arms, against the 2026-12-17 Clang
reference runs (`build/scratch.realworld/out/*-clang.json`):

| Project | LLVM arm | native arm | Configure differences | 2026-12-17 |
| --- | --- | --- | --- | --- |
| zlib | 3/3 | 3/3 | 0 | the same |
| Lua | 1/1 (official suite) | 1/1 | 0 | the same |
| cJSON | 22/22 | 22/22 | 0 | the same |
| libyaml | 2/2 | 2/2 | 1 (`lt_cv_path_LD`) | the same |
| xz | 19/19 | 19/19 | 1 (`lt_cv_path_LD`) | the same |
| sed | 211/211 (49 skipped) | 211/211 (49 skipped) | 0 | the same |
| SQLite | smoke output equal | smoke output equal | 1 (`lt_cv_path_LD`) | the same |
| BearSSL (default, RDRAND) | 24/24, 53/53 | 24/24, 53/53 | 0 | **build failure** (`_rdrand32_step` undeclared): #540 |

`lt_cv_path_LD` is the bundled `ld.lld`, which the 2026-12-17 record
explains. BearSSL's default build is the one change, the reason #540 was
written. The build driver's per-unit CPU times under `-j3` on this loaded
machine moved both ways (SQLite's four units 126 → 184 s on the LLVM arm,
xz's 115 → 78 s), so cost was measured apart:

**CPU time and peak memory.** Median user plus system seconds of five
interleaved runs pinned to one processor (`build/scratch.perf/measure.py`),
with four arms: `e9c75d604` (the 2026-12-17 survey's `main`, before all five
pull requests), `bcc-after2` (#541's final branch binary, the "branch"
column of the [memory audit](compile-memory-audit-2026-12-17.md)), `main`,
and a byte-identical copy of `e9c75d604` as the A/A control:

| Input and mode | `e9c75d604` | #541 branch | `main` | A/A | `main` / `e9c75d604` | A/A / `e9c75d604` | peak MiB, `e9c75d604` / #541 / `main` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `sqlite3.c -fsyntax-only` | 5.03 | 5.04 | 4.90 | 5.20 | -2.6% | +3.2% | 511 / 353 / 351 |
| `sqlite3.c -c` (LLVM) | 7.63 | 7.52 | 7.29 | 7.57 | -4.4% | -0.8% | 509 / 409 / 404 |
| `sqlite3.c` native assembly | 11.11 | 11.25 | 10.96 | 10.56 | -1.3% | -5.0% | 508 / 358 / 359 |
| `sqlite3.c` native, `--opt=bcc` | 19.26 | 18.43 | 17.01 | 17.70 | -11.7% | -8.1% | 663 / 601 / 599 |
| `quickjs.c -fsyntax-only` | 3.56 | 3.53 | 3.18 | 3.42 | -10.7% | -4.1% | 331 / 236 / 234 |
| `quickjs.c -c` (LLVM) | 7.72 | 6.69 | 6.76 | 7.13 | -12.4% | -7.6% | 431 / 390 / 396 |
| `quickjs.c` native assembly | 9.31 | 9.67 | 9.23 | 9.30 | -0.9% | -0.2% | 332 / 288 / 290 |
| `quickjs.c` native, `--opt=bcc` | 13.05 | 13.04 | 13.69 | 13.54 | +4.9% | +3.8% | 502 / 463 / 462 |

`main`'s peaks are the memory audit's branch peaks to within 6 MiB (sqlite3
348 → 351, 398 → 404 with the LLVM back end; QuickJS 238 → 234, 395 → 396;
the audit's `/usr/bin/time` and these `wait4` figures count the same
pages), and no CPU median is more than 5% above the oldest binary's, inside
the A/A control's spread. The
[compile-time audit's](compile-time-audit-2026-12-15.md) 30 shapes (the
glibc unit, `benches/c`, 2,000 functions, statements, expressions and
structures, 5,000 macros, the deep expression; each under both identities
and in that audit's modes) gave the same picture: the largest `main` /
`e9c75d604` median is +9.5% (`benches17 --syntax-only`, Clang identity,
0.21 → 0.23 s, where the A/A control is +44.6%), every other within +7.5%,
and no peak grew by more than 3 MiB (the glibc unit's `-E`, 37 → 40 MiB),
while most fell, as #541 intended (`deep` 117 → 89 MiB, `structs2k` 112 →
94). Exact instruction counts, which load does not move (the audit's
`icount` tracer), `e9c75d604` → `main`: `--syntax-only bytecode.c`
45,526,043 → 45,745,830 (+0.48%) under the Clang identity and 49,234,128 →
49,441,563 (+0.42%) under GCC's; native with `--opt=bcc` 112,354,371 →
112,509,946 (+0.14%) and 116,043,260 → 116,188,521 (+0.13%). No regression
of more than 10% in CPU time or memory against the records.

### Part 4: features of different pull requests together

Small programs, every applicable bcc arm (the interpreter with and without
`--opt=bcc`, LLVM at `-O0` and with `--opt=bcc -O2`, the native back end
with and without `--opt=bcc`), compared with each other and with the
pinned Clang 23.1.5 and GCC 13.3 (GCC 14.2 for compile-only questions):

| Combination | What was checked | Result |
| --- | --- | --- |
| error limit × `-Werror`, `-Werror=`, `#pragma clang diagnostic` (#539 mapping), `-pedantic-errors`, `-Wfatal-errors`; GCC identity's `-fmax-errors` | error and warning counts on 30 to 45 diagnostics, against Clang and GCC 14.2 | the limit, `fatal error: too many errors emitted` and every promoted diagnostic as Clang and GCC count them, except **F2** (fixed) |
| `-finstrument-functions` × `-fsplit-stack`, `-fexceptions`, `-fstack-protector-all`/`-strong`, sibling calls, `alloca`/VLA frames, deep recursion | hook counts and depth in every arm | all six arms equal each other, Clang and GCC under both identities |
| `-finstrument-functions` × #540's intrinsic headers (RDRAND, FMA, F16C, FSGSBASE, `<ia32intrin.h>`, SSE) | hook counts | the Clang identity equals Clang (19 calls); the GCC identity gave 19 where GCC gives 1: **F1** (fixed) |
| enumeration `mode` and `-fshort-enums` × `#pragma ms_struct`/`-mms-bitfields` × `#pragma pack` × `packed`, enumeration bit-fields | size, alignment, bytes and values; 240 Linux configurations against GCC and Clang (`tools/enumlayout.py`); 4,000 records per target and setting on `x86_64-pc-windows-msvc`, `x86_64-w64-mingw32` and Linux with and without `-mms-bitfields` against Clang's record layout (sizes and offsets from Clang's IR, bit positions from `-fdump-record-layouts`, `ms/`) | Linux: no difference with either compiler. Windows targets: no record `main` lays out differently from the 2026-12-17 binary's except to match Clang where that binary did not (sizes and offsets: 0 worse, 121 and 455 better of 4,000 on MSVC and MinGW). Of the 412 (MSVC) and 221 (MinGW) still different, the MinGW ones and most MSVC ones are the classes #537 records (zero-width bit-fields under packing, where MinGW follows GCC; GNU `packed` and `aligned` on members); with member attributes and zero-width fields left out, MinGW has none and MSVC 12 of 2,000, each a record asking for less alignment than it needs under `#pragma pack`, with or without enumerations: **F3** (fixed). With F3 the MSVC count is 402: 10 records more match Clang and none fewer; MinGW's 221 do not move; with member attributes and zero-width fields left out MSVC has none left, in sizes, offsets and bits, with and without `-fshort-enums` |
| FMA and F16C intrinsics × `FENV_ROUND`, `FENV_ACCESS`, `fesetround`, `-ffp-contract=on`/`fast`/`off` | results in each mode | bcc's arms agree with each other (the interpreter refuses a fused multiply-add outside round-to-nearest by name); with GCC and Clang in every dynamic mode. Under `FENV_ROUND` `fma` and `__builtin_fma` round in the static mode and the intrinsics in the dynamic one, which `middle-end.md` ("Constant rounding modes") records; Clang ignores the pragma on x86 ("not supported") and GCC ignores it, so they have no answer there. Without the option, Clang contracts `a * b + c` at `-O0` and `-O2` (its default `on`) and bcc does not, which `language-standards.md` records as a choice C permits |
| `-fuse-ld=bfd`, `lld`, `gold` × `-fsplit-stack` × `--native-object`, both personalities, linking from source and from `-c` objects | 2,000 frames of 4 KiB under `ulimit -s 1024` | every combination links and runs |
| attributes of 100,000 to 400,000 tokens in macros (#541's retention) × the error limit | time, peak memory, error counts | linear (200,000 tokens 4.9 s, 400,000 8.1 s; the 2026-12-17 binary the same), peaks the same or smaller (an attribute list of 100,000 `unused`: 110 → 66 MiB), 100 errors in one attribute stop at the limit as in Clang; under the GCC identity bcc gives 101 errors where GCC 14.2 gives 100 (one extra "invalid alignment attribute" after an undeclared identifier, the same on the 2026-12-17 binary) |

## Findings and fixes

### F1: header intrinsics instrumented under the GCC identity

```c
#include <xmmintrin.h>
int printf(const char *, ...);
static int events;
__attribute__((no_instrument_function)) void __cyg_profile_func_enter(void *f, void *c) { events++; }
__attribute__((no_instrument_function)) void __cyg_profile_func_exit(void *f, void *c) { events++; }
int main(void) {
    __m128 x = _mm_add_ps(_mm_set1_ps(2), _mm_set1_ps(3));
    float f[4]; _mm_storeu_ps(f, x);
    printf("f=%g events=%d\n", f[0], events);
}
```

`bcc --compiler-identity=gcc -finstrument-functions` printed `events=9` in
every arm; GCC 13.3 prints `events=1` at `-O0` and `-O2`, Clang 23 and bcc's
Clang identity `events=9`. GCC's intrinsic headers declare every function
`extern __inline` with `__gnu_inline__, __always_inline__, __artificial__`,
and GCC instruments no GNU `extern inline` definition (#538's own measured
rule); bcc's headers declare them `static`, as Clang's do, so under the GCC
identity they were instrumented, and each got an out-of-line copy for its
address. GCC does instrument a `static` `always_inline` function, also in a
system header (`sa`/`si`/`saa` in `x/sh.c`: 2 calls each with GCC), so the
rule is not "system header" but "bcc's embedded header": under GCC's rules
an `always_inline` function defined in one of bcc's embedded headers gets
no calls (`lowering/instrumentation.rs`, `gcc_header_intrinsic`). The
headers that define such functions are the intrinsic headers (GCC's are
`extern inline`) and `<tgmath.h>`, whose overloaded wrappers GCC's
`<tgmath.h>` (the C library's) does not have, so GCC calls no hook there
either. The review found that the first version recognized those headers
by their path prefix (`<built-in>/`), so a user file at the relative path
`<built-in>/local.c` lost its own `always_inline` function's calls; the
source manager now marks each file header search takes from the embedded
set (`Context::is_builtin_header`), whatever a user file's path spells
(test `user_files_named_like_embedded_headers_keep_their_calls`, which
fails on the reviewed head). Introduced by #538
(the option), widened by #540 (29 headers now). Test:
`intrinsic_header_functions_follow_each_identity`, which counts the
`func_addr` of `_mm_add_ps` in the IR under each identity; it fails on
`main`. With the fix the combined program (`x/inst3.c`: RDRAND, BSWAP,
POPCNT, FMA, F16C, FSGSBASE) prints GCC's `events=1` under the GCC identity
in all four compiled arms, and Clang's 19 under the Clang identity.

### F2: Clang's `-Wreturn-type` silenced by promoted warnings

```c
int f(void) { int x = 1.5; return x; }
int g(int a) { if (a) return 1; }
```

`bcc -Werror -fsyntax-only` reported only the literal conversion; Clang 23
reports both as errors. Clang skips its analysis-based warnings once an
*uncompilable* error has occurred (`hasUncompilableErrorOccurred`), which
`DiagnosticIDs::ProcessDiag` sets only for an error by default; bcc's
return-flow check asked for any error. The same held for an extension
diagnostic that `-pedantic-errors`, `-Werror=c23-extensions` or #539's
`#pragma clang diagnostic error "-Wc23-extensions"` made an error, which
also kept `-Wunused-variable` quiet in later functions. The check now asks
`uncompilable_error`, which the reachability warnings already used, and an
extension diagnostic no longer counts as an error by default under Clang's
rules (`Context::first_default_error`). Under the GCC, TCC and MSVC
identities nothing changes. Not introduced by these pull requests (the
2026-12-17 binary behaves the same), but the error limit and the pragma
mapping made it easy to reach. Test: the golden
`sema-return-type-werror-clang` (`-Werror`, a pragma-mapped extension and
three missing returns), whose three `-Wreturn-type` errors `main` does not
print; the 346 tests of the diagnostic, pragma, error-limit and personality
suites pass with it.

The review found where the first version's cutoff was wrong: `int f(void)
{}` followed by `#error late` gave the missing-return warning, which Clang
does not give, while with `int x;` between them Clang gives it too. Clang
has one token of lookahead: `ConsumeBrace` lexes the token after the
closing brace, running every directive before it, before
`ActOnFinishFunctionBody` asks its question, so an error read on the way to
that token (an `#error`, a missing include, the end of the input inside
`#if`, an unterminated comment) stops the function's flow warnings, and a
function that ends the input has read everything. Under Clang's rules
`prior_error_read` now compares the first error by default with the
position of the parser token after the brace (`following_token_vector`),
or takes every error when there is none; GCC's cutoff stays the brace.
Goldens `sema-return-type-lookahead-*-clang` (six shapes; four fail on the
reviewed head). Over the review's 128-case flow matrix (eight effects,
early and late, times eight subjects) the sets of flow-sensitive warnings
equal Clang's in 111 cases (107 on the reviewed head, 83 on `main`); the
four that changed are the late `#error` cases, now as in Clang, and the
other 17 are `main`'s gaps in unreachable-code and uninitialized-variable
warnings; the GCC identity's 128 are unchanged. bcc's `#bogus` (an unknown
directive) is a warning where Clang and GCC make it an error, so after
`#bogus` bcc still gives the warning Clang does not: recorded, not changed
here.

For #542 (diagnostics merged in reading order across phases): the rule is
"an error by default whose reading position is at or before the reading
position of the first parser token after the function's closing brace"
(`Context::reading_position` of `Context::following_token_vector`), the
same `ReadingPosition` comparison `first_default_error` and
`prior_error_read` already make, so a reading order #542 defines across
phases can replace the comparison without changing the rule.

### F3: Microsoft layout of a record that asks for less than it needs

```c
struct __declspec(align(4)) F { long long x; };
#pragma pack(push, 1)
struct PF { char c; struct F m; };
#pragma pack(pop)
```

For `x86_64-pc-windows-msvc`, Clang 23 (as `cl`) lays `PF` out in 16 bytes,
aligned to 8, with `m` at offset 8; bcc gave 12 bytes, alignment 4, `m` at
4. A record whose definition asks for an alignment (`__declspec(align)` or
GNU `aligned`) requires of a containing record its whole alignment, even
when the request is below what its members need: Clang's
`MicrosoftRecordLayoutBuilder::getAdjustedElementInfo` takes the type's
alignment when `ASTContext::isAlignmentRequired` says the type carries a
request, and `#pragma pack` cannot lower it. bcc recorded only the request
(4) as the record's required alignment. Found by the enumeration-layout
comparison (Part 4), whose residual Microsoft-target differences with
member attributes and zero-width fields left out were all of this shape;
not introduced by these pull requests (the 2026-12-17 binary lays it out
the same), and it reaches only Microsoft targets. The record's required
alignment now includes its own alignment when it asks for one
(`semantic_analysis/declarations.rs`). Test:
`msvc_record_alignment_requests_require_the_whole_alignment`, which checks
`__declspec(align(4))`, GNU `aligned(2)` on a record in an array member and a
record without a request, against Clang, on the MSVC target and (packed
throughout) on Linux. Over the Part 4 comparison's 4,000 random records
per target, the fixed binary against `main`: on `x86_64-pc-windows-msvc`
10 more records match Clang and none fewer (412 → 402 different), and with
member attributes and zero-width fields left out 12 → 0 of 2,000 in sizes
and offsets and 0 in bit positions; on MinGW nothing moves (221). (The
unit test checks GNU `aligned`, which the default configuration takes on
every target; `__declspec(align)` needs `-fms-extensions` in bcc, which
Clang's driver turns on for MSVC targets by itself, as
`language-standards.md` records, and lays out the same.)

The review found that a request on a declaration before the definition
was lost: `struct __declspec(align(4)) F; struct F { long long x; };`
inside `#pragma pack(1)` was 9 bytes, aligned to 1, where Clang lays it
out in 16. Clang merges an alignment request from every declaration of a
record before its definition into the type (the largest wins; one after
the definition changes nothing), with either spelling and on every
target, so `struct __attribute__((aligned(16))) B;` before `struct B {
long long x; }` makes `B` 16-aligned on Linux too; GCC 13.3 ignores
attributes on such a declaration. Under Clang's rules bcc now records the
request on the declaration (`note_forward_alignment`) and the definition
keeps the larger (test
`clang_keeps_alignment_requested_before_the_definition`, Clang on MSVC and
Linux, GCC on Linux). Over the comparison's generator with such
declarations added to 30% of records (2,000 records per target): records
that differ from Clang fall from 610 to 112 on MSVC (with
`-fms-extensions`), 658 to 101 on MinGW and 604 to 0 on Linux, none
newly different, and without forward declarations nothing moves on any of
the three targets.

### F4: the pragma matrix's main runs met the error limit

`generate_extension_pragma_matrix.py --main <main's bcc> --check` reported
`extension_pragmas_main.matrix` stale on `main`: its four C99 cases of
`#pragma clang diagnostic error "-Weverything"` over every extension the
table holds, which report 21 errors, now stop at #537's limit of 19 errors
and a fatal one, while the fixture was written before #537 merged, and
`other_pragmas_match_main`, which replays it, passes `-ferror-limit=0`. A
script problem from #537 and #539 together. The script's `--main` runs now
pass `-ferror-limit=0` as the test does, and the committed fixture checks
as up to date.

### Byte identity

Programs the fixes do not touch compile as on `main`: `--emit=ir` with and
without `--opt=bcc`, `--emit=llvm`, native assembly with and without
`--opt=bcc -O2`, and `-E`, under both identities, over
`tests/fixtures/programs`, `tests/fixtures/lowering`, `benches/c` and every
16th top-level torture source, and every diagnostic golden with its own
arguments (`tools/ident.sh`, stdout, stderr and exit status compared):
4,477 of 4,478 identical; the one difference is F2's new golden. F1 changes
only programs built with `-finstrument-functions` under the GCC identity
that include a resource header's `always_inline` function, and F3 only
Microsoft layouts (`x86_64-pc-windows-msvc`), which the Linux comparison
does not reach; F3's reach is measured in its section.

## After #543

The merged tree's binary (`95cc64dca`: `main` at `ffb9eb053` and this
branch) reran the surveys #543 can reach:

| Survey | `ea6fac64d` | merged tree |
| --- | ---: | ---: |
| Torture top level, all six arms, Clang / GCC identity | 1,533 / 1,615 | 1,533 / 1,615 |
| the same with `--implemented-options` | 1,534 / 1,616 | 1,534 / 1,616 |
| Torture recursive, Clang / GCC identity | 1,601 / 1,683 | 1,601 / 1,683 |
| the same with `--implemented-options` | 1,602 / 1,684 | 1,602 / 1,684 |
| the same, GCC identity, `--x-file-options` | 1,683 | 1,683 |
| `gcc.dg`, no flags, A0 / B0 | 1,988 / 1,990 | 1,988 / 1,990 |
| `gcc.dg`, all three flags, all four arms | 2,007 | 2,007 |
| `gcc.dg`, with `--implemented-options`, all four arms | 2,016 | 2,016 |
| `dfp` | 79/79/80/80/80/80 | 79/79/80/80/80/80 |

Every source and test has its `ea6fac64d` class in every arm, the native
arms B0 and B1 included, and every arm failing in both its message, so
neither #543 nor this branch's fixes moved a survey result. `-E` of the 312
inputs of the byte-identity check under both identities is the same on the
merged tree as on `ea6fac64d` (624 of 624): #543's comma spacing changes
none of them, and the fixes touch no preprocessing. The script tests as CI
now runs them (`python -m unittest discover -s scripts -p 'test_*.py'`):
291 tests, OK (2 skipped) on the merged tree; on `ea6fac64d` five of them
failed on this Linux host (`test_conformance_common`'s WSL path tests and a
`test_libc_header_survey` classifier test), which #543 fixed. The
differentials, real-world builds and cost measurements were not repeated:
#543's back-end changes are output-preserving by its own byte-identity
check, and none of the sweep's findings is in the code it changed.

## Not fixed, recorded

- **Clang's `-Wgnu-statement-expression`** (and the other `-Wgnu-*`
  subgroups bcc does not model) is unknown on the command line, and a
  `#pragma clang diagnostic` naming it is dropped silently, so `#pragma
  clang diagnostic error "-Wpedantic"` followed by `ignored
  "-Wgnu-statement-expression"` still gives an error per statement
  expression where Clang gives none. The subgroup bcc does model,
  `-Wgnu-zero-variadic-macro-arguments` (and `-Wgnu` through it), reaches
  the omitted variadic arguments (`ExtensionOptionName::parse`); the
  review confirmed a pragma naming it maps them. The same on the 2026-12-17
  binary; modelling the rest of Clang's GNU groups is a feature, not a fix.
- **`-Wfatal-errors` with pragma-mapped errors** matches Clang (a
  pragma-mapped error is not fatal); with F2 fixed, the warnings Clang prints
  between them now appear too.
- **`--tokens` of a 2.9 MB nesting input** (sweep seed 1197,
  `nesting:compound-literal-default`) takes 10 to 12 s, 6 of them in the
  kernel writing 2.27 million lines, on `main` and on `e9c75d604` alike: the
  amplification the malformed-input record lists.
- **`fetch_libc_sysroots.py`'s musl pin** points at a package Alpine
  replaced (`musl-dev-1.2.5-r3` → `-r4`); re-pinning needs a reviewed hash.
  (Fixed the same day: pinned to `-r4`, its hash checked against the
  control segment's SHA-1 in Alpine's APKINDEX. The survey of the musl
  sysroot then accepted every header Clang accepts: 105 units in `gnu17`
  and 29 in `c17`, and with `--all-headers` 1,143 of 1,171, the 28 others
  being headers Clang rejects.)
- **`<tgmath.h>` under each identity (review round, fixed).**
  `glibc_float128_math_and_stdlib_paths_match_clang` runs only when
  `target/sysroots/glibc-x86_64-linux` exists, which CI never fetches. It
  failed when the sweep fetched the sysroot, and the first version of this
  record blamed glibc 2.41's header. The review traced it to the test: it
  put the sysroot ahead of Clang's resource directory (`-isystem`) but
  behind bcc's (`--idirafter`), so Clang read glibc's `<tgmath.h>` and bcc
  its own; with the same search both read the same header and agree (both
  accept glibc's, both reject `sqrt(1.0q)` through their resource
  headers). The test now gives both compilers the same search and says
  when it skips. Comparing every bundled header a C library also provides
  (`float.h`, `iso646.h`, `limits.h`, `stdalign.h`, `stdarg.h`,
  `stdatomic.h`, `stdbit.h`, `stdbool.h`, `stdckdint.h`, `stddef.h`,
  `stdint.h`, `stdnoreturn.h`, `tgmath.h`; hosted and `-ffreestanding`)
  against Clang 23 and GCC 13.3 by the files each reads: under the Clang
  identity bcc reads the header Clang reads in every case (Clang's own
  wrap `#include_next` for `limits.h` and `stdint.h` when hosted, as bcc's
  do). Under the GCC identity one differed: GCC ships no `<tgmath.h>` and
  reads the C library's (glibc's selects with `__builtin_tgmath`), while
  bcc gave its own, Clang's overloaded one. Under the GCC identity bcc's
  `<tgmath.h>` now reads the next one in the search with `#include_next`
  when there is one, so a GCC-identity program gets the C library's header
  as with GCC, and bcc's own (which follows GCC's results, `conj`'s `-0`
  and the `_FloatN` types) serves only where no C library has one
  (`-nostdlibinc`, a bare sysroot); test
  `tgmath_header_follows_each_identity`. The other GCC-identity
  differences are in files GCC reads around the same selection
  (`limits.h` through `syslimits.h`, `stdint.h` through `stdint-gcc.h`
  when freestanding), not in which header a program gets; `stdbit.h` and
  `stdckdint.h` are GCC 14's, which bcc's GCC identity follows.
- **Diagnostic order** (a parser-phase extension diagnostic before an
  earlier semantic warning) differs from Clang's in F2's golden; the
  diagnostic-ordering branch owns it.

### The malformed-input sweep's findings

The 2026-12-17 run (seeds 1-16,000, `build/scratch.survey1217/msweep`)
found, among seeds 1-8,000, 20 memory findings (10 seeds, both
identities) and 10 timeouts (5 seeds). This run found the same 20 memory
findings and 32 timeouts in 21 seeds, while four
other measurement streams ran beside it (load average 15 to 30). Each
timeout seed was run again alone (`mre.sh`) on `main` and on
`e9c75d604`:

| Seeds | Finding | Alone, `main` | Alone, `e9c75d604` | Class |
| --- | --- | --- | --- | --- |
| 1865, 6262, 6362 (casts), 7650 (`if`), 3392, 6343, 6951 (macros), 2700, 3836, 6179 (statement expressions), under both identities | 1,000 to 1,054 MB, just over the 1,000 MB cap | the same seeds as on 2026-12-17 | | the recursive descent's frames at the 2^18 nesting limit, which the 2026-12-17 record measured as linear; #541's stack release does not lower the peak, which comes before it |
| 2605 | `nesting:array-default` over 10 s | reproduces | reproduces | quadratic in GCC and Clang too (#534's record) |
| 5283, 7165 | a file that includes itself, over 10 s in the semantic run | reproduces (5283: 9.5 s of user time, 595 MB) | reproduces (9.6 s, 835 MB) | the 2026-12-17 class "no error limit": the limit now stops the report at 20 errors, but the time goes into expanding the inclusion before the first error, so it remains; #541 took 29% off the peak |
| 2426 | the same, in a generated program | times out only under the GCC identity | under both | **removed under the Clang identity by the error limit**: 1.8 s of user time and 127 MB instead of 6.2 s and 674 MB, 19 errors instead of 9,608; GCC's identity has no limit, as GCC has none (GCC stops at its fatal missing include) |
| 4273 | a file that includes itself, `--tokens` | reproduces under the GCC identity | under both | the same class |
| 1197, 6967, 4351, 5566, 5592, 3321, 3316, 5596, 5626, 3154, 5582, 5603, 6211, 5629, 5635, 7373 | timeouts in `--tokens`, the semantic run and the WebAssembly back end | no finding | no finding but 4351's `--tokens` (just over the deadline; the inputs of 1197, 6967 and 4351 are the nesting tests' 2.9 MB listings, which take 10 to 12 s on either binary) | load: none reproduces on `main` alone (1197's `--tokens` of a 2.9 MB nesting input takes 10 to 12 s alone on both, 6 s of it writing 2.27 million lines, the amplification #534's record lists) |

So the error limit removed one class under the Clang identity (a
self-inclusion whose errors come early), the memory work lowered the
self-inclusion peaks, and the nesting-limit memory class and the
self-inclusion timeouts whose cost precedes their first error remain, as
recorded on 2026-12-17.


## Reproduce

```sh
d=build/scratch.sweep1218
bash $d/runs.sh all            # surveys (stage names: top dg dfp rec wasm)
bash $d/diffs.sh; bash $d/diffs2.sh
bash $d/rw.sh                  # real-world sample
python3 build/scratch.perf/measure.py OUT.json 5 5 $d/perf/cases.tsv "e9c=...,after2=...,main=...,aa=..."
bash $d/tools/ident.sh $d/ident/list.txt
```
