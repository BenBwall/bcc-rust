Superseded by the [2026-12-16 rerun](gcc-torture-execute-linux-2026-12-16.md), which keeps this record's options and runs, finds every torture result unchanged, and counts ten more `gcc.dg` passes.

Research date: 2026-12-14.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
in all six arms of `scripts/run_gcc_torture_execute.py`, with the corpus,
deadline and options of the [2026-12-12 record](gcc-torture-execute-linux-2026-12-12.md),
which this record supersedes, so every count compares one for one. A fifth
run adds the runner's `--x-file-options` (#509). The same binary also ran
the `gcc.dg` and `gcc.dg/torture` `dg-do run` tests with the tracked runner
`scripts/run_gcc_dg_execute.py` (GCC identity): without its fidelity flags
on arms A0 and B0, the counting of every earlier record, and with all three
flags on arms A0, B0, A1 and B1, the counting of the rounds since
2026-12-13; GCC's decimal floating point run tests in all six arms; and
GCC's `execute` tests through the WebAssembly back end
(`scripts/wasm/survey_torture.py`), under both identities.

The compiler is the **dev-profile** (unoptimized, `cargo build`) binary of
`main` at `5182d6a62`. The 2026-12-12 record measured `1d5c04dd2`; between
them landed #508 (that record), #509 (the fold of ordered comparisons behind
an `isunordered` guard, the tracked `gcc.dg` runner, `--x-file-options`),
#510 (`deprecated`, `unavailable`, `nodiscard` and `-Wswitch-bool`
diagnostics), #511 (the fourth `gcc.dg` round: comparisons beyond an
infinity, `weakref` with `alias`, `__atomic_is_lock_free`, the runner's GCC
options, the native stack protector, `-fshort-wchar`), #512 and #516 (object
sizes: GCC's subobjects, runtime offsets, dynamic queries, `alloc_size`),
#513 (sibling calls and Clang's `musttail`), #514 (the `gvn` crash on a
decided signaling comparison), #515 (the GCC-identity optimizer sweep:
comparison macros on `_Float16`), #517 (`__FLT_EVAL_METHOD__` under the
Clang identity, protection options refused where they would have no
effect, `__builtin_has_attribute` refused by name), #518 (the fifth
`gcc.dg` round: a designator into a flexible array member, `x` with 16-byte
values, GCC's SSE bitwise builtins, aliases of assembler labels, the `1ill`
suffix, C2y `++` on complex operands, `__builtin_call_with_static_chain`,
two folds) and #520 (the second differential sweep: narrow `_BitInt`
operands, complex multiplication and division and small atomic structures
on wasm32). Host: Linux 6.8.0 x86-64, glibc 2.39, 8 CPUs, shared with other
agents' builds; host `gcc` 13.3.0 and the pinned `target/llvm/bin/clang`
23.1.5 are the reference compilers, Node 26.13.1 runs the WebAssembly
programs.

