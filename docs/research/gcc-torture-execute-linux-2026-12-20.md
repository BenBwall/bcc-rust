Research date: 2026-12-20.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
with the corpus, deadline and options of the
[2026-12-18 record](gcc-torture-execute-linux-2026-12-18.md), which this
record supersedes. The six x86 arms of `scripts/run_gcc_torture_execute.py`
ran at the top level and recursively, under the default (Clang) identity
and under `--compiler-identity=gcc`, each with and without
`--implemented-options`, and once more recursively under the GCC identity
with `--x-file-options`. The WebAssembly arms W0 and W1, which #550 added to
the runner, ran in the same countings except `--x-file-options`. The same
binaries ran the `gcc.dg` and `gcc.dg/torture` `dg-do run` tests in the three
countings of the [`gcc.dg` failure record](gcc-dg-failures-2026-12-12.md)
(section "Rerun on `main` at `a3982f96b`"), the WebAssembly `gcc.dg`
counting, and GCC's decimal floating point run tests in all six arms. It is
part of the [regression sweep of 2026-12-20](regression-sweep-2026-12-20.md).

The compiler is the **dev-profile** binary of `main` at `a3982f96b` (#555's
merge). Between the 2026-12-18 record's binary and it landed #542, #544,
#545 to #556. To compare test for test, this record's baseline is the
binary of `9eacc239a` (#545's merge, the 2026-12-18 sweep's end), run beside
`main` on the same host at the same time. Its counts equal the 2026-12-18
record's in every row. Host: Linux 6.8 x86-64, 8 CPUs shared with other
agents' builds (load average 8 to 12), host GCC 13.3.0 and the pinned Clang
23.1.5 as references, Node 26.13.1 for WebAssembly.

**No regression.** Every torture source has its class in every x86 arm
under every counting, and so does every `dfp` test. The only message
changes are two Clang-identity front-end errors whose first error is now
the earlier one in the source (#542). `gcc.dg` loses `pr91734` to #546's
refusal of `optimize("Ofast")` (below and in the `gcc.dg` record). The
WebAssembly countings equal #550's merged runs test for test.

## Since 11 December

| | 2026-12-11 (`518120661`) | 2026-12-12 (`1d5c04dd2`) | 2026-12-14 (`5182d6a62`) | 2026-12-16 (`13469eb03`) | 2026-12-17 (`e9c75d604`) | 2026-12-18 (`ea6fac64d`) | 2026-12-18 end (`9eacc239a`) | 2026-12-20 (`a3982f96b`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,532 | 1,533 | 1,533 | 1,533 | 1,533 | 1,533 | 1,533 | 1,533 |
| the same with `--implemented-options` | | | | | 1,533 | 1,534 | 1,534 | 1,534 |
| Torture top level, all six arms, GCC identity | 1,614 | 1,615 | 1,615 | 1,615 | 1,615 | 1,615 | 1,615 | 1,615 |
| the same with `--implemented-options` | | | | | 1,615 | 1,616 | 1,616 | 1,616 |
| Torture recursive, all six arms, Clang identity (of 1,890) | 1,600 | 1,601 | 1,601 | 1,601 | 1,601 | 1,601 | 1,601 | 1,601 |
| the same with `--implemented-options` | | | | | | 1,602 | 1,602 | 1,602 |
| Torture recursive, all six arms, GCC identity | 1,682 | 1,682 | 1,683 | 1,683 | 1,683 | 1,683 | 1,683 | 1,683 |
| the same with `--implemented-options` | | | | | | 1,684 | 1,684 | 1,684 |
| the same with `--x-file-options` | | | | | 1,683 | 1,683 | 1,683 | 1,683 |
| `gcc.dg`, no runner flags, A0 / B0 (of 2,117) | 1,868 / 1,866 | 1,948 / 1,950 | 1,977 / 1,979 | 1,987 / 1,989 | 1,987 / 1,989 | 1,988 / 1,990 | 1,988 / 1,990 | 1,987 / 1,989 |
| `gcc.dg`, all three flags, all four arms | not run | 1,965 | 1,996 | 2,006 | 2,006 | 2,007 | 2,007 | 2,006 |
| `gcc.dg`, all three flags and `--implemented-options`, all four arms | | | | | 2,014 | 2,016 | 2,016 | 2,015 |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 59/59/63/63/63/63 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 |

WebAssembly through the runner's W0 and W1 arms (#550; the old survey
script's 1,481 / 1,547 of the 2026-12-18 record counted differently, as
the [WebAssembly triage](wasm-arm-triage-2026-12-19.md) explains):

| | #550 merged (triage) | 2026-12-20 (`a3982f96b`) |
| --- | ---: | ---: |
| Torture top level, Clang identity, W0 / W1 / both | 1,572 / 1,568 / 1,567 | 1,572 / 1,568 / 1,567 |
| the same with `--implemented-options` | | 1,572 / 1,568 / 1,567 |
| Torture top level, GCC identity, W0 / W1 / both | 1,641 / 1,637 / 1,636 | 1,641 / 1,637 / 1,636 |
| the same with `--implemented-options` | | 1,641 / 1,637 / 1,636 |
| Torture recursive, Clang identity, W0 / W1 / both (of 1,890) | | 1,633 / 1,630 / 1,628 |
| Torture recursive, GCC identity, W0 / W1 / both | | 1,702 / 1,699 / 1,697 |
| `gcc.dg`, GCC identity, no flags, W0 | 1,800 | 1,800 |

## Commands

```sh
cargo build                                   # dev profile, main at a3982f96b; again at 9eacc239a
d=build/scratch.sweep1220                     # binaries in $d/bin, runs.sh
BIN=$d/bin/bcc-main-a3982f96b SFX=-main SCR=<worktree> STAGES="top dg dfp rec wtop wdg wrec" bash $d/runs.sh
BIN=$d/bin/bcc-base-9eacc239a SFX=-base SCR=$d/basescripts STAGES="top dg dfp rec" bash $d/runs.sh
python3 $d/tools/compare.py $d/execute-top-base $d/execute-top-main
```

`runs.sh` is the 2026-12-18 one with the binary, the scripts' directory
(the baseline ran its own `scripts/`, from `git archive 9eacc239a`) and the
WebAssembly stages as parameters. Each run had three workers and a
60-second deadline per compiler or program process in its own scope
(`MemoryMax=6G`, `MemorySwapMax=0`). No process reached the deadline and
no arm crashed the compiler. Elapsed times on `main`: 253 to 383 s for the
four top-level runs, 405 to 441 s for the five recursive ones, 290, 668 and
626 s for `gcc.dg`, 37 s for `dfp`, and 1,069 to 1,196 s for each
WebAssembly torture run. The load average was 8 to 12, so no time here
measures the compiler.

## Comparison

`tools/compare.py` (per-arm passes, sources whose arm statuses changed,
and the status and normalized message of every arm failing in both runs),
`main` against the baseline binary:

| Run | Sources whose statuses changed | Failing arms in both runs | Messages changed |
| --- | ---: | ---: | ---: |
| top level, Clang identity | 0 | 646 | 12 |
| top level, Clang identity, `--implemented-options` | 0 | 640 | 12 |
| top level, GCC identity | 0 | 138 | 0 |
| top level, GCC identity, `--implemented-options` | 0 | 132 | 0 |
| recursive, Clang identity | 0 | 1,512 | 12 |
| recursive, Clang identity, `--implemented-options` | 0 | 1,506 | 12 |
| recursive, GCC identity | 0 | 1,006 | 0 |
| recursive, GCC identity, `--implemented-options` | 0 | 1,000 | 0 |
| recursive, GCC identity, `--x-file-options` | 0 | 1,004 | 0 |

The twelve messages are `pr51447` and `pr80692` in all six arms, under the
Clang identity only. Both binaries report the same errors, and #542 now
reports them in source order, as Clang does. `pr51447`'s first error is now
the global register variable on line 8 ("register unsuitable for global
register variables on this target: `ptr`"), before the nested function
further down. `pr80692`'s is now "decimal floating types are not supported
on this target" (the `_Decimal64` at column 2), before "invalid floating
constant `0.DD`" (column 19). The runner classifies a front-end error by
its first message, so only the message changed. Under the GCC identity
`pr80692` passes and `pr51447` fails to link on both binaries, so nothing
there changed.

The per-arm tables and remaining failures of the 2026-12-17 and 2026-12-18
records therefore hold source for source. Under the GCC identity, 62
top-level sources do not pass in all six arms (61 with
`--implemented-options`); under the Clang identity, 144 (143).

WebAssembly against #550's merged runs from the triage: no source changed
class in either arm, and every arm failing in both runs fails with the
same message (214 Clang-identity and 76 GCC-identity arms at the top level;
317 `gcc.dg` arms). With `--implemented-options` the one change from the
plain run is `eeprof-1`. Without the option it is a wrong result (the test
needs instrumentation). With it, the WebAssembly back end refuses by name:
"-finstrument-functions on this target, whose code has no return
addresses". The same holds under the GCC identity (1,641 / 1,637 either
way). The recursive WebAssembly runs are new countings; their 1,677
top-level sources have exactly the top-level runs' results in both arms and
under both identities, and no process reached the deadline (1,024 and
1,073 s).

`dfp`: 79, 79, 80, 80, 80 and 80 of 80, line for line the baseline's
output; the failure is still `convert-dfp-round-thread.c` in the
interpreter.

## What the merged pull requests could have changed here

- **#542's reading order**: the two messages above; no class.
- **#546's `optimize` attribute and pragma**: no torture source uses
  either. In `gcc.dg` it turns `pr91734` into a refusal by name and
  `sinatan-1` from a wrong result into one.
- **#547's interpreter memory** and **#554's rounding barrier**: the
  interpreter arms (`interpret`, `interpret-bcc`) have every source's class.
- **#548's and #555's warnings**: the runners do not read warnings, and no
  run test is compiled with `-Werror`.
- **#551's scratch registers and #553's vector-call refusal**: B0 and B1
  have every source's class. No torture test passes a vector between
  functions of different features.
- **#556's huge-page threshold**: no run reached its deadline or the
  scope's memory cap.

The sweep's own change (the rounding differential's `--clang`, F1 in the
sweep record) touches no compiler code, so these runs on `main`'s binary
stand for the branch.
