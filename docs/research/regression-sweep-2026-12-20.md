Research date: 2026-12-20.

# Regression sweep after #542 and #544 to #556

Thirteen pull requests merged after the [2026-12-18 sweep](regression-sweep-2026-12-18.md)
(#545, whose merge `9eacc239a` this record calls the baseline): #542
(diagnostics in reading order across phases), #544 (intrinsics follow-ups:
the interpreter answers processor queries and has `posix_memalign`), #546
(`target_clones`, the `optimize` attribute and `#pragma GCC optimize`,
`-mcx16`), #547 (attribute-scanning caches, semantic-analysis arenas, the
native allocation checker, the interpreter's memory as separate byte, tag
and provenance arrays), #548 (diagnostic parity: implicit declarations
reported once, `#import`, `-Wcast-qual`, `-Wstrict-prototypes`,
`-Wmissing-prototypes`, `-Wstring-plus-int`), #549 (real-world campaign 2:
numbered `asm` clobbers, cast-pointer alignment, `#pragma weak NAME`, `-pie`
combinations, `__has_warning`, `<cet.h>`, `-o /dev/null` for objects), #550
(the WebAssembly W0/W1 arms, `-mtail-call`, the inliner's `musttail`), #551
(per-function native scratch registers, the driver option audit,
`-emit-llvm`, `-static-pie`, `-undef`, GCC's rule for declaring its
builtins), #552 (the CI test deadline), #553 (AVX-512 phase 1, refusal of
vector calls between functions of different features, compare-predicate
lowering), #554 (the test profile at `opt-level` 1, an interpreter rounding
barrier), #555 (`#pragma weak` aliases, `-Wunterminated-string-initialization`,
`__CET__` for `.S`) and #556 (huge pages only past 8 MiB in a region). Each
was reviewed alone. This sweep reran everything with a recorded baseline on
the combined `main` (`a3982f96b`, #555's merge), ran every tracked
differential generator, a real-world sample on both back ends and the cost
measurements, and tested features of different pull requests together.

**Result.** No survey, differential or real-world count moved against its
baseline except where a pull request moved it on purpose, and nothing got
slower or larger. Every difference is explained below by the pull request
that made it:

- `gcc.dg`'s `pr91734` passed and is now refused by name in every arm:
  #546 refuses `optimize("Ofast")`, as `language-standards.md` documents for
  the `fast-math` family. The same rule turns `sinatan-1` from a wrong
  result into a refusal.
- Several failing tests now report a different first error: #542's reading
  order puts the earlier source position first (`pr51447`, `pr80692` in
  torture; the eight `torture/float128x-*` in `gcc.dg`). Their class did not
  change.
- Two interpreter results improved: the intrinsics audit's `cpuid` family
  (0 → 5 on I0) and `_mm_malloc` (error → pass), both from #544.
- libsodium's native-back-end build now fails, by name, on a 64-byte
  vector in a ZMM register. #553 records this itself: libsodium's configure
  now finds AVX-512 and compiles its Argon2 AVX512F file, and the native back
  end has no ZMM convention until phase 2 (open as #559). musl's native
  build now passes (#551's scratch registers). Mbed TLS passes 130/130 on
  the LLVM arm and 129/130 on the native one, the persistent-key race the
  2026-12-18 campaign recorded on every arm, Clang's included.
- Diagnostic parity: three records more match their reference: two under
  Clang's identity from #555's new warning, and one fixture program under
  GCC's, which now declares GCC's builtins as GCC does (#551). None
  matches less (one sample record differs in another way, O3).

The sweep found no defect that any of these pull requests introduced. It
fixed one tooling defect and records three observations:

- **F1** (in `scripts/rounding_differential.py` since it was written,
  #523): its Clang references ran `clang` from `PATH`, which on this host is
  Clang 18, not the pinned Clang 23.1.5. The script now takes `--clang`,
  defaulting to the pinned `target/llvm/bin/clang` when built. Both
  2026-12-18 and the first run here used Clang 18; the rerun with Clang 23
  is below.
- **O1** (#555): `-Wunterminated-string-initialization` is silenced for a
  whole structure when any one member is declared `nonstring`. #555
  documents this approximation; Clang silences only that member. A
  reproducer and an estimate are below.
- **O2** (older than all of these): the Clang personality takes twelve
  GCC `-f` spellings that Clang 23 rejects as unknown (`-fsso-struct=`,
  `-fstrict-flex-arrays`, `-fstack-protector-explicit`,
  `-fno-instrument-functions` and others). It does so because it takes
  every option bcc's own command line knows, which a test pins
  (`-ffloatn-types`), so this is a design question rather than a bug.
- **O3** (#546): `optimize("Ofast")` and `#pragma GCC optimize
  "-fno-math-errno"` are refused, although ignoring them would be sound: the
  `fast-math` family only permits transformations. Refusing is #546's
  documented choice. It costs one `gcc.dg` pass (`pr91734`) and, on the
  sample, one diagnostic-parity record (`no-math-errno-4`).

**Which Clang the 2026-12-18 comparisons used.** The pinned Clang 23.1.5
(`target/llvm/bin/clang` in the worktree, which is
`toolchains/llvm-23.1.5/bin/clang-23`) everywhere a command named it: the
diagnostic and warning probes, `unwind_differential.py`,
`x86_intrinsics_differential.py`, the extension pragma matrices and the
real-world references. `clang` on `PATH` is Clang 18.1, and two
comparisons used it. `layout_fuzz.py`'s Linux arm runs `clang` through the
`wsl.exe` stand-in, so its "pinned Clang" was Clang 18. Here a `clang`
link to the pinned Clang sits first on the stand-in's `PATH`, and the counts
are the same (76, 76 and 14 records where the references disagree).
`rounding_differential.py` also ran Clang 18, as did its first run here
(F1).

Unless a line says otherwise, every number was measured on dev-profile
(`cargo build`) binaries: `main` at `a3982f96b` and the baseline at
`9eacc239a`. The baseline binary's survey counts equal the 2026-12-18
records', so each table compares the two binaries run side by side on
this host, test for test. No pull request merged into `main` during the
sweep (#557, #558 and #559 were still open). Host: Linux 6.8 x86-64, 8
processors shared with other agents' builds (load average 8 to 12), host
GCC 13.3.0, the pinned Clang 23.1.5, GCC 14.2 as a compile-only reference,
Node 26.13.1. Scratch data, scripts and logs are in
`build/scratch.sweep1220/`, and `TMPDIR` pointed into it.

## Part 1: surveys

`build/scratch.sweep1220/runs.sh` is the 2026-12-18 `runs.sh` with the
binary chosen by `BIN`, the scripts by `SCR` (the baseline ran its own
`scripts/`), and the W0/W1 stages added. Each run has its own scope
(`MemoryMax=6G`, `MemorySwapMax=0`), three workers and a 60-second deadline;
work directories are removed by a guarded Python helper. Both binaries ran
the x86 surveys at the same time, so the load was the same for each.

| Survey | Baseline `9eacc239a` | `main` `a3982f96b` | Per-test diff |
| --- | ---: | ---: | --- |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,533 | 1,533 | none in class; 646 failing arms, 12 messages changed (#542) |
| the same, `--implemented-options` | 1,534 | 1,534 | none; 640 failing arms, the same 12 messages |
| Torture top level, GCC identity | 1,615 | 1,615 | none; 138 failing arms, same messages |
| the same, `--implemented-options` | 1,616 | 1,616 | none; 132 failing arms |
| Torture recursive, Clang identity (of 1,890) | 1,601 | 1,601 | none; 1,512 failing arms, the same 12 messages |
| the same, `--implemented-options` | 1,602 | 1,602 | none; 1,506 failing arms, the same 12 messages |
| Torture recursive, GCC identity | 1,683 | 1,683 | none; 1,006 failing arms |
| the same, `--implemented-options` | 1,684 | 1,684 | none; 1,000 failing arms |
| the same, `--x-file-options` | 1,683 | 1,683 | none; 1,004 failing arms |
| `gcc.dg`, no runner flags, A0 / B0 (of 2,117) | 1,988 / 1,990 | 1,987 / 1,989 | `pr91734` P → refused (#546); 256 failing arms, 18 messages changed |
| `gcc.dg`, all three flags, A0 / B0 / A1 / B1 | 2,010 / 2,012 / 2,017 / 2,019 (all four 2,007) | 2,009 / 2,011 / 2,016 / 2,018 (2,006) | the same; 410 failing arms, 36 messages changed |
| `gcc.dg`, all flags and `--implemented-options` | 2,019 / 2,025 / 2,026 / 2,032 (2,016) | 2,018 / 2,024 / 2,025 / 2,031 (2,015) | the same; 366 failing arms, 36 messages changed |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 79/79/80/80/80/80 | 79/79/80/80/80/80 | identical output, line for line |

"Per-test diff" is `tools/compare.py`: per-arm passes, every source whose
arm statuses changed, and the status and message (paths normalized) of
every arm failing in both runs. Every torture and `gcc.dg` run exits 1
because wrong results remain, as before.

The changed messages:

- **Torture, Clang identity: `pr51447` and `pr80692`** in all six arms.
  `pr51447`'s first error is now "register unsuitable for global register
  variables on this target: `ptr`" (line 8) where it was "function
  definition is not allowed here" (a nested function further down).
  `pr80692`'s is now "decimal floating types are not supported on this
  target" (the `_Decimal64` at column 2) where it was "invalid floating
  constant `0.DD`" (column 19 of the same line). Both binaries report the
  same errors; #542 orders them by position, as Clang does. Under the GCC
  identity `pr80692` passes and `pr51447` fails to link on both binaries,
  so nothing there changed.
- **`gcc.dg`: `torture/float128x-*`** (8 tests, every arm): "unknown type
  name `_Float128x`" now comes before "invalid floating constant" (#542).
  **`sinatan-1`**: wrong result → refused (#546, `optimize("Ofast")`).
  **`pr91734`**: pass → refused (#546). It declares ten
  `__attribute__((noipa, optimize ("Ofast")))` functions and checks
  `__builtin_sqrtf` comparisons. bcc had ignored the attribute and computed
  the exact answers the test expects. #546 refuses the whole `fast-math`
  family by name ("an `optimize` attribute option that would change what
  the program means") because bcc has no per-function options (O3).

WebAssembly, `main` only. The baseline binary predates the W arms, so the
baselines are the [WebAssembly triage](wasm-arm-triage-2026-12-19.md)'s
runs of #550's merged tree, test for test:

| Survey | #550 (triage) | `main` `a3982f96b` | Per-test diff |
| --- | ---: | ---: | --- |
| Torture top level, Clang identity, W0 / W1 (both) | 1,572 / 1,568 (1,567) | 1,572 / 1,568 (1,567) | none; 214 failing arms, same messages |
| Torture top level, GCC identity, W0 / W1 (both) | 1,641 / 1,637 (1,636) | 1,641 / 1,637 (1,636) | none; 76 failing arms, same messages |
| the Clang identity with `--implemented-options` | not run | 1,572 / 1,568 (1,567) | new counting; against the plain run, `eeprof-1` wrong result → refused by name (`-finstrument-functions` on WebAssembly) |
| the GCC identity with `--implemented-options` | not run | 1,641 / 1,637 (1,636) | new counting; `eeprof-1` refused by name, as under the Clang identity |
| Torture recursive (of 1,890), Clang identity, W0 / W1 (both) | not run | 1,633 / 1,630 (1,628) | new counting; its 1,677 top-level sources exactly as in the top-level run |
| the same, GCC identity | not run | 1,702 / 1,699 (1,697) | new counting; the same |
| `gcc.dg`, GCC identity, no flags, W0 | 1,800 | 1,800 | none; 317 failing arms, same messages |

## Part 2: differential generators

All on `main` `a3982f96b`, with the pinned Clang wherever a script takes
one:

| Generator | Size | Result | Against |
| --- | --- | --- | --- |
| `gcc_identity_differential.py` | round one, seeds 1-1,000 | no finding: 1,000 programs under the GCC identity, 543 under Clang's, 529 against GCC 13.3 | the same as 2026-12-18 |
| | `--shapes r2`, seeds 1-300 | no finding (300 and 282; 223 against GCC 13.3) | the same |
| | `--shapes r3`, seeds 1-300 | no finding (259 and 300; 118 against GCC 13.3; 45 refused by name by the GCC-identity reference) | the same |
| `tail_call_differential.py` | 500; `--deep` 100; `--family struct-result` 300 | every program passes on A0, A1, B0, B1 and B1 with the stack protector; 702 sibling calls emitted and 798 kept by the native back end; `--deep` -500004 in every arm; struct results: GCC agrees on 300, 262 forwarded | the same |
| `rounding_differential.py` | 60 × 6 (`--access round,pragma,option --extended`, both identities), 432,000 lines; `--types f128,f16` 30 × 4, 144,000 lines | no disagreement among bcc's arms; 484 and 64 lines where bcc agrees with neither reference | the same, with Clang 18, as on 2026-12-18 (F1); with the pinned Clang 23.1.5 the same totals and the same 484 and 64 lines, and Clang's own build of the pragma programs agrees on 65,400 lines instead of 65,268 |
| `unwind_differential.py` | 150 programs | every program passes on all 16 arms; GCC 13.3 and Clang 23 at `-O0` and `-O2` agree with the reference on all 150 | the same |
| `layout_fuzz.py --target linux` | Clang identity 5,000 records; GCC identity 5,000; `--zero-width 0.4` 3,000; `--plain` 3,000 | no failure: 4,924, 4,924, 2,986 and 3,000 match both references; in the rest (76, 76, 14) the references disagree and bcc follows its identity's compiler | the same counts, now against the pinned Clang (2026-12-18 ran Clang 18) |
| `record_layout_sweep` | the integration test's 1,135 programs | passes in `cargo test` against the committed `record_layout_sweep.expected` | the fixture |
| `x86_intrinsics_differential.py audit` | every family, both identities | Clang identity: the [audit](x86-intrinsics-audit-2026-12-17.md)'s after tables family for family. The 24 AVX-512 families are #553's table exactly (avx512f 896 with 494 missing and 18 unprobed; DQ still missing). The 1,129 earlier intrinsics pass 1,074 on I0 where the audit had 1,068, because `cpuid` (5) and `_mm_malloc` (1) now run in the interpreter (#544). GCC identity: the audit's differences (`bmi`, `bmi2`, `lzcnt`, `movbe`, one `sse4.1` immediate, the AVX512VL VNNI operand types), nothing more. No wrong result | the audit and #553's record |
| `multiversion_differential.py` | 200 programs | every arm (16) passes on all 200; every oracle (GCC and Clang at `-O0`, `-O2`) and symbol-table check agrees; the four interlinking checks agree on 177 (the other 23 have only `static` functions, which the check skips) | new with #546 |
| `malformed_input_sweep.py` | seeds 1-8,000 (corpus regenerated) | 8,000 inputs, 8,000 and 7,705 semantic runs under the Clang and GCC identities, every lowering mode and back end for the 884 and 1,028 accepted inputs; no signal, panic, internal error, verifier failure or LLVM error. 21 memory findings and 4 timeouts, all in recorded classes (below) | 2026-12-18: 20 and 32 |
| `generate_extension_pragma_matrix.py` | `--main --check`; `--membership --check` | the four matrices up to date; every membership line `ok` | the committed fixtures |

`diagnostic_parity.py` over the real-world set (zlib, Lua, cJSON, LZ4,
bzip2, libyaml, BearSSL, SQLite; `-Wall -Wextra`, and the strict set with
`-pedantic` and eleven more warnings), the repository's fixtures and
programs, and the testsuite slice (the 1,076 `gcc.dg` sources of the
2026-12-18 record's every-tenth sample, `-std=gnu17 -Wall -Wextra`), under
both identities against the pinned Clang and GCC 14.2. The baseline is
#548's final branch run (`build/scratch.diagparity`), the runs the
[diagnostic-parity record](diagnostic-parity-2026-12-18.md) reports.
Counts are records whose diagnostics (line, severity, group) and status
equal the reference's (`tools/dpcmp.py`):

| Corpus | Clang identity, #548 → `main` | GCC identity, #548 → `main` | Records whose bcc output changed |
| --- | ---: | ---: | --- |
| real world, `-Wall -Wextra` (351 per identity) | 351 → 351 | 350 → 350 | none |
| real world, strict set (351 per identity) | 26 → 26 | 24 → 24 | none |
| fixtures (710 shared) | 519 → 519 | | none |
| programs (192 shared) | 124 → 125 | 121 → 122 | Clang: `array_compound_literals.c` gains #555's warning, as Clang. GCC: `x86_wide_immediates.c` reports the two builtins its target lacks as implicit declarations, as GCC (#551, which declares GCC's builtins by GCC's rule); `x86_lent_inline.c`'s `roundps` error points to a later line of the header, which #551 edited (`smmintrin.h:49` → `:64`); the same errors otherwise |
| testsuite slice (1,076) | 841 → 842 | 849 → 849 | Clang: `init-bad-3`, `warn-sprintf-no-nul` and `Wcxx-compat-24` gain #555's warnings; the first two now match, the third misses one (O1). GCC: `no-math-errno-4` adds #546's refusal of `#pragma GCC optimize "-fno-math-errno"` (O3) |

No reference output changed between the runs. The new warnings meet the
error limit and the reading order as Clang's and GCC's do (Part 5).

The malformed-input corpus was rebuilt from the same `gcc.dg` tree and the
repository's fixtures, which have grown since 2026-12-17, so the accepted
counts (884 and 1,028 against 886 and 1,036) describe different inputs.
The findings by seed:

| Seeds | Finding | Class |
| --- | --- | --- |
| 1865, 6262, 6362, 7650, 3392, 6343, 6951, 2700, 3836, 6179, both identities | memory, 1,005 to 1,054 MB | the recursive descent's frames at the 2^18 nesting limit, the same ten seeds as on 2026-12-17 and 2026-12-18 |
| 7165 | memory in `--tokens` (a file that includes itself) | the self-inclusion class. Alone on each binary: `--tokens` 8.8 s and 1,126 MB on the baseline, 8.4 s and 1,154 MB on `main`; `-fsyntax-only` 5.8 s and 354 MB, 5.6 s and 355 MB |
| 2605 | `nesting:array-default` over 10 s, both identities | quadratic in GCC and Clang too (#534's record) |
| 4351 | `--tokens` over 10 s, GCC identity | the 2.9 MB nesting listing, 10 to 12 s alone on either binary (2026-12-18) |

## Part 3: real-world builds

`scripts/real_world_builds.py`, Clang personality, LLVM and native arms.
The references are the pinned Clang 23.1.5: rerun here for the first
campaign's projects, and the second campaign's runs (also Clang 23.1.5)
for the others.

| Project | LLVM arm | native arm | Configure differences | Recorded |
| --- | --- | --- | --- | --- |
| zlib | 3/3 | 3/3 | 0 | the same |
| Lua | 1/1 (official suite) | 1/1 | 0 | the same |
| libyaml | 2/2 | 2/2 | 1 (`lt_cv_path_LD`) | the same |
| xz | 19/19 | 19/19 | 1 (`lt_cv_path_LD`) | the same |
| sed | 211/211 (49 skipped) | 211/211 (49 skipped) | 1 (`am_cv_filesystem_timestamp_resolution`, 0.1 against Clang's 0.2: automake's probe times the file system) | the same |
| SQLite | smoke output equal | smoke output equal | 1 (`lt_cv_path_LD`) | the same |
| BearSSL | 24/24, 53/53 | 24/24, 53/53 | 0 | the same |
| zstd | every test target passes | every test target passes | 0 | the same |
| libsodium | 80/80 | **build failure**: `a 64-byte vector in a ZMM register, as a function with AVX512F passes it (in @muladd)` | none but the compiler's paths and `lt_cv_path_LD` (`HAVE_CET_H` now as Clang's, #549) | native: pass before #553. #553's record lists this failure; #559 (open) gives the native back end ZMM registers |
| Mbed TLS | 130/130 | 129/130: `psa_crypto`'s persistent keys, `PSA_ERROR_ALREADY_EXISTS` (-139) | 0 | 129/130 on every arm, Clang's included: the persistent-key race under `ctest -j3` the campaign recorded |
| Redis | 1,771/1,771 | 1,771/1,771 | none but the compiler's paths | the same |
| libuv | 429/440 (11 fail) | 429/440 | 0 | the same as Clang's |
| musl | 13/13, output equal | **13/13** | 0 | native: build failure before #551's scratch registers (`%r10`/`%r11` operands in its system calls) |
| libdeflate | 8/8 in all four configurations | 8/8 in all four | 0 | the same (after #553) |
| xxHash | pass, dispatch `SSE2, AVX2, AVX512F` | the same | 0 | as #553 recorded |

The `report` command counts 90 and 99 configure differences for libsodium
and Redis because the second campaign's reference files predate the
`confdefs:` keys the script now records. Over the keys both files have,
only the wrapper paths and `lt_cv_path_LD` differ.

## Part 4: cost

Interleaved runs of `startup-cost-data/bench.py` (median user plus system
time and peak resident set from `wait4`), pinned to one processor, in one
scope, with a byte-identical copy of the baseline as the A/A control. Five
rounds for the audit inputs, fifteen for the small ones; milliseconds and
MiB:

| Input and mode | Baseline | `main` | A/A | `main` / baseline | peak MiB, baseline / `main` |
| --- | ---: | ---: | ---: | ---: | --- |
| `nest16.c -fsyntax-only` | 1,175 | 1,102 | 1,227 | -6% | 289 / 275 |
| `array1m.c -fsyntax-only` | 10,641 | 10,531 | 11,084 | -1% | 1,170 / 1,139 |
| `funcs50k.c -fsyntax-only` | 11,796 | 11,694 | 11,490 | -1% | 875 / 852 |
| `onefunc100k.c -fsyntax-only` | 9,236 | 9,199 | 9,273 | 0% | 775 / 771 |
| `sqlite3.c -fsyntax-only` | 4,421 | 4,022 | 4,517 | -9% | 356 / 343 |
| `sqlite3.c -c` (LLVM) | 6,730 | 6,409 | 6,871 | -5% | 409 / 407 |
| `sqlite3.c -S`, native | 8,975 | 8,830 | 9,118 | -2% | 356 / 346 |
| `sqlite3.c -S`, native, `--opt=bcc` | 15,940 | 15,473 | 15,668 | -3% | 608 / 603 |
| `quickjs.c -fsyntax-only` | 2,584 | 2,405 | 2,618 | -7% | 241 / 227 |
| `quickjs.c -c` (LLVM) | 5,318 | 5,130 | 5,442 | -4% | 403 / 394 |
| `quickjs.c -S`, native, `--opt=bcc` | 11,068 | 10,579 | 11,264 | -4% | 472 / 467 |
| empty file, `-fsyntax-only` | 7.4 | 6.1 | 7.7 | -18% | 29 / 24 |
| empty file, `-c` | 9.9 | 7.3 | 9.4 | -26% | 38 / 31 |
| empty file, `-c`, native | 15.4 | 11.8 | 15.3 | -24% | 31 / 27 |
| ten-line function, `-fsyntax-only` | 9.6 | 7.2 | 9.7 | -25% | 38 / 28 |
| ten-line function, `-c` | 12.9 | 10.0 | 13.1 | -23% | 54 / 41 |
| ten-line function, `-c`, native | 23.5 | 14.7 | 21.4 | -37% | 33 / 30 |
| `<stdio.h>` probe, `-fsyntax-only` | 76.1 | 72.0 | 75.5 | -5% | 40 / 29 |
| `<stdio.h>` probe, `-c` | 80.1 | 74.9 | 81.2 | -6% | 56 / 42 |
| `<stdio.h>` probe, `-c`, native | 101.4 | 80.2 | 89.5 | -21% | 38 / 30 |

On every input `main` is as fast as the baseline or faster, and its peak
is equal or lower. The audit inputs gain mostly system time (`sqlite3.c
-fsyntax-only` 0.66 → 0.36 s), which is #556 leaving small regions on
ordinary pages; small compilations gain 1 to 9 ms (the start-up record
measured 1.0 to 3.7 ms on its inputs; the probe through the native back end gains more, 21 ms, against
a baseline whose quartiles spread over 30 ms). The A/A control differs from
the baseline by -12% to +4% (the probe's native run, again) and by at most
5% elsewhere, so the audit inputs' -6% to -9% (`nest16.c`, `sqlite3.c`,
`quickjs.c` without code generation) are just outside the noise and the
rest within it. `main`'s peaks agree with the start-up record's branch
within 5 MiB (SQLite 345 there against 343 here, 50,000 functions 857
against 852, the 2^16 nesting 273 against 275, the ten-line `-c` 40.8
against 41).
(The baseline cannot write a native object to `-o /dev/null`, "cannot
build `/dev/null`: Permission denied", which #549 fixed. The native small
inputs were therefore measured with a file as output.) Exact instruction
counts were not repeated: the `icount` tracer single-steps the dev binary,
and on this shared host it had not finished `lapi.c` after 15 minutes.

Huge pages (#556) beside the parser-stack release and the large blocks
(#541), from `strace` of `madvise` (regions advised / huge pages committed
in them, `-fsyntax-only`): `nest16.c` 39/171 → 11/85, `array1m.c` 62/825
→ 38/706, `funcs50k.c` 131/800 → 37/561, `onefunc100k.c` 69/779 → 34/662,
`sqlite3.c` 171/412 → 18/183, the ten-line function 13/13 → 0/0. The
regions that grow past 8 MiB (the large-block tables of `array1m.c`, the
parser's stack on `nest16.c`) are still advised, every compilation gives
the same output, and no peak grew.

## Part 5: features of different pull requests together

All on `main` `a3982f96b`, against Clang 23.1.5 and GCC 14.2 (13.3 where
a program runs):

| Combination | Probe | Result |
| --- | --- | --- |
| #548's warnings × #537's error limit × #542's order, Clang identity | 6 × 8 functions (`-Wstrict-prototypes`, `-Wmissing-prototypes`, `-Wcast-qual`, `-Wstring-plus-int`, `-Wunterminated-string-initialization`, implicit declarations), plain, `-Werror`, `-ferror-limit=0` | the same 72 warnings as Clang, in Clang's order; with `-Werror` 19 errors and `fatal error: too many errors emitted`, as Clang |
| the same under GCC's personality | plain, `-Werror`, `-Werror -fmax-errors=5`, `-fmax-errors=3`, `-Werror=cast-qual -fmax-errors=10`, `-Wfatal-errors -Werror`, `-pedantic-errors` | each identical to GCC 14.2's diagnostics, order and status (56, 57, 6, 22, 36, 3 and 56 lines). `-Wstring-plus-int` (Clang's) gives no warning under the GCC identity, as GCC has none, and bcc's own command line takes the option without the unknown-option warning it gives other Clang-only options; the GCC personality rejects it as GCC does |
| `target_clones` (#546) × `#pragma weak` aliases (#555) | an alias to a cloned function | Clang identity rejects it as Clang 23 does ("alias must point to a defined variable or function"); GCC identity accepts and runs as GCC |
| `target_clones` × `-finstrument-functions`, `-fsplit-stack`, `-static-pie`, `-fstack-protector-all`, `asm` pinned to `%r10`/`%r11` (#551) | per-arm outputs and hook counts | all four compiled arms equal Clang and GCC under both identities (10 hook events) |
| `target_clones` × AVX-512 (#553), and #553's mixed-feature refusal on real SIMD shapes | a dispatcher with AVX2 and AVX512F kernels, function pointers and a cloned dot product; AVX512F+BW callers of AVX512F and AVX2 callees; default → AVX2 `__m256`; generic 32- and 64-byte vectors in clones; a generic `static inline` helper on `__m256i` inside an AVX2 kernel | everything both compilers accept and run correctly compiles and runs correctly on every arm, under both identities. The native back end refuses the 64-byte ZMM passes by name (phase 2). Default → AVX2 `__m256`: Clang rejects it and GCC warns (`-Wpsabi`) and prints a wrong value; bcc refuses under both identities. The generic helper: Clang rejects it and GCC's `-O0` prints a wrong sum; bcc's Clang identity refuses, its GCC identity gives the right sum on all four arms. Generic vectors in clones: bcc 2896 on every arm, GCC `-O2` 2896, GCC `-O0` and Clang `-O0` wrong |
| cast-pointer alignment (#549) × AVX-512 unaligned intrinsics × packed structures | `_mm512_loadu`/`storeu` through casts of packed members and odd offsets | all arms equal Clang and GCC |
| interpreter memory (#547) × `posix_memalign`, `realloc`, `memcpy` provenance (#544) | pointers kept across `realloc` and copied with `memcpy`, aligned blocks | I0 and I1 equal the compiled arms, Clang and GCC |
| huge pages (#556) × parser-stack release × large blocks (#541) | the memory audit's inputs | Part 4: same output, lower peaks, fewer advised regions |
| `-emit-llvm`, `-static-pie`, `-undef` (#551) × the 133 applied options of `scripts/gcc_survey_options.list` × `--gcc-mode` and `--clang-mode` | compile (`-undef`, `-emit-llvm -S`) or link and run (`-static-pie`) against GCC 14.2 (linking: 13.3) and Clang 23.1.5 | 783 of 804 agree in status and output. The 21 others are seven options (×3) that Clang 23 does not know and the Clang personality takes (O2). That is not #551's doing: the same options alone behave the same on the baseline |

## Observations

### F1: the rounding differential ran Clang 18

`rounding_differential.py` built its `clang-O0`, `clang-O2` and
`clang-pragma-O0` references with the bare command `clang`, so they used
whatever Clang was first on `PATH`: Clang 18.1 on this host, both on
2026-12-18 and in this sweep's first run. It now takes `--clang`, which
defaults to the pinned `target/llvm/bin/clang` (`.exe` on Windows) when it
is built and to `clang` from `PATH` otherwise, and the GCC references are
unchanged. `scripts/test_rounding_differential.py` checks the reference
commands and the default; both tests fail before the change. With the
pinned Clang 23.1.5 (the old script with a `clang` link to it first on
`PATH`, which is what the new default runs), the two runs give the same
432,000 and 144,000 lines, no disagreement among bcc's arms, and the same
484 and 64 lines where bcc agrees with neither reference. Every reference
count is the same except Clang's own build of the `round` programs with
the pragma (`clang-pragma-O0`), which agrees with bcc on 65,400 lines
where Clang 18 agreed on 65,268 (6,600 and 6,732 differ). Clang 18's
conclusions therefore stand, and Clang 23 rounds a few more constant-mode
cases as bcc does.

### O1: `nonstring` on one member silences the whole record

```c
struct s { char a[4]; char b[4] __attribute__((nonstring)); } x = { .a = "aaaa" };
```

Clang 23 (`-Wall -Wextra`) warns that `"aaaa"` leaves `a` unterminated.
bcc does not, because #555 records `nonstring` per record
(`Nonstring::Record(tag)`) and asks only whether the object being
initialized holds such a record, as its comment on `unterminated_string`
says. Every other placement of the warning matched Clang in a 9-case
probe (file scope, designators, positional members, nested braces, arrays
of arrays, block scope). In the diagnostic-parity slice this costs one line
(`gcc.dg/Wcxx-compat-24.c:26`). The fix needs the member's identity on both
sides: the attribute pass would record the member and not just its record,
and the initializer walk would carry the member it is initializing down to
`initialize_string`. Estimate: half a day, with tests for nested,
anonymous and designated members.

### O2: the Clang personality takes GCC spellings Clang lacks

Every GCC and Clang `-f` flag (2,067 spellings, with each `-fno-` form)
under `--clang-mode -c` against Clang 23.1.5 shows twelve that Clang
rejects as `unknown argument` and the personality accepts:
`-fsso-struct=big-endian`, `=little-endian` and `=native`,
`-fstrict-flex-arrays`, `-fno-strict-flex-arrays`,
`-fstack-protector-explicit`, `-fno-instrument-functions`, `-fno-openacc`,
`-fno-pch-preprocess`, `-fno-pcc-struct-return`, `-fno-stack-usage` and
`-fno-diagnostics-parseable-fixits`. Some Clang-only negations behave the
same way (`-fno-modules-*`, `-fno-openmp-*`). The cause is that the
personality takes every option bcc's own command line knows, and
`known::knows` treats `-fno-X` as known whenever Clang knows `-fX`. A
check that rejected each spelling `clang-flags.list` lacks would fix these
twelve. It would also reject bcc's own `-ffloatn-types`, which
`gcc_mode_provides_the_floatn_types_as_gcc_does` passes to the Clang
personality on purpose, and two aliases Clang's `--autocomplete` leaves out
(`-fno-profile-use`, `-fno-unsigned-char`). Whether bcc's own options
belong in a personality is a design decision, so this sweep leaves it open.
A build script probing these options under the Clang personality would get
"yes" where Clang says "no".

### O3: the `fast-math` family in `optimize`

#546 refuses `optimize("Ofast")`, `optimize("fast-math")` and `#pragma GCC
optimize "-fno-math-errno"` by name, and documents that. Each option
only permits transformations, so a compiler that ignores it still
compiles the program correctly, which is what bcc did before #546.
`pr91734` passed that way; `sinatan-1`, whose expected output depends on
GCC's `sin (atan (x))` fold, did not. Accepting and ignoring the
permissive options while refusing `wrapv`, `trapv`, `no-builtin` and the
`-m` options would win `pr91734` back. That trades a refusal by name for a
silently different answer wherever a test checks fast-math's result, so
this sweep leaves the choice to #546's owner.

## Reproduce

```sh
d=build/scratch.sweep1220
BIN=$d/bin/bcc-main-a3982f96b SFX=-main SCR=<worktree> STAGES="top dg dfp rec wtop wdg wrec" bash $d/runs.sh
BIN=$d/bin/bcc-base-9eacc239a SFX=-base SCR=$d/basescripts STAGES="top dg dfp rec" bash $d/runs.sh
python3 $d/tools/compare.py $d/execute-top-base $d/execute-top-main     # and each other pair
bash $d/diffs.sh                                    # differential generators
bash $d/rw.sh                                       # real-world sample
bash $d/tools/run-corpora.sh $d/bin/bcc-main-a3982f96b $d/dp-main fixtures programs realworld realworld-strict slice
python3 $d/tools/dpcmp.py $d/dp-base $d/dp-main     # diagnostic parity against the #548 branch's runs
python3 -I docs/research/startup-cost-data/bench.py 5 $d/hp/peaks.json
python3 $d/tools/optmatrix.py $d/bin/bcc-main-a3982f96b $d/x/opt/m
```
