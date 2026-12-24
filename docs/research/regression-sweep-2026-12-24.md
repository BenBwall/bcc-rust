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
`sizeof`/`typeof` by operand type). The sweep reran every survey with a
recorded baseline on the combined `main` (`29d2456b3`, #564's merge) beside
the baseline's binary, the differential generators, the real-world
diagnostics and builds, and the CI timings.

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
- GCC checks an immediate when it expands the builtin, after it has folded
  away dead code. Under the GCC identity the checks now skip code after a
  jump or a constant condition (`if (0)`, after `return`), an operand a
  constant `&&`, `||` or `?:` skips, `__builtin_choose_expr`'s unselected
  operand and a `__builtin_constant_p` operand.

Over 36 programs (three intrinsics, a range immediate, a wide range immediate
and a gather scale, in twelve contexts each, `build/scratch.sweep1224/imm2/`)
against Clang 23.1.5 and GCC 13.3: before, 24 cells differed; after, every
Clang-identity cell agrees and six GCC-identity cells still differ (O3).
`immediates_are_checked_as_each_compiler_checks_them` gains twelve cases.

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

### O3: immediates GCC drops that bcc's GCC identity still checks

After F1, two forms remain under the GCC identity, both refused on the
baseline too: an unselected `_Generic` association (bcc does not know which
association is selected when it checks, so every association counts as
expanded, and the selected one must be) and the body of `while (0)`, which
GCC removes before expansion and bcc's emission model, Clang's, keeps.

### O4: the workspace cleaner and queued builds

`scripts-local/prune-workspace.py` (outside the repository) removed this
sweep's target directory at 05:20 while a build waited for the build lock,
and the build then failed to write its dependency files. `cargo-locked.sh`
protects a target directory only once its build holds the lock. Rebuilding
cost one cold build; nothing measured was affected.

## Reproduce

```sh
d=build/scratch.sweep1224
git archive a3982f96b scripts | tar -x -C $d/basescripts
git archive 29d2456b3 scripts | tar -x -C $d/mainscripts
BIN=$d/bin/bcc-base-a3982f96b SFX=-base SCR=$d/basescripts STAGES="top dg dfp wtop" bash $d/runs.sh
BIN=$d/bin/bcc-main-29d2456b3 SFX=-main SCR=$d/mainscripts STAGES="top dg dfp wtop" bash $d/runs.sh
bash $d/reruns.sh; bash $d/wreruns.sh            # the timeouts, alone
python3 $d/tools/compare.py $d/execute-top-base $d/execute-top-main   # and each other pair
bash $d/dp.sh $d/bin/bcc-base-a3982f96b base; bash $d/dp.sh $d/bin/bcc-main-29d2456b3 main
python3 $d/tools/dpcmp.py                         # real-world diagnostics, unit by unit
bash $d/diffs.sh                                  # multiversion, x86 intrinsics, malformed input
bash $d/rw.sh                                     # real-world builds
python3 $d/ci/ci.py RUN...                        # CI step timings
```

`runs.sh` runs each survey in its own scope (`MemoryMax=6G`,
`MemorySwapMax=0`) with three workers and a 60-second deadline, the corpus
being GCC 15.2.0's testsuite (`build/scratch.M0ECQg/dg/gcc-15.2.0`, copied
to `$d/corpus`) and the `dfp` harness `build/scratch.decfloat/run_dfp.py`.
The `gcc.dg` runs use the GCC identity, as before.
