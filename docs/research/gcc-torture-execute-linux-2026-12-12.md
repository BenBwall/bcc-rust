Superseded by the [2026-12-14 rerun](gcc-torture-execute-linux-2026-12-14.md), which keeps this record's options, adds `--x-file-options` and the four-arm `gcc.dg` run, and marks B19 fixed.

Research date: 2026-12-12.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
in all six arms of `scripts/run_gcc_torture_execute.py`, with the corpus,
deadline and options of the [2026-12-11 record](gcc-torture-execute-linux-2026-12-11.md),
so every count compares one for one. The same binary also ran the `gcc.dg`
and `gcc.dg/torture` `dg-do run` tests (arms A0 and B0, GCC identity), as
that record counted them, and GCC's decimal floating point run tests
(`gcc.dg/dfp` and `c-c++-common/dfp`) in all six arms, as #493, #497 and
#500 counted them.

The compiler is the **dev-profile** (unoptimized, `cargo build`) binary of
`main` at `1d5c04dd2`. The 2026-12-11 record measured `518120661`; between
them landed #497 (GCC's decimal builtins and `__builtin_tgmath`), #498 (four
small fixes, among them the interpreter's `main` forms), #499 (that record's
B13-B18), #500 (libgcc's decimal rounding mode and flags in the
interpreter), #501 (`nullptr_t` and five small gaps), #502 (C23 tag
compatibility, C2y `if` and `switch` declarations, C23's scalar `{}`,
`typeof` of atomic casts), #503 (`-march=native`), #504 (`hardbool`), #505
(C23 enumerations with a fixed underlying type), #506 (C2y named loops, the
`_FloatN` math builtins with exact folding, GCC's `__has_attribute`
answers) and #507 (signaling comparisons under the GCC identity). Host:
Linux 6.8.0 x86-64, glibc 2.39, 8 CPUs, shared with other agents' builds;
host `gcc` 13.3.0 and the pinned `target/llvm/bin/clang` 23.1.5 are the
reference compilers, as on 2026-12-11.

