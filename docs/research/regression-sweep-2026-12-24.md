Research date: 2026-12-24.

# Regression sweep after #557 to #564

Seven pull requests merged after the [2026-12-20 sweep](regression-sweep-2026-12-20.md),
whose `main` (`a3982f96b`, #555's merge) this record calls the baseline:
#560 (that sweep's record and its `rounding_differential.py` fix), #558
(the wide-vector calling convention), #559 (AVX-512 in the native back
end: ZMM registers, phase 1), #557 (Clang's `target` multiversioning),
#561 (AVX-512 phase 3: the remaining F/VL/DQ/BW intrinsic families, version
and clone bodies' calls), #562 (attribute lists in every position through
one filter, the `optimize` attribute and pragma classification,
`nonstring`, driver personality options, the Clang attribute-spelling
table) and #564 (clone calls receive a wide result in the callee's
registers, `nearbyint`/`cbrt` in their rounding modes, immediates in
`sizeof`/`typeof` by operand type). The sweep ran, on the combined `main`
(`29d2456b3`, #564's merge) beside the baseline's binary, the top-level
torture surveys (native and WebAssembly), the three `gcc.dg` countings,
`dfp`, the multiversioning and x86 intrinsic differentials, the
malformed-input sweep, the real-world diagnostics and builds, and the CI
timings. It did not repeat, of what earlier sweeps measured: the recursive
torture countings; the malformed-input sweep beyond seed 2,000 (2026-12-20
ran 8,000); the reduced diagnostic corpora of 2026-12-20 (the
repository's fixtures and programs and the 1,076-source `gcc.dg` slice;
only the real-world set was rerun); `layout_fuzz.py` and the extension
pragma matrices' `--check`; the random-program conformance subset; and
OpenBLAS, which only the x86 intrinsics audit built.

**Result.** No survey, differential or real-world count moved against the
baseline except where a pull request moved it on purpose. Every difference:

- `gcc.dg`'s `pr91734` passes again and `sinatan-1` is a wrong result again
  instead of a refusal by name (every arm of all three countings): #562
  takes `optimize("Ofast")` and the other options that only permit
  transformations, which the 2026-12-20 record's O3 proposed. No unit of
  any corpus is newly refused by name for an `optimize` option.
- Real-world builds that use AVX-512 or `target`/`target_clones` now build
  and pass where the baseline failed: BLAKE3 on both arms and SLEEF on the
  LLVM arm (#561's phase-3 intrinsics), libsodium on the native arm (#559's
  ZMM registers).
- Torture and WebAssembly counts equal the 2026-12-20 records exactly once
  five tests that timed out under the machine's load (load average 22 to
  39 throughout) are rerun alone, on either binary.

Not one of 1,420 real-world compilations (eight projects, 355 units, two
option sets, both identities) changed its diagnostics or its exit status
between the baseline and `main`, so #562's attribute-position rules and
#557/#561's refusals reached no unit of that corpus.

The sweep fixed one compiler defect (F1, below) and records four
observations (O1 to O4), none introduced by these pull requests.

Unless a line says otherwise, every number was measured on dev-profile
binaries: `main` at `29d2456b3` and the baseline at `a3982f96b`, run side
by side on this host, test for test, the baseline with its own `scripts/`.
No pull request merged into `main` during the sweep. Host: Linux 6.8
x86-64, 8 processors shared with two other agents' builds (load average 22
to 39), host GCC 13.3.0, the pinned Clang 23.1.5, GCC 14.2 as a
compile-only reference, Node 26.13.1. The 2026-12-20 sweep's scratch
directory had been removed by the workspace cleaner, so its scripts were
rebuilt from the records (Reproduce, below); the baseline's counts equal
the 2026-12-20 records' in every row, which checks the rebuild.

## Part 1: surveys