**No regression.** No source of any torture run, `gcc.dg` run, `dfp` run or
WebAssembly run passes in fewer arms than in the run it is compared with,
and every arm that failed before fails with the same message, except in
five `gcc.dg` tests that changed for a named reason (`atomic-lockfree`,
`attr-weakref-1`, `cwsc1`, `c23-attr-reproducible-5`, `-unsequenced-5`;
below). Three torture sources
improved: `ieee/compare-fp-3` passes in all six arms under the GCC identity
again (#509 fixed the 2026-12-12 record's regression), `ieee/fp-cmp-7`
passes in A1 and B1 under the Clang identity (#511), and `ptr-arith-1`
passes in the optimized interpreter arm (#518).

Under the GCC identity, **1,615** of the 1,677 top-level sources pass in all
six arms (1,615 on 2026-12-12) and **1,683** of the 1,890 sources of the
recursive run (1,682). `gcc.dg` without the runner's flags: **1,977** of the
2,117 applicable tests pass in both arms (1,948), every change since
2026-12-12 fail → pass. With all three flags: 1,999, 2,001, 2,001 and 2,003
in A0, B0, A1 and B1, **1,996** in all four (1,965 for the 2026-12-12
binary under the same runner). `dfp`: 79, 79, 80, 80, 80 and 80 of 80, as on 2026-12-12. WebAssembly: 1,480
of 1,677 under the Clang identity and 1,547 under GCC's, test for test as
in the second differential sweep's run of #520's branch.

## Since 11 December

| | 2026-12-11 (`518120661`) | 2026-12-12 (`1d5c04dd2`) | 2026-12-14 (`5182d6a62`) |
| --- | ---: | ---: | ---: |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,532 | 1,533 | 1,533 |
| Torture top level, all six arms, GCC identity | 1,614 | 1,615 | 1,615 |
| Torture recursive, all six arms, Clang identity (of 1,890) | 1,600 | 1,601 | 1,601 |
| Torture recursive, all six arms, GCC identity | 1,682 | 1,682 | 1,683 |
| `ieee/`, GCC identity (of 69; I0/I1/A0/A1/B0/B1) | 69/69/68/68/68/68 | 69/69/68/67/68/67 | 69/69/68/68/68/68 |
| `gcc.dg`, no runner flags, A0 / B0 / both (of 2,117) | 1,868 / 1,866 / 1,864 | 1,948 / 1,950 / 1,948 | 1,977 / 1,979 / 1,977 |
| `gcc.dg`, all three flags, A0 / B0 / A1 / B1 / all four | not run | 1,971 / 1,971 / 1,969 / 1,970 / 1,965 | 1,999 / 2,001 / 2,001 / 2,003 / 1,996 |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 59/59/63/63/63/63 | 79/79/80/80/80/80 | 79/79/80/80/80/80 |
| WebAssembly torture, Clang / GCC identity (of 1,677) | not run | not run | 1,480 / 1,547 |

The 2026-12-11 `gcc.dg` and `dfp` rows are that record's; the 2026-12-12
all-flags row was measured for this record with the kept 2026-12-12 binary
(`build/scratch.survey1212/bin`) under today's runner, which postdates it
(that binary refuses the sibling-call options the runner now passes, and
needed a symbolic link from its deleted worktree's `target/llvm` to the same
pinned LLVM 23.1.5 to link), and the WebAssembly survey was first run
by the second differential sweep on 2026-12-14
([record](differential-sweep-2026-12-14.md)).

## Commands

```sh
cargo build                                   # dev profile, main at 5182d6a62
d=build/scratch.survey1214                    # binary in $d/bin, runs.sh, tools/
bash $d/runs.sh                               # every run below, one after another
bash $d/run-dg-base.sh                        # dg-all with the 2026-12-12 binary
```

`runs.sh` holds the 2026-12-12 commands with the binary and output changed,
each run niced in its own scope:

```sh
c=build/scratch.r49tBb/corpus/gcc-15.2.0      # the December corpus, unchanged
run() { name=$1; shift; systemd-run --user --scope -q -p MemoryMax=6G -- nice -n 10 \
    python3 scripts/run_gcc_torture_execute.py \
    --source "$c" --bcc "$d/bin/bcc-rust-5182d6a62" \
    --output "$d/execute-$name" --output-anywhere \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "$@"; }
run top                                                       # top level, default (Clang) identity
run top-gcc --bcc-option=--compiler-identity=gcc              # top level, GCC identity
run rec --recursive                                           # with ieee/ and builtins/
run rec-gcc --recursive --bcc-option=--compiler-identity=gcc  # the same, GCC identity
run rec-gcc-x --recursive --bcc-option=--compiler-identity=gcc --x-file-options
# gcc.dg: the tracked runner, GCC identity, three workers
dg() { name=$1; shift; python3 scripts/run_gcc_dg_execute.py \
    --source build/scratch.M0ECQg/dg/gcc-15.2.0 --bcc "$d/bin/bcc-rust-5182d6a62" \
    --bcc-option=--compiler-identity=gcc --target x86_64-unknown-linux-gnu \
    --output "$d/$name" --output-anywhere --jobs 3 --timeout 60 "$@"; }
dg dg-noflags --arms A0,B0
dg dg-all --arms A0,B0,A1,B1 --additional-sources --target-selectors --shouldfail
# dfp: the harness of #497 and #500, GCC identity, six arms
t=build/scratch.decfloat/dfp/gcc-15.2.0/gcc/testsuite
python3 build/scratch.decenv/run_dfp.py "$d/bin/bcc-rust-5182d6a62" "$d/dfp" \
    "$t/gcc.dg/dfp" "$t/c-c++-common/dfp"
# WebAssembly: bin/bcc-clang and bin/bcc-gcc wrap the binary with each identity
for id in clang gcc; do python3 scripts/wasm/survey_torture.py --bcc "$d/bin/bcc-$id" \
    --source "$c/gcc/testsuite/gcc.c-torture/execute" --jobs 2 --json "$d/wasm-torture-$id.json"; done
# comparisons
python3 $d/tools/compare-m0.py build/scratch.survey1212/execute-top $d/execute-top   # and the other three
python3 $d/tools/msgdiff.py build/scratch.survey1212/execute-top $d/execute-top      # failure messages
python3 $d/tools/count.py build/scratch.survey1212/dg-run/results.jsonl $d/dg-noflags/results.jsonl
python3 $d/tools/count4.py $d/dg-all-1d5c04dd2/results.jsonl $d/dg-all/results.jsonl
python3 $d/tools/wasmdiff.py build/scratch.sweep2/wasm-torture-fix2.json $d/wasm-torture-clang.json
```

Four workers and a 60-second deadline per compiler or program process for
the torture runs, three for `gcc.dg`, as before; no process reached the
deadline (the slowest compile took 30 s, the slowest program 2.2 s).
Elapsed times: 506 s, 309 s, 333 s, 326 s and 293 s for the five torture
runs, 256 s and 528 s for the two `gcc.dg` runs, 38 s for `dfp`, and
1,189 s and 1,498 s for the two WebAssembly runs; the 2026-12-12 binary's
all-flags `gcc.dg` run took 735 s. Every torture and `gcc.dg` run exits 1,
as before, because wrong results and arm disagreements remain in the raw
output.

## Counts per arm

Each cell is the count now, with the 2026-12-12 count in parentheses where
it differs.

Top-level `execute/*.c`, 1,677 sources, default identity (`execute-top`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1539 | 1538 (1537) | 1588 | 1581 | 1588 | 1582 |
| frontend-error | 80 | 80 | 80 | 80 | 80 | 80 |
| interpreter-trap | 49 | 44 (45) | 0 | 0 | 0 | 0 |
| wrong-result | 9 | 15 | 9 | 16 | 9 | 15 |
| link-error | 0 | 0 | 0 | 0 | 0 | 0 |

No source of any of the five runs is a compiler crash, a timeout, or a
native or ABI refusal in any arm, as on 2026-12-12; the recursive runs' one
lowering refusal is still `builtins/uabs-3` (B2). 1,533 sources pass in all
six arms (1,533) and 1,581 in all four native arms (1,581); 56 have an arm
disagreement (56).

Top level with `--compiler-identity=gcc` (`execute-top-gcc`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1622 | 1621 (1620) | 1673 | 1666 | 1674 | 1668 |
| frontend-error | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 51 | 46 (47) | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 1 | 1 | 0 | 0 |

1,615 sources pass in all six arms (1,615) and 1,666 in all four native arms
(1,666); 59 have an arm disagreement (59).

Recursive run, 1,890 sources, default identity (`execute-rec`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1608 | 1607 (1606) | 1656 | 1650 (1649) | 1656 | 1651 (1650) |
| frontend-error | 84 | 86 | 84 | 86 | 84 | 86 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 188 | 181 (182) | 0 | 0 | 0 | 0 |
| wrong-result | 9 | 15 | 9 | 16 | 9 | 15 |
| link-error | 0 | 0 | 140 | 137 (138) | 140 | 137 (138) |

1,601 sources pass in all six arms (1,601) and 1,649 in all four native arms
(1,649). `ieee/` passes 69 / 69 / 68 / 69 / 68 / 69 (69 / 69 / 68 / 68 / 68
/ 68): `fp-cmp-7` now links in A1 and B1.

Recursive run with `--compiler-identity=gcc` (`execute-rec-gcc`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1691 | 1690 (1689) | 1741 | 1734 (1733) | 1742 | 1736 (1735) |
| frontend-error | 1 | 3 | 1 | 3 | 1 | 3 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 194 | 187 (188) | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 145 | 143 (144) | 144 | 142 (143) |

1,683 sources pass in all six arms (1,682) and 1,734 in all four native arms
(1,733); 203 have an arm disagreement (204). `ieee/` passes 69 / 69 / 68 /
68 / 68 / 68 under the GCC identity (69 / 69 / 68 / 67 / 68 / 67), as on
2026-12-11.

### With `--x-file-options`

The same recursive GCC-identity run with `--x-file-options`
(`execute-rec-gcc-x`) applies the `.x` files' flags to 14 sources:
`-fno-trapping-math` to `ieee/compare-fp-3`, `compare-fp-4`, `fp-cmp-6`
and `fp-cmp-7`, `-std=gnu17` to six `ieee/fp-cmp-*` sources, `-std=c2y` to
`builtins/uabs-1`, `-2`, `-3` (with `-fno-builtin-uabs` on `-1`) and
`-fno-builtin-abs` to `builtins/abs-1`. One source changes:
`ieee/fp-cmp-7` links in A1 and B1 (P/P/L/L/L/L → P/P/L/P/L/P), which
puts `ieee/` at 69 / 69 / 68 / 69 / 68 / 69 and the run at 1,735 and 1,737
in A1 and B1; all-six and all-native counts are unchanged (1,683, 1,734).
Under the GCC identity relational operators are signaling comparisons, and
#511's fold of `x > +Inf` applies only where the exception may be dropped,
here under the `.x` file's `-fno-trapping-math`; under the Clang identity
the comparisons are quiet and the fold applies without it. A0 and B0 still
call `link_error`, as `clang -O0` does. The `builtins/` sources keep their
link errors (the runner does not build their multi-file harness), and
`builtins/uabs-3` stays a lowering refusal with `-std=c2y` (B2).

## Changes since 2026-12-12

`compare-m0.py OLD NEW` lists every source whose six-arm signature changed
and flags any arm that passed before and does not now; none did, in any of
the four runs. Signatures are I0/I1/A0/A1/B0/B1 with P pass, T interpreter
trap, L link error.

| Source | 2026-12-12 | Now | Runs | Cause |
| --- | --- | --- | --- | --- |
| ieee/compare-fp-3 | P/P/P/L/P/L | all pass | `rec-gcc` | #509: the ordered comparisons behind a false `isunordered` are quiet again and fold (the 2026-12-12 record's B19) |
| ieee/fp-cmp-7 | P/P/L/L/L/L | P/P/L/P/L/P | `rec` | #511: `combine` folds `x > +Inf` and `x < -Inf` where the comparison may be removed |
| ptr-arith-1 | T/T/P/P/P/P | T/P/P/P/P/P | all four | #518: `fold` decides a pointer compared with itself, so the optimized interpreter no longer reaches the comparison of a pointer 14 bytes into a 13-byte literal (`&s[12 + 3 - 1]`), which the unoptimized interpreter stops on as undefined behaviour |

`ptr-arith-1` was bisected on kept binaries: `interpret-bcc` stops the
program with every binary from `1d5c04dd2` through #516's
(`scratch.objsize2/bcc-rust-pr516`), with `main` at `5d611f951` and at
`702b2c72f`, and passes with #518's branch (`scratch.dg5/bin/bcc-branch-425894a34`).
`msgdiff.py OLD NEW` compared the failure of every arm that fails in both
runs (status, message with paths normalized, and program exit status): none
changed in any of the four runs (646, 138, 1,512 and 1,006 failing arms), so
each remaining failure fails for the reason the 2026-12-12 triage gives.

## Remaining failures

The 2026-12-12 triage still holds source for source, minus `ieee/compare-fp-3`
and with `ptr-arith-1` moved to the group that only the unoptimized
interpreter stops. Under the GCC identity, the 62 top-level sources that do
not pass in all six arms are:

| Signature | Sources | Cause (2026-12-11 triage) |
| --- | ---: | --- |
| T/T/P/P/P/P | 45 | the interpreter reports undefined behaviour (signed overflow, pointers outside their object, uninitialized reads, calls that do not match an old-style definition, `memcpy (p, p, n)`, division by zero), cannot run inline assembly, or meets a nested function's `longjmp` (group (a)) |
| P/W/P/W/P/W | 6 | B3: folds GCC performs when `__OPTIMIZE__` is defined (`20030125-1`, `990208-1`, `fprintf-chk-1`, `printf-chk-1`, `vfprintf-chk-1`, `vprintf-chk-1`) |
| T/P/P/P/P/P | 5 | signed overflow, an uninitialized read or a pointer outside its object that the optimized interpreter no longer reaches (`20090527-1`, `arith-rand`, `arith-rand-ll`, `loop-3b`, and now `ptr-arith-1`) |
| W/W/W/W/W/W | 2 | `20021127-1` (redefines `llabs`), `eeprof-1` (`-finstrument-functions`) |
| T/T/P/W/P/P | 1 | `20010122-1`: `__builtin_return_address (1)` without frame pointers in LLVM's `-O2` code |
| F/F/F/F/F/F | 1 | `pr117432`: C23 `va_start (ap)`; passes with `-std=gnu23` (GCC 15 defaults to it, bcc to `gnu17`) |
| P/P/L/L/P/P | 1 | `pr51447`: LLVM cannot reserve `%rbx` for a global register variable |
| W/W/P/P/P/P | 1 | `pr64242`: compares the stack pointer with `alloca (0)` results, which are distinct interpreter allocations |

Under the default identity, 144 top-level sources do not pass in all six
arms, as on 2026-12-12: these 62, five of which are front-end errors there,
and the 82 group (a) sources that pass under the GCC identity (75 front-end
errors for nested functions, `-fpermissive`, variably modified members and
the GCC-only extensions, six wrong results for wide bit-fields and
`scalar_storage_order`, and `20031003-1`).

In the recursive GCC-identity run, the further failures are the 141
`builtins/` sources the runner builds without their multi-file harness
(T/T/L/L/L/L), `builtins/lib/bfill` and `bzero` (harness files, not tests),
`builtins/uabs-3` (B2), and `ieee/fp-cmp-7` without its `.x` flag (above).

The bcc items of the 2026-12-11 and 2026-12-12 records that were still open:

| | Cause | Status now |
| --- | --- | --- |
| B2 | C2y's `__builtin_uabs` family, accepted by semantic analysis and refused by lowering ("a builtin this compiler does not know") | Open: `builtins/uabs-3` is still a lowering refusal in every arm, with `-std=c2y` from its `.x` file too |
| B3 | Six folds GCC's tests demand when `__OPTIMIZE__` is defined | Open, unchanged |
| B19 | `isunordered (x, y) \|\| x >= y \|\| x < y` not folded under the GCC identity | **Fixed** (#509): `ieee/compare-fp-3` passes in all six arms without `--x-file-options`; `middle-end.md`, "Signaling floating comparisons", has the rule |

No arm of any run crashed the compiler, and no failure was traced to wrong
code generated for a conforming program. As before, that is a statement
about the failures only: a passing test exits with status 0, which does not
establish that it was compiled correctly.

## `gcc.dg` run tests

The 2,117 applicable sources of the 2026-12-11 record, now selected by the
tracked runner `scripts/run_gcc_dg_execute.py`, which leaves out the nine
tests for other architectures itself. The counts and triage continue the
running table of [the `gcc.dg` failure record](gcc-dg-failures-2026-12-12.md),
whose section "Rerun on `main` at `5182d6a62` (2026-12-14)" has the details.

Without the runner's flags, arms A0 and B0 (the counting of every earlier
record):

| | Sources | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: | ---: |
| `gcc.dg` | 1,104 | 1,002 (979) | 1,003 (980) | 1,002 (979) |
| `gcc.dg/torture` | 1,013 | 975 (969) | 976 (970) | 975 (969) |
| Total | 2,117 | 1,977 (1,948) | 1,979 (1,950) | 1,977 (1,948) |

All 32 changes since 2026-12-12 are in both arms and none loses a pass: 29
tests fail → pass (#511 10, #512 6, #513 7, #518 6), and three failing tests
fail differently: `atomic-lockfree` and `attr-weakref-1` now link-fail for
want of the auxiliary source only `--additional-sources` builds (#511), and
`cwsc1` is a wrong result instead of a lowering refusal (#518).

With `--additional-sources --target-selectors --shouldfail`, arms A0, B0,
A1 and B1:

| Binary | A0 pass | B0 pass | A1 pass | B1 pass | Pass in all four |
| --- | ---: | ---: | ---: | ---: | ---: |
| `1d5c04dd2` (2026-12-12), today's runner | 1,971 | 1,971 | 1,969 | 1,970 | 1,965 |
| `425894a34` (#518's branch, the fifth round) | 1,999 | 2,001 | 2,001 | 2,003 | 1,996 |
| `5182d6a62` (now) | 1,999 | 2,001 | 2,001 | 2,003 | 1,996 |

37 tests change from the 2026-12-12 binary, none to fewer passing arms: #511
6, #512 8, #513 12 (nine `sibcall` tests, `stack-check-7`, `-8` and
`pr47028`, whose `-foptimize-sibling-calls` options that binary refused),
#514 3 (the `gvn` crashes in A1 and B1), #518 8. `main` agrees with #518's
branch run test for test. 121 tests fail in an arm; the `gcc.dg` record
gives each its cause. Two are GCC 14 features bcc lacks, each alone
(`mode (BC)`, `no_callee_saved_registers`), and two more stop at
`__builtin_has_attribute`, which bcc refuses by name; the largest remaining
causes are object sizes (30, mostly answers bcc deliberately does not copy
and GCC 15's `counted_by`), folds and optimizations the tests assert (22),
`_Float128x` (12, which GCC 14 lacks on x86-64 too), GCC's GIMPLE front end
(10), and the options `-fexceptions` (7), `-fsplit-stack` (7) and
`-frounding-math` (3).

## Decimal floating point run tests

GCC 15.2's `gcc.dg/dfp` and `c-c++-common/dfp` run tests that host GCC 13.3
builds and passes (80 of 119: 37 do not build with it and 2 fail with it),
under the GCC identity:

| Binary | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `518120661` (2026-12-11; after #493) | 59 | 59 | 63 | 63 | 63 | 63 |
| `1d5c04dd2` (2026-12-12) | 79 | 79 | 80 | 80 | 80 | 80 |
| `5182d6a62` (now) | 79 | 79 | 80 | 80 | 80 | 80 |

The per-test results match the 2026-12-12 run line for line: the one
failure is still `convert-dfp-round-thread.c` in the interpreter, which
creates threads the interpreter does not run.

## WebAssembly

GCC 15.2's 1,677 top-level `execute` sources through the WebAssembly back
end (`--target=wasm32-wasip1 -o test.wasm`, run under Node's WASI by
`scripts/wasm/run.mjs`; no optimizer, the script's flag subset of each
test's `dg-options`). The second differential sweep ran it on 2026-12-14
with `main` at `702b2c72f` and with #520's branch (`fix2`); `main` now gives
the branch's result for every test:

| Class | Clang identity | GCC identity |
| --- | ---: | ---: |
| pass | 1,480 | 1,547 |
| frontend-error | 103 | 25 |
| wasm-unsupported | 77 | 85 |
| lowering-unsupported | 4 | 12 |
| wrong-result | 11 | 6 |
| undefined-symbol | 2 | 2 |

Against `main` at `702b2c72f`, one test changes under each identity,
`complex-5` ("undefined symbol: `__divsc3`" → pass, #520). The
refusals are those the sweep lists: inline assembly (73 and 74), GCC's
`__builtin_longjmp`, nested functions' addresses and jumps out of them,
frame addresses above level 0, `setjmp` and `longjmp` (no WASI routines);
15 front-end errors under each identity are GCC options the survey script
passes and bcc does not accept (`-fno-strict-aliasing`,
`-finstrument-functions` and others). The wrong results under the GCC
identity are five calls the WebAssembly engine stops as "function
signature mismatch" (`20051012-1`, `920501-1`, `921202-1`, `921208-2`,
`pr67037`: calls whose arguments do not match the old-style or unprototyped
definition; `920501-1` asks for GCC's `untyped_assembly` effective target)
and `pr23135` ("memory access out of bounds", not triaged here); the Clang
identity adds five that also fail there on x86-64 (`20230630-2`, `-4`,
`bitfld-3`, `pr32244-1`, `pr34971`: `scalar_storage_order`, which Clang
ignores, and wide bit-fields typed as Clang types them, the x86-64 triage's
group (a)).

## What was checked and how

- The torture counts come from each run's `results.jsonl`, by the 2026-12-12
  record's `compare-m0.py`; `msgdiff.py` compares the failure message and
  program exit status of every arm failing in both runs, paths normalized.
  The `gcc.dg` counts come from `count.py` (A0, B0) and `count4.py` (four
  arms), which list every per-test change and flag any arm that passed
  before and does not now; `wasmdiff.py` does the same for the WebAssembly
  runs.
- Each change was traced to its PR with the binaries kept by the PRs'
  own surveys (`build/scratch.attrwarn`, `dg4`, `objsize`, `tail`,
  `objsize2`, `dg5`, `sweep2`) and the PRs' records.
- Not checked: `builtins/` under its real multi-file harness, DejaGnu's
  `dg-require-effective-target`, `dg-skip-if` and default `gcc.dg` flags,
  and targets other than `x86_64-unknown-linux-gnu` and `wasm32-wasip1`.

The runs, scripts and binaries are in `build/scratch.survey1214`.
