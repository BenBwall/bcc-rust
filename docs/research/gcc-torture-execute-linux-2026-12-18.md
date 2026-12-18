Research date: 2026-12-18.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
in all six arms of `scripts/run_gcc_torture_execute.py`, with the corpus,
deadline and options of the [2026-12-17 record](gcc-torture-execute-linux-2026-12-17.md),
which this record supersedes: top level and recursive, under the default
(Clang) identity and under `--compiler-identity=gcc`, each with and without
`--implemented-options`, and once more recursively under the GCC identity
with `--x-file-options`. The same binary ran the `gcc.dg` and
`gcc.dg/torture` `dg-do run` tests in the three countings of the
[`gcc.dg` failure record](gcc-dg-failures-2026-12-12.md) (its section
"Rerun on `main` at `ea6fac64d`"), GCC's decimal floating point run tests in
all six arms, and the `execute` tests through the WebAssembly back end
under both identities. It is part of the
[regression sweep of 2026-12-18](regression-sweep-2026-12-18.md), which
also ran the differential generators, real-world builds and cost
measurements.

The compiler is the **dev-profile** binary of `main` at `ea6fac64d` (#541's
merge). The 2026-12-17 record measured `e9c75d604` and its branch binary
(#538's final head); between them landed #538, #537, #539, #540 and #541.
#543 merged (`ffb9eb053`) after these runs; the section "After #543"
reran what it can reach on the branch merged with it. Host: Linux 6.8 x86-64, 8
CPUs shared with other agents' builds (load average 15 to 30), host `gcc`
13.3.0 and the pinned Clang 23.1.5 as references, Node 26.13.1 for
WebAssembly.

**No regression, and no change.** Every torture, `gcc.dg`, `dfp` and
WebAssembly source has the class it had with the 2026-12-17 branch binary
in every arm, and every arm failing in both runs fails with the same
message, except 13 WebAssembly front-end errors whose message for an
unknown `-f` option is now #537's "unknown argument: '-fno-tree-ccp'"
instead of clap's "unexpected argument '-f' found".

## Since 11 December

| | 2026-12-11 (`518120661`) | 2026-12-12 (`1d5c04dd2`) | 2026-12-14 (`5182d6a62`) | 2026-12-16 (`13469eb03`) | 2026-12-17 (`e9c75d604`) | 2026-12-17 branch (#538) | 2026-12-18 (`ea6fac64d`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,532 | 1,533 | 1,533 | 1,533 | 1,533 | 1,533 | 1,533 |
| the same with `--implemented-options` | | | | | 1,533 | 1,534 | 1,534 |
| Torture top level, all six arms, GCC identity | 1,614 | 1,615 | 1,615 | 1,615 | 1,615 | 1,615 | 1,615 |
| the same with `--implemented-options` | | | | | 1,615 | 1,616 | 1,616 |
| Torture recursive, all six arms, Clang identity (of 1,890) | 1,600 | 1,601 | 1,601 | 1,601 | 1,601 | 1,601 | 1,601 |
| the same with `--implemented-options` | | | | | | | 1,602 |
| Torture recursive, all six arms, GCC identity | 1,682 | 1,682 | 1,683 | 1,683 | 1,683 | 1,683 | 1,683 |
| the same with `--implemented-options` | | | | | | | 1,684 |
| the same with `--x-file-options` | | | | | 1,683 | | 1,683 |
| `gcc.dg`, no runner flags, A0 / B0 (of 2,117) | 1,868 / 1,866 | 1,948 / 1,950 | 1,977 / 1,979 | 1,987 / 1,989 | 1,987 / 1,989 | 1,988 / 1,990 | 1,988 / 1,990 |
| `gcc.dg`, all three flags, all four arms | not run | 1,965 | 1,996 | 2,006 | 2,006 | 2,007 | 2,007 |
| `gcc.dg`, all three flags and `--implemented-options`, all four arms | | | | | 2,014 | 2,016 | 2,016 |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 59/59/63/63/63/63 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 |
| WebAssembly torture, Clang / GCC identity (of 1,677) | not run | not run | 1,480 / 1,547 | 1,481 / 1,547 | 1,481 / 1,547 | 1,481 / 1,547 | 1,481 / 1,547 |

The recursive runs with `--implemented-options` are new countings; against
the plain recursive runs of the same binary the one change is `eeprof-1`
(W/W/W/W/W/W → P/P/P/P/P/P, `-finstrument-functions`, #538), under both
identities.

## Commands

```sh
cargo build                                   # dev profile, main at ea6fac64d
d=build/scratch.sweep1218                     # binaries in $d/bin, runs.sh
bash $d/runs.sh all                           # top, dg, dfp, rec, wasm, one after another
```

`runs.sh` is the 2026-12-17 record's `runs.sh` with `after3.sh`'s
`--implemented-options` runs folded in, the binary, worktree and output
changed, the recursive runs repeated with `--implemented-options`, and
each run's scope given `MemorySwapMax=0`. Four workers and a 60-second
deadline per compiler or program process for the torture runs, three for
`gcc.dg`, as before; no process reached the deadline and no arm crashed
the compiler. Elapsed times: 511 s, 412 s, 455 s and 428 s for the four
top-level runs, 443 s, 494 s, 541 s, 511 s and 763 s for the five
recursive runs, 423 s, 770 s and 749 s for the three `gcc.dg` runs, 43 s
for `dfp`, and 1,921 s and 3,109 s for the two WebAssembly runs; the load
average was 15 to 30, against which no time here is a measurement of the
compiler.

## Comparison

`compare-m0.py` (each source's six-arm signature) and `msgdiff.py` (status,
message with paths normalized, and program exit of every arm failing in
both runs), from `build/scratch.survey1217/tools/`, against the 2026-12-17
branch binary's runs (`execute-*-after3`; for `--x-file-options`, the
2026-12-17 run on `e9c75d604`):

| Run | Sources whose signature changed | Failing arms in both runs | Messages changed |
| --- | ---: | ---: | ---: |
| top level, Clang identity | 0 | 646 | 0 |
| top level, Clang identity, `--implemented-options` | 0 | 640 | 0 |
| top level, GCC identity | 0 | 138 | 0 |
| top level, GCC identity, `--implemented-options` | 0 | 132 | 0 |
| recursive, Clang identity | 0 | 1,512 | 0 |
| recursive, GCC identity | 0 | 1,006 | 0 |
| recursive, GCC identity, `--x-file-options` | 0 | 1,004 | 0 |

The per-arm tables and the remaining failures of the 2026-12-17 record
therefore hold unchanged, source for source: under the GCC identity 62
top-level sources do not pass in all six arms (61 with
`--implemented-options`), under the Clang identity 144 (143), and the 82
between them are rejected by Clang 23 too or abort there as here.

Two Clang-identity front-end errors now end at #537's error limit:
`cmpsi-2` and `divmod-1` (implicit declarations and implicit `int`) print
19 errors and `fatal error: too many errors emitted, stopping now
[-ferror-limit=]` in every arm. Clang 23 rejects both and stops at the
same limit, and the runner classifies the run by its first error, so
neither class nor message changed; the runner needs no `-ferror-limit=0`,
which would only lengthen a failure that stays one.

WebAssembly: 1,481 (Clang identity) and 1,547 (GCC identity), every test
with its class; the four GCC-identity tests that reached the 20-second
compile deadline under load on 2026-12-17 (`pr61375`, `pr61517`,
`pr61673`, `pr61682`), counted there as passing after a rerun, passed in
the run. Thirteen front-end errors (`lto-tbaa-1`, `pr111863-1`,
`pr114396`, `pr40386`, `pr43236`, `pr68381`, `pr68532`, `pr79388`,
`pr93213`, `pr97421-1`, `-2`, `-3`, `wchar_t-1`) fail as before on an
optimizer option the WebAssembly survey passes and bcc does not take, now
named by #537's unknown-option message.

`dfp`: 79, 79, 80, 80, 80 and 80 of 80, each test with its 2026-12-17
result; the failure is still `convert-dfp-round-thread.c` in the
interpreter.

## The branch's fixes

The sweep's branch fixes three defects (the
[sweep record](regression-sweep-2026-12-18.md), "Findings and fixes"), none
of which a survey test reaches: `-finstrument-functions` with intrinsic
headers under the GCC identity (`eeprof-1` uses none), Clang's
`-Wreturn-type` after promoted warnings (the runners do not read warnings),
and Microsoft record layout of a record that asks for an alignment below
its own under `#pragma pack` (a Windows target). The branch's binary before
the merge (`3132ae704`) was run at the top level under both identities,
with and without `--implemented-options`, and in the three `gcc.dg`
countings: every source and test has `main`'s class in every arm and every
failing arm `main`'s message (646, 138, 640 and 132 torture arms; 256, 410
and 366 `gcc.dg` arms).

## After #543

#543 (native back-end scaling in coalescing, jump threading and the
peephole pass, script tests in CI, C2y diagnostic groups, Clang's
attribute namespace under the GCC identity, `-E` spacing of GNU comma
pastes) merged while this record was written. The branch merged it
(`95cc64dca`), and that tree's binary reran every survey it can reach: the
torture runs at the top level and recursively under both identities (all
six arms, the native B0 and B1 among them; top level also with
`--implemented-options`, recursive also with `--x-file-options`), the three
`gcc.dg` countings under the GCC identity, where attribute warnings could
change a test, and `dfp`. Every count is the same (top level 1,533 / 1,615,
with `--implemented-options` 1,534 / 1,616; recursive 1,601 / 1,683, with
`--implemented-options` 1,602 / 1,684, with `--x-file-options` 1,683;
`gcc.dg` 1,988 / 1,990, 2,007 and 2,016; `dfp` 79/79/80/80/80/80), and so
is every source's class in every arm and every failing arm's message (646,
138, 640, 132, 1,512, 1,006, 1,506, 1,000 and 1,004 torture arms; 256, 410
and 366 `gcc.dg` arms). The WebAssembly survey was not repeated: #543
changes the native back end, diagnostics and `-E`, none of which it uses
differently.