| Survey | Baseline `a3982f96b` | `main` `29d2456b3` | Per-test diff |
| --- | ---: | ---: | --- |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,533 | 1,533 | none in class; no message changed |
| the same, `--implemented-options` | 1,534 | 1,534 | none |
| Torture top level, GCC identity | 1,615 | 1,615 | none; 138 failing arms, same messages |
| the same, `--implemented-options` | 1,616 | 1,616 | none; 132 failing arms |
| `gcc.dg`, no runner flags, A0 / B0 (of 2,117) | 1,987 / 1,989 | 1,988 / 1,990 | `pr91734` refused → pass (#562); 258 → 256 failing arms, same messages |
| `gcc.dg`, all three flags, A0 / B0 / A1 / B1 | 2,009 / 2,011 / 2,016 / 2,018 (2,006) | 2,010 / 2,012 / 2,017 / 2,019 (2,007) | the same; `sinatan-1` refused → wrong result (#562) |
| `gcc.dg`, all flags and `--implemented-options` | 2,018 / 2,024 / 2,025 / 2,031 (2,015) | 2,019 / 2,025 / 2,026 / 2,032 (2,016) | the same |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 79/79/80/80/80/80 | 79/79/80/80/80/80 | identical output, line for line |
| WebAssembly torture, Clang identity, `--implemented-options`, W0 / W1 (both) | 1,572 / 1,568 (1,567) | 1,572 / 1,568 (1,567) | none |
| WebAssembly torture, GCC identity, `--implemented-options`, W0 / W1 (both) | 1,641 / 1,637 (1,636) | 1,641 / 1,637 (1,636) | none |

"Per-test diff" compares, per source and arm, the class, and for every arm
failing in both runs the message (paths normalized). Under the load the
Clang-identity runs timed out in `memclr`, `memcpy-a1`, `-a2`, `-a4` and
`-a8` (12 arms of `main`'s plain run, 14 of the baseline's
`--implemented-options` run, one or five W1 arms): each passes in every arm
when run alone with one worker, on both binaries, and the table counts
those runs. The recursive torture countings were not repeated; nothing in
the top-level runs or the merged pull requests points at `ieee/` or
`builtins/`.

`pr91734` and `sinatan-1`: their ten and one functions carry
`optimize("Ofast")`. #546 had refused the whole `fast-math` family by name;
#562 classifies the `optimize` options by whether they change what a
program means and ignores those that only permit transformations, as the
2026-12-20 record's O3 suggested. `pr91734` then computes the exact
answers it checks again, and `sinatan-1`'s expected output needs GCC's
`sin (atan (x))` fold, so it is a wrong result, as before #546.

## Part 2: differential generators and diagnostics

| Generator | Size | Result | Against |
| --- | --- | --- | --- |
| `multiversion_differential.py` | 200 programs, `target_clones` | every arm passes on all 200; every oracle and symbol-table check agrees; the interlinking checks agree on 177 (the others have only `static` functions) | the same as 2026-12-20 |
| | 200 programs, `--attribute target` (#557) | every arm passes; every oracle agrees; interlinking on 154 | new |
| `x86_intrinsics_differential.py audit` | every family, both identities | no wrong result in any arm. Clang identity: AVX512F 958 of 1,408 intrinsics pass in every arm (430 missing, 20 unprobed) where 2026-12-20 had 896 (494 missing, 18 unprobed); AVX512DQ, absent then, 118 of 224; AVX512VL 918 of 1,226; AVX512BW 276 of 318, AVX512VLBW 388 of 510, AVX512VLDQ 117 of 177; every other AVX-512 family complete (#561). GCC identity: the audit's recorded differences only (`lzcnt`, `movbe`, the AVX512VL VNNI operand types) | #553's and #561's records |
| `malformed_input_sweep.py` | seeds 1-2,000 of a regenerated corpus (no quick mode exists; 2026-12-20 ran 1-8,000) | 2,000 inputs, 2,000 and 1,926 semantic runs and every lowering mode and back end for the 209 and 254 accepted inputs; no signal, panic, internal error, verifier failure or LLVM error. 2 memory findings (seed 1865, the recorded nesting-limit class) and 15 timeouts at 10 s, from seven inputs (564, 733, 1005, 1172, 1197, 1455, 1643) that take 4 to 54 s on the baseline's binary too, user time within noise of `main`'s | the recorded classes |

Real-world diagnostics: `diagnostic_parity.py` over zlib, Lua
(`-DLUA_USE_LINUX`), cJSON, LZ4, bzip2, libyaml, BearSSL and SQLite's
amalgamation, 355 units, with `-Wall -Wextra` and with the strict set
(`-pedantic` and eleven more warnings), under each identity, against the
pinned Clang and GCC 14.2, both binaries:

| Corpus | Clang identity, baseline → `main` | GCC identity, baseline → `main` | Units whose bcc output changed |
| --- | ---: | ---: | --- |
| real world, `-Wall -Wextra` (355 per identity) | 354 → 354 | 350 → 350 | none |
| real world, strict set (355 per identity) | 29 → 29 | 23 → 23 | none |

Counts are units whose diagnostics and status equal the reference's. Not
one unit's diagnostics, lines or status changed between the binaries under
either identity: #562's attribute-list positions and #557/#561's new
refusals reach none of these units. (The unit list was rebuilt here, so
the totals differ from 2026-12-20's 351.)

## Part 3: real-world builds

`scripts/real_world_builds.py`, the 2026-12-20 sample on the LLVM and native
arms (Clang personality) and every project that uses `target`,
`target_clones` or AVX-512 under both personalities; the reference is the
pinned Clang 23.1.5. The baseline built the AVX-512 projects too:

| Project | LLVM arm | native arm | GCC personality, LLVM / native | Baseline, LLVM / native | Against 2026-12-20 |
| --- | --- | --- | --- | --- | --- |
| xxHash | pass, dispatch to AVX512F | pass | pass / pass | pass / pass | the same |
| libdeflate | pass | pass | **build failure** (O1) / the same | pass / pass | GCC personality not run before |
| BLAKE3 | pass (`test.py` under every forced feature set) | pass | pass / pass | **build failure** / the same: `_mm256_cvtepi64_epi32` undeclared | new: passes since #561 |
| zlib-ng | pass | pass | pass / pass | pass / pass | new |
| libsodium | pass | pass | pass / pass | pass / **build failure** (ZMM in the native back end) | native: passes since #559, as #553's record foresaw |
| SLEEF | pass (`tester3` hashes) | pass | 4 tests fail (O2) / the same | **build failure**: `_mm512_cvt_roundpd_epi32`, `_mm512_roundscale_pd` / pass (its configure leaves AVX-512 out when the probe fails) | new: passes since #561 |
| zlib | 3/3 | 3/3 | | | the same |
| Lua | official suite passes | passes | | | the same |
| libyaml | passes | passes | | | the same |
| xz | passes | passes | | | the same |
| BearSSL | passes | passes | | | the same |
| zstd | every test target passes | passes | | | the same |
| SQLite | smoke output equal | equal | | | the same |
| Mbed TLS | 130/130 | 129/130: `psa_crypto`'s persistent keys | | | the same; Clang's own build 129/130 here too |
| libuv | 429/440 | 429/440 | | | the same as Clang's (429/440) |
| musl | passes, output equal | passes | | | the same |
| sed | 211 (49 skipped) | 211 (49 skipped) | | | the same |
| Redis | 1,771/1,771 on a rerun; the first run failed "SHUTDOWN NOSAVE can kill a timedout script anyway" once (a shutdown race at load average 30; the same test passed in the run's other scripting flavor) | 1,771/1,771 | | | the same |

## Part 4: CI timings and the test suite

The Linux and Windows test steps of the last runs of `main`, from the step
timings and cargo's `Finished` and `test result` lines (minutes; tests are
the unit and integration binaries' counts):

| Run | `main` at | Linux test step | Linux build | Linux unit / integration tests | Windows test step | Windows build | Windows unit / integration tests |
| --- | --- | ---: | ---: | --- | ---: | ---: | --- |
| 50596221810 | `a3982f96b` (baseline) | 14.4 | 6.5 | 3,478 in 1.4 / 1,402 in 6.3 | 20.2 | 10.8 | 3,469 in 4.2 / 1,303 in 5.1 |
| 50624177546 | `963522f88` (#560) | 18.6 | 7.5 | 3,478 in 2.0 / 1,402 in 9.0 | 21.7 | 11.9 | 3,469 in 4.7 / 1,303 in 5.0 |
| 50630126307 | `7e0f34147` (#558) | 18.9 | 8.5 | 3,484 in 2.1 / 1,407 in 8.3 | 16.4 | 8.9 | 3,475 in 3.5 / 1,308 in 3.9 |
| 50630207560 | `2da654f19` (#559) | 19.9 | 8.6 | 3,485 in 2.1 / 1,407 in 9.1 | 21.5 | 12.3 | 3,476 in 4.4 / 1,308 in 4.8 |
| 51148150872 | `17cae5eeb` (#557) | 18.7 | 7.4 | 3,486 in 2.1 / 1,432 in 9.1 | 21.4 | 11.8 | 3,477 in 4.5 / 1,333 in 5.0 |
| 51240164891 | `20cd3ac3a` (#561) | 15.6 | 7.1 | 3,486 in 1.5 / 1,438 in 6.9 | 21.6 | 11.8 | 3,477 in 4.3 / 1,339 in 5.4 |
| 51357667283 | `0fd4abed3` (#562) | 18.9 | 7.5 | 3,500 in 2.0 / 1,451 in 9.3 | 22.9 | 12.8 | 3,491 in 4.6 / 1,352 in 5.4 |
| 51501786792 | `29d2456b3` (#564) | 20.6 | 8.2 | 3,502 in 2.3 / 1,454 in 10.0 | 23.8 | 13.3 | 3,493 in 4.7 / 1,355 in 5.7 |

Over the last five runs of `main` the Linux test step took 15.6 to 20.6
minutes (14.4 to 19.9 on 2026-12-20's five), and the Windows step 21.4 to
23.8. The suite grew by 24 unit and 52 integration tests; the integration
binary's time grew from 6.3-9.0 to 6.9-10.0 minutes, about in proportion,
and the builds by about one minute. Runner speed varies by about a
quarter between runs of the same commit (the 18 to 19 December record),
so these figures bound a trend rather than measure it.

## Fixes

### F1: immediates in code a constant condition leaves out

An out-of-range intrinsic immediate was an error wherever it appeared, under
both identities. Clang 23 and GCC 14 accept it in code that does not run,
each by its own rule, and refuse it in code that runs:

- Clang's range check (`-Wargument-outside-range`) is a
  `DiagRuntimeBehavior` warning: it waits for Clang's control-flow graph
  and is given only where the graph reaches the code. bcc now queues it in
  the same reachability walk (`warn_if_reachable`, anchored at the header's
  own `sizeof`, which the walk visits), so `0 && E`, `1 ? 0 : E`, `if (0)`
  and code after `return` pass. A `__builtin_constant_p` operand and the
  operands of `_Generic` and `__builtin_choose_expr`, which Clang's graph
  does not hold, still report it, as Clang does; so do the scale and
  rounding-operand errors, which are hard errors in Clang.
- GCC checks an immediate when it expands the builtin, after its fold has
  dropped code that cannot run, and what that fold knows depends on the
  level. Measured on a matrix of 23 kinds of condition (an integer
  literal, an enumeration constant, a macro, a `sizeof` comparison, a cast
  of a floating constant, a floating constant, address comparisons with
  null and between objects, `__builtin_constant_p`, C23 `constexpr`, a
  `const` local, a `static const` object, five string-literal reads, five
  compound-literal reads and a statement expression) in eleven forms
  (`if`, `?:`, `&&`, `||`, `while`, `for`, `switch`, and code after
  `return`, `goto` and `__builtin_abort ()`) at `-O0`, at `-O2` and at
  `-O2` under `#pragma GCC optimize ("O0")`, with GCC 13.3 (GCC 14.2 for
  `constexpr`): an integer constant expression drops the code at every
  level, but GCC reads an object, a string literal's element or a
  compound literal only when it optimizes, so such a condition keeps the
  code it guards at `-O0` (an error) and drops it from `-O1`.
  bcc's emission model folds as Clang's code generation does, reading
  objects at every level, so under the GCC identity that fold now decides
  only in a function GCC optimizes (by the command line, or its own
  `optimize` attribute or pragma). Otherwise the check waits for the end
  of the function, where the reachability walk runs again by GCC's rule:
  a condition or `switch` value is decided only when it is an integer
  constant expression (C99 §6.6p6), and, in an optimized function, does
  not ask `__builtin_constant_p`, which GCC answers late then. Each arm
  is judged by its own controlling conditions; code after a jump or a
  call that does not return is dropped until a label the walk reaches,
  and a constant loop's body and a constant `switch`'s unselected cases
  are dropped as GCC drops them. What no level expands is skipped at
  once: the operand an integer constant `&&` or `||` skips,
  `__builtin_choose_expr`'s unselected operand and a
  `__builtin_constant_p` operand. bcc still refuses some code GCC drops
  (O3), never the reverse. `gcc_checks_immediates_in_the_code_its_fold_keeps`
  commits the matrix: GCC's verdict and bcc's in every cell, at the three
  levels. The reviewer's matrices of 58 conditions in 18 forms at nine
  levels (`-O0`, `-O1`, `-O2`, `-Os`, `-Og`, and `optimize` attributes and
  pragmas each way) hold no cell GCC rejects and bcc accepts, and none
  that bcc rejects and `main` accepted.

Over the 36 programs `regression_sweep.py immediates-corpus` writes (three
intrinsics, a range immediate, a wide range immediate and a gather scale,
each in twelve contexts), compiled at `-mavx512f -O0 -c` by each identity
against Clang 23.1.5 and GCC 13.3 (`regression_sweep.py immediates`, 72
comparisons): on `main` 34 differ, 10 under the Clang identity (`extract`
and `shuffle` after `return`, `0 && E`, `1 ? 0 : E`, `if (0)` and
`while (0)`; a gather scale is a hard error in Clang too) and 24 under the
GCC identity (each intrinsic in those five contexts and in
`__builtin_choose_expr`, `__builtin_constant_p` and an unselected
`_Generic` association). With the fix, 3 differ, all under the GCC
identity and all refusals of what GCC accepts: each intrinsic in an
unselected `_Generic` association (O3); every Clang-identity cell agrees.
`immediates_are_checked_as_each_compiler_checks_them` gains 20 cases.

The reachability walk that queues Clang's check does not visit a type
name, so where an immediate stands in the bound of a variable-length
array in a cast, `va_arg` or compound literal type, Clang 23 gives no
error and evaluates the bound, and so it does under `sizeof` and `typeof`
of such a type. bcc compiles such a program only where its header uses
the out-of-range value as Clang's instruction does: the generator lists
those immediates (`EXACT_OUT_OF_RANGE` in
`scripts/generate_avx512_headers.py`, which gives their check the code
plus 200), and every other immediate, a new one included, keeps its range
error wherever bcc's code might run (`Held::Required`; for `sizeof` and
`typeof`, whenever the operand is evaluated). `_mm512_getmant_ps`'s
interval is not listed: Clang encodes `(sign << 2) | interval` as the
instruction's immediate, so interval bits above the two the instruction
reads spill into the sign control (`vgetmantps $0x14` for interval 20
turns `-2.75` into `1.375`), while bcc's header passes interval and sign
apart and gave `-1.375`; it is refused again, as on `main`, and now under
`sizeof` and `typeof` too, which `main` accepted. Over 382 cases in each
of six positions (the reviewer's harness), the 1,288 that bcc accepts give
Clang 23's results on 200 inputs on all eight of bcc's configurations
(LLVM at `-O0` and `-O2`, `--opt=bcc`, native at `-O0` and `-O2`, direct
objects, and assembly through `as`). The code differs, not what it
computes: for `_mm512_shuffle_epi32`, Clang's objects shuffle with
`vpshufd $236` (only the 64-bit element `[0]` matters), bcc's LLVM `-O2`
object reads its two lanes with `vmovd` and `vpextrd $3`, and bcc's other
objects copy the lanes one by one, by the mask the immediate's low eight
bits give, as Clang's IR does. Every other position checked against
Clang 23 (a compound literal's elements and VLA type, an evaluated
`sizeof` or `typeof` operand of variably modified type, a `_Generic`
association and its type, a statement expression, an array designator,
a block-scope VLA and its typedef, a parameter's VLA bound,
`_Static_assert`) reports where Clang reports.

## Observations

### O1: a 256-bit vector in an `x` operand of inline assembly

```c
#include <immintrin.h>
__attribute__((target("avx2"))) __m256i f(__m256i a) { __asm__("" : "+x"(a)); return a; }
```

GCC and Clang take it (YMM register); bcc refuses it under both identities
("invalid type in asm operand for its constraint"), with or without
`-mavx2`, on the baseline too: the `x` and `v` constraints hold 16 bytes at
most (`sse_quadword`). libdeflate's AVX2 Adler-32 (`adler32_template.h:462`)
uses it only when `__GNUC__` is defined without `__clang__`, so its build
fails under the GCC personality alone. Taking 32- and 64-byte vectors needs
YMM and ZMM register operands in lowering's inline assembly and in both
back ends.

### O2: SLEEF's `mveclibtest` needs GCC's auto-vectorization

SLEEF enables `mveclibtest-{sse2,avx,avx2,avx512f}` only for GCC. Each
compiles `sin` in a loop at `-O3` with `-ffast-math` and checks that the
compiler replaced it with calls to the vector library (`libmvec`'s ABI,
which SLEEF's `gnuabi` library provides). bcc does not vectorize loops, so
the four tests fail under the GCC personality on both arms; the rest of
SLEEF's tests pass. Not a correctness defect.

### O3: immediates bcc refuses where a reference compiler takes them

After F1, bcc's GCC identity still refuses an out-of-range immediate in
these places, where GCC 13.3 and 14.2 drop the code before they expand the
builtin and accept the program at `-O0` and `-O2` (each refused on the
baseline and `main` too, with `-mavx512f -c`):

```c
#include <immintrin.h>
int g, h;
/* an unselected _Generic association */
int f1(__m512i a) { return _Generic(0, int: 0, default: _mm512_cmp_epi32_mask(a, a, 8)); }
/* an always_inline function called only from code GCC drops */
static inline __attribute__((always_inline)) int f2(__m512i a) { return _mm512_cmp_epi32_mask(a, a, 8); }
int f3(__m512i a) { return 0 && f2(a); }
/* conditions GCC folds that are no integer constant expression */
int f4(__m512i a) { if (&g == &h) return _mm512_cmp_epi32_mask(a, a, 8); return 0; }
int f5(__m512i a) { if (0.0) return _mm512_cmp_epi32_mask(a, a, 8); return 0; }
```

Each is a refusal where GCC compiles, never an acceptance where GCC
refuses. The `_Generic` association is checked before bcc knows which
association is selected, so every association counts as expanded (the
selected one must); an `always_inline` body is checked where it is
defined, before its callers are known; and without optimization bcc
decides only integer constant expression conditions, while GCC also folds
an address comparison, a comparison of an object's address with null and
a floating constant (and, when it optimizes, what code generation's fold
does not decide, such as a constant loop's body under `-O2` with a
`const` condition).

Under the Clang identity, of the reviewer's 382 out-of-range cases in
each type-name position, all of which Clang 23 compiles, bcc refuses
190, each refused on `main` too (in the cast, `va_arg` and compound
literal positions; under `sizeof` and `typeof` four of them, getmant's
interval, are new, F1): 166 range errors, from 128- and 256-bit
intrinsics whose immediates bcc checks with their builtins and from the
AVX-512 immediates not shown to compute as Clang's instruction, and 24
"invalid vector operation" errors that follow from intrinsics missing
from bcc's headers: `_mm512_shufflehi_epi16`, `_mm512_reduce_ps`,
`_mm512_range_ps` and `_mm512_dbsad_epu8`.

### O4: the workspace cleaner and queued builds

`scripts-local/prune-workspace.py` (outside the repository) removed this
sweep's target directory at 05:20 while a build waited for the build lock,
and the build then failed to write its dependency files. `cargo-locked.sh`
protects a target directory only once its build holds the lock. Rebuilding
cost one cold build; nothing measured was affected.

## Reproduce

The surveys and comparisons run through `scripts/regression_sweep.py`
(`--help` on each subcommand), which takes the binary, corpus, identity
and arms as arguments; `scripts/test_regression_sweep.py` tests its
command lines and result parsing. With `d` a scratch directory holding the
two binaries, GCC 15.2.0's source tree in `$d/corpus`, and each binary's
own `scripts/` (`git archive <commit> scripts | tar -x -C $d/<name>`):

```sh
s="python3 scripts/regression_sweep.py"
for who in base main; do
  b=$d/bin/bcc-$who
  for id in clang gcc; do
    $s survey --survey torture --bcc $b --corpus $d/corpus --identity $id \
      --scripts $d/$who/scripts --output $d/top-$id-$who --memory-max 6G
    $s survey --survey torture --bcc $b --corpus $d/corpus --identity $id \
      --implemented-options --scripts $d/$who/scripts --output $d/top-$id-impl-$who
    $s survey --survey torture --bcc $b --corpus $d/corpus --identity $id --arms W0,W1 \
      --implemented-options --scripts $d/$who/scripts --output $d/wtop-$id-$who
  done
  $s survey --survey dg --bcc $b --corpus $d/corpus --identity gcc --arms A0,B0 \
    --scripts $d/$who/scripts --output $d/dg-noflags-$who
  $s survey --survey dg --bcc $b --corpus $d/corpus --identity gcc --arms A0,B0,A1,B1 \
    --all-flags --scripts $d/$who/scripts --output $d/dg-all-$who
  $s survey --survey dg --bcc $b --corpus $d/corpus --identity gcc --arms A0,B0,A1,B1 \
    --all-flags --implemented-options --scripts $d/$who/scripts --output $d/dg-impl-$who
done
$s survey ... --jobs 1 --match memclr.c --match memcpy-a1.c   # timeouts, alone
$s compare $d/top-clang-base $d/top-clang-main                  # and each other pair
python3 scripts/diagnostic_parity.py run --bcc $b --identity clang --reference clang ...
$s diagnostics-compare $d/dp-base $d/dp-main                    # unit by unit
$s immediates-corpus $d/imm
$s immediates --bcc $b --identity clang --reference clang --corpus $d/imm
$s immediates --bcc $b --identity gcc --reference gcc --corpus $d/imm
python3 scripts/real_world_builds.py run --cc $b --project xxhash --arm bcc ...
$s builds-summary $d/rw-main
$s ci-timings 50596221810 51501786792 ...                       # needs gh
```

Each survey ran in its own scope (`MemoryMax=6G`, `MemorySwapMax=0`) with
three workers and a 60-second deadline; the `dfp` harness is
`build/scratch.decfloat/run_dfp.py`, outside the repository. The
multiversioning, x86 intrinsic and malformed-input runs are those
scripts' own commands with `--count 200 --seed 1`, `audit` for each
identity, and `--seed 1 --count 2000`.