**One regression**, in two arms of one source under the GCC identity, and
no other. `ieee/compare-fp-3` passed in all six arms on 2026-12-11 and now
fails to link in A1 and B1 (see the next section): #507 made relational
operators signaling comparisons, and bcc's optimizer no longer folds the
test's `__builtin_isunordered (x, y) || x >= y || x < y` to true, which GCC
13.3 at `-O2` does. The test's `.x` file asks for `-fno-trapping-math`,
which the runner does not apply; with it, the source passes in all six
arms. One source improved: `alias-4` now passes in the interpreter arms
too (#498). Every other source has the same signature in every arm as on
2026-12-11, and the same failure message in every failing arm.

Under the GCC identity, **1,615** of the 1,677 top-level sources pass in all
six arms (1,614 on 2026-12-11). `gcc.dg`: **1,948** of the 2,117 applicable
tests pass in both arms (1,864), every change since 2026-12-11 is fail →
pass in both arms, and each is traced to the PR that fixed it. `dfp`: 79,
79, 80, 80, 80 and 80 of 80 (the LLVM and native arms passed 63 and the
interpreter's 59 on 2026-12-11).

## Regression

`ieee/compare-fp-3`, GCC identity, arms A1 and B1: P/P/P/P/P/P on
2026-12-11, P/P/P/L/P/L now (`ld.lld: error: undefined symbol: link_error1`).
The default identity is unaffected. Reduced:

```c
/* --compiler-identity=gcc --opt=bcc -o t: "undefined symbol: link_error".
   Links with the Clang identity, with -fno-trapping-math, with
   gcc 13.3 -O2 (which folds the test away under its default
   -ftrapping-math) and with clang -O2. */
extern void link_error (void);
void test5 (float x, float y)
{
  if (__builtin_isunordered (x, y) || (x >= y) || (x < y))
    ;
  else
    link_error ();
}
int main (void) { test5 (0, 0); test5 (1, 2); return 0; }
```

`--emit=ir` shows the cause: the optimizer combines `x >= y || x < y` into
one `fcmp.f32 signaling ord` and keeps it, with the call, behind the
`fcmp uno` branch. Before #507 the comparisons were quiet and the `ord`
after a false `uno` folded to true. `--emit=ir` of the reduced program
keeps the call with the binary of #507's head (`642b2ed89`) and not with
those of `ff00af16c` (`main` before #507) or #506's head (`693ccda44`), so
#507 alone causes it. It is the difference `middle-end.md` records under
"Signaling floating comparisons" (GCC merges `isunordered (x, y) || x < y`
into one quiet comparison; bcc leaves two comparisons and a branch): the
second comparison runs only for ordered operands, where it cannot raise,
so folding it would be sound. It is a missed fold, not wrong code: the
program never calls `link_error1`, and both unoptimized arms and the
interpreter's optimized arm pass.

The test itself relies on more than this fold. Built with `gcc -O2` and
without the `-fno-trapping-math` that its `.x` file adds, it fails to link
too, on `link_error0` (tests 1 to 3, which GCC does not fold under trapping
math and bcc does). With `-fno-trapping-math`
(`Module::signaling_compares_trap`), bcc builds and runs it in A1 and B1.

## Commands

```sh
cargo build                                   # dev profile, main at 1d5c04dd2
d=build/scratch.survey1212                    # binary in $d/bin, runs.sh, tools/
bash $d/runs.sh                               # the six runs below, one after another
```

`runs.sh` holds the 2026-12-11 commands with the binary and output
changed, each run niced in its own 6 GiB scope:

```sh
c=build/scratch.r49tBb/corpus/gcc-15.2.0      # the December corpus, unchanged
run() { name=$1; shift; systemd-run --user --scope -q -p MemoryMax=6G -- nice -n 10 \
    python3 scripts/run_gcc_torture_execute.py \
    --source "$c" --bcc "$d/bin/bcc-rust-1d5c04dd2" \
    --output "$d/execute-$name" --output-anywhere \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "$@"; }
run top                                                       # top level, default (Clang) identity
run top-gcc --bcc-option=--compiler-identity=gcc              # top level, GCC identity
run rec --recursive                                           # with ieee/ and builtins/
run rec-gcc --recursive --bcc-option=--compiler-identity=gcc  # the same, GCC identity
# gcc.dg: the 2026-12-11 selection lists, arms A0 and B0, GCC identity
g=build/scratch.M0ECQg/dg/gcc-15.2.0/gcc/testsuite/gcc.dg
args=(); while read -r f; do args+=(--match "$f"); done < <(cat $d/dg-top.list $d/dg-torture.list)
python3 scripts/run_gcc_torture_execute.py --source "$g" --recursive \
    --bcc "$d/bin/bcc-rust-1d5c04dd2" --output "$d/dg-run" --output-anywhere \
    --arms A0,B0 --bcc-option=--compiler-identity=gcc \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "${args[@]}"
# dfp: the harness of #497 and #500, GCC identity, six arms
t=build/scratch.decfloat/dfp/gcc-15.2.0/gcc/testsuite
python3 build/scratch.decenv/run_dfp.py "$d/bin/bcc-rust-1d5c04dd2" "$d/dfp" \
    "$t/gcc.dg/dfp" "$t/c-c++-common/dfp"
python3 $d/tools/compare-m0.py build/scratch.M0ECQg/execute-top $d/execute-top   # and the other three
python3 $d/tools/count.py build/scratch.sigcmp/sig-after2/results.jsonl $d/dg-run/results.jsonl
```

Four workers and a 60-second deadline per compiler or program process, as
on 2026-12-11; no process reached it. Elapsed times: 388 s, 234 s, 282 s
and 293 s for the four torture runs (243 s, 277 s, 289 s and 197 s on
2026-12-11), 1,337 s for the `gcc.dg` run (about 18 minutes of selecting
2,124 `--match` patterns, then a 246-second survey) and 40 s for `dfp`.
Every torture and `gcc.dg` run exits 1, as before, because wrong results and
arm disagreements remain in the raw output.

## Counts per arm

Each cell is the count now, with the 2026-12-11 count in parentheses where
it differs.

Top-level `execute/*.c`, 1,677 sources, default identity (`execute-top`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1539 (1538) | 1537 (1536) | 1588 | 1581 | 1588 | 1582 |
| frontend-error | 80 | 80 | 80 | 80 | 80 | 80 |
| interpreter-trap | 49 (50) | 45 (46) | 0 | 0 | 0 | 0 |
| wrong-result | 9 | 15 | 9 | 16 | 9 | 15 |
| link-error | 0 | 0 | 0 | 0 | 0 | 0 |

No top-level source is a lowering, ABI or native refusal, and no source of
any of the four runs is a compiler crash or a timeout in any arm, as on
2026-12-11 (the recursive runs' one lowering refusal is `builtins/uabs-3`,
B2). 1,533 sources
pass in all six arms (1,532) and 1,581 in all four native arms (1,581); 56
have an arm disagreement (57).

Top level with `--compiler-identity=gcc` (`execute-top-gcc`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1622 (1621) | 1620 (1619) | 1673 | 1666 | 1674 | 1668 |
| frontend-error | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 51 (52) | 47 (48) | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 1 | 1 | 0 | 0 |

1,615 sources pass in all six arms (1,614) and 1,666 in all four native arms
(1,666); 59 have an arm disagreement (60).

Recursive run, 1,890 sources, default identity (`execute-rec`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1608 (1607) | 1606 (1605) | 1656 | 1649 | 1656 | 1650 |
| frontend-error | 84 | 86 | 84 | 86 | 84 | 86 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 188 (189) | 182 (183) | 0 | 0 | 0 | 0 |
| wrong-result | 9 | 15 | 9 | 16 | 9 | 15 |
| link-error | 0 | 0 | 140 | 138 | 140 | 138 |

1,601 sources pass in all six arms (1,600) and 1,649 in all four native arms
(1,649). `ieee/` passes 69 / 69 / 68 / 68 / 68 / 68, as on 2026-12-11.

Recursive run with `--compiler-identity=gcc` (`execute-rec-gcc`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1691 (1690) | 1689 (1688) | 1741 | 1733 (1734) | 1742 | 1735 (1736) |
| frontend-error | 1 | 3 | 1 | 3 | 1 | 3 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 194 (195) | 188 (189) | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 145 | 144 (143) | 144 | 143 (142) |

1,682 sources pass in all six arms (1,682) and 1,733 in all four native arms
(1,734): `alias-4` gained the interpreter arms and `ieee/compare-fp-3` lost
A1 and B1. `ieee/` passes 69 / 69 / 68 / 67 / 68 / 67 under the GCC
identity (69 / 69 / 68 / 68 / 68 / 68 on 2026-12-11).

## Changes since 2026-12-11

`compare-m0.py OLD NEW` (the 2026-12-11 record's `compare.py`) lists every
source whose six-arm signature changed and flags any arm that passed before
and does not now. Signatures are I0/I1/A0/A1/B0/B1 with P pass, T
interpreter trap, L link error.

| Source | 2026-12-11 | Now | Runs | Cause |
| --- | --- | --- | --- | --- |
| alias-4 | T/T/P/P/P/P | all pass | all four | #498: the interpreter enters `main (int)` with its arguments |
| ieee/compare-fp-3 | all pass | P/P/P/L/P/L | `rec-gcc` | **regression**, #507 (above) |

A second script compared the failure message of every arm that fails in
both runs, with paths and addresses normalized: none changed in any of the
four runs, so each remaining failure fails for the reason the 2026-12-11
triage gives.

## Remaining failures

The 2026-12-11 triage still holds source for source, minus `alias-4` (its
row "`main (int)` with a GNU alias" is gone) and plus `ieee/compare-fp-3`.
Under the GCC identity, the 62 top-level sources that do not pass in all six
arms are:

| Signature | Sources | Cause (2026-12-11 triage) |
| --- | ---: | --- |
| T/T/P/P/P/P | 46 | the interpreter reports undefined behaviour (signed overflow, pointers outside their object, uninitialized reads, calls that do not match an old-style definition, `memcpy (p, p, n)`, division by zero), cannot run inline assembly, or meets a nested function's `longjmp` (group (a)) |
| P/W/P/W/P/W | 6 | B3: folds GCC performs when `__OPTIMIZE__` is defined (`20030125-1`, `990208-1`, `fprintf-chk-1`, `printf-chk-1`, `vfprintf-chk-1`, `vprintf-chk-1`) |
| T/P/P/P/P/P | 4 | signed overflow or an uninitialized read the optimized interpreter no longer reaches (`20090527-1`, `arith-rand`, `arith-rand-ll`, `loop-3b`) |
| W/W/W/W/W/W | 2 | `20021127-1` (redefines `llabs`), `eeprof-1` (`-finstrument-functions`) |
| T/T/P/W/P/P | 1 | `20010122-1`: `__builtin_return_address (1)` without frame pointers in LLVM's `-O2` code |
| F/F/F/F/F/F | 1 | `pr117432`: C23 `va_start (ap)`; passes with `-std=gnu23` (GCC 15 defaults to it, bcc to `gnu17`) |
| P/P/L/L/P/P | 1 | `pr51447`: LLVM cannot reserve `%rbx` for a global register variable |
| W/W/P/P/P/P | 1 | `pr64242`: compares the stack pointer with `alloca (0)` results, which are distinct interpreter allocations |

Under the default identity, 144 top-level sources do not pass in all six
arms: these 62, five of which are front-end errors there (`20061220-1`,
`nestfunc-3`, `nestfunc-6`, `pr51447`, and `pr117432` as under the GCC
identity), and 82 that pass under the GCC
identity, all in group (a) of the 2026-12-11 record: 75 front-end errors
(nested functions, `-fpermissive`, variably modified members, the GCC-only
extensions), six wrong results (wide bit-fields, `scalar_storage_order`
ignored as Clang ignores it) and `20031003-1` (an out-of-range conversion
GCC folds).

The bcc items of the 2026-12-11 record:

| | Cause | Status now |
| --- | --- | --- |
| B2 | C2y's `__builtin_uabs` family, accepted by semantic analysis and refused by lowering ("a builtin this compiler does not know") | Open: the reproducer in the 2026-12-11 record still fails, also with `-std=c2y`; `builtins/uabs-3` is still a lowering refusal |
| B3 | Six folds GCC's tests demand when `__OPTIMIZE__` is defined | Open, unchanged |
| B13 | Native `ifunc` | **Fixed** (#499): `attr-ifunc-1`, `-3`, `-4`, `-5` pass in both `gcc.dg` arms |
| B14 | `wb` and `uwb` constants before C23 | **Fixed** (#499): the seven tests pass |
| B15 | `0x0'e-0xe` lexed as one preprocessing number | **Fixed** (#499) |
| B16 | `alignas (0)` without a declarator | **Fixed** (#499) |
| B17 | C23 `unreachable` in `<stddef.h>` | **Fixed** (#499) |
| B18 | Internal errors in `typename-vla-5`, `-6` and `pr106465` | **Fixed** (#499), with `typename-vla-3` and `-4` |
| B19 | `isunordered (x, y) || x >= y || x < y` is no longer folded under the GCC identity (above) | New, from #507; the fold the `middle-end.md` section names |

No arm of any run crashed the compiler, and no failure was traced to wrong
code generated for a conforming program. As on 2026-12-11, that is a
statement about the failures only: a passing test exits with status 0,
which does not establish that it was compiled correctly.

## `gcc.dg` run tests

The 2,117 applicable sources of the 2026-12-11 record, with its runner,
lists and options (the nine tests for other architectures it leaves out
are excluded here too). The counts and triage continue the running table
of [the `gcc.dg` failure record](gcc-dg-failures-2026-12-12.md), whose
section "Rerun on `main` at `1d5c04dd2`" has the details.

| | Sources | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: | ---: |
| `gcc.dg` | 1,104 | 979 (937) | 980 (934) | 979 (933) |
| `gcc.dg/torture` | 1,013 | 969 (931) | 970 (932) | 969 (931) |
| Total | 2,117 | 1,948 (1,868) | 1,950 (1,866) | 1,948 (1,864) |

All 84 changes since 2026-12-11 are fail → pass in both arms: #499 19, #497
4, #502 25, #504 12, #505 2, #507 14 and #506 8. The two arms differ on
two tests, as before: `atomic-store-6` (B0 links libatomic) and
`torture/bfloat16-builtin-issignaling-1` (B0 passes; the test needs
`-fsignaling-nans`).

## Decimal floating point run tests

GCC 15.2's `gcc.dg/dfp` and `c-c++-common/dfp` run tests that host GCC 13.3
builds and passes (80 of 119: 37 do not build with it and 2 fail with it),
under the GCC identity:

| Binary | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `518120661` (2026-12-11; after #493) | 59 | 59 | 63 | 63 | 63 | 63 |
| `1d5c04dd2` (now) | 79 | 79 | 80 | 80 | 80 | 80 |

The first row is #497's baseline as `language-standards.md` ("Decimal
floating types") records it; that binary can no longer build executables,
as the worktree that held its bundled Clang is gone. The one failure now is
`convert-dfp-round-thread.c` in the interpreter, which creates threads the
interpreter does not run (it stops at `pthread_barrier_init`), as #500
recorded. The per-test results match #500's run (`scratch.decenv/dfp-after.txt`)
line for line.

## What was checked and how

- The counts come from each run's `results.jsonl`, by the 2026-12-11
  record's `compare.py` (here `tools/compare-m0.py`) for the torture runs
  and by `tools/count.py` for `gcc.dg`. Both list every per-test change and
  flag any arm that passed before and does not now.
- The regression was reduced by hand and checked with `--emit=ir` against
  the binaries of `ff00af16c`, `693ccda44` (#506) and `642b2ed89` (#507),
  and built with host `gcc` 13.3 and the pinned Clang at `-O2`.
- `alias-4`'s cause is #498's interpreter `main` forms; the `gcc.dg`
  attribution walks the per-PR runs in `build/scratch.dg2`, `scratch.sf4`
  and `scratch.sigcmp`.
- Not checked: `builtins/` under its real multi-file harness, flags from
  `.x` files and DejaGnu target selectors, and targets other than
  `x86_64-unknown-linux-gnu`.

The runs, scripts and reproducers are in `build/scratch.survey1212`.
