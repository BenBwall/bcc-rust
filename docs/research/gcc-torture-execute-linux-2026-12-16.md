Research date: 2026-12-16.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
in all six arms of `scripts/run_gcc_torture_execute.py`, with the corpus,
deadline and options of the [2026-12-14 record](gcc-torture-execute-linux-2026-12-14.md),
which this record supersedes, so every count compares one for one: top level
and recursive, under the default (Clang) identity and under
`--compiler-identity=gcc`, and once more recursively under the GCC identity
with `--x-file-options`. The same binary also ran the `gcc.dg` and
`gcc.dg/torture` `dg-do run` tests with `scripts/run_gcc_dg_execute.py` (GCC
identity) without its fidelity flags on arms A0 and B0 and with all three
on arms A0, B0, A1 and B1; GCC's decimal floating point run tests in all six
arms; and GCC's `execute` tests through the WebAssembly back end
(`scripts/wasm/survey_torture.py`) under both identities.

The compiler is the **dev-profile** (unoptimized, `cargo build`) binary of
`main` at `13469eb03`. The 2026-12-14 record measured `5182d6a62`; between
them landed #521 (that record), #519 (processor-time complexity tests,
atomic complex objects, the MSVC claim by personality), #522 (small fixes 7:
the strict-aliasing options, `-funsigned-bitfields`, read-modify-write on
packed atomics, structure results as sibling calls), #523 (dynamic rounding
modes: `-frounding-math`, `FENV_ACCESS`, `<fenv.h>` in the interpreter),
#524 (the unwind-table options on both x86 back ends), #525 (C23
`FENV_ROUND` and software types in directed modes), #526 (`-fexceptions`:
cleanups while an exception unwinds, on the LLVM back end and in the
interpreter), #527 (landing pads on the native back end, a restricted
`-fnon-call-exceptions`, `nothrow`), #529 (the compile-time audit's three
fixes) and #528 (the third differential sweep and its five fixes). Host:
Linux 6.8.0 x86-64, 8 CPUs shared with other agents' builds; host `gcc`
13.3.0 and the pinned `target/llvm/bin/clang` 23.1.5 are the reference
compilers, Node 26.13.1 runs the WebAssembly programs.

**One bug found, no regression.** No torture, `gcc.dg` or `dfp` source passes
in fewer arms than on 2026-12-14, and every arm that failed then fails now
with the same message. Two WebAssembly tests under each identity reached
the script's 20-second compile deadline under load and pass when rerun
(below). The survey's triage found one front-end bug, present already in
the 2026-12-12 binary, and runner options that keep five `gcc.dg` tests
failing:

- **C89 implicit `int` in a member declaration.** bcc refuses a structure
  or union member whose specifiers are only qualifiers or attributes, in
  every language mode ("missing type specifier"), where C89 §3.5.2 (ANSI
  X3.159-1989, p. 60: "int, signed, signed int, or no type specifiers")
  takes it as `int`, as GCC 13.3 (`-std=gnu89`) and Clang 23.1.5
  (`-std=c89 -pedantic`) do. bcc takes implicit `int` everywhere else
  (`const x;` and `static a;` at file scope compile). The binaries of
  2026-12-12 (`1d5c04dd2`) and 2026-12-14 (`5182d6a62`) refuse it too.
  Minimal reproducer (`bcc-rust -std=c89 -fsyntax-only`):

  ```c
  struct s { const a; };
  ```

  This, not `-funsigned-bitfields`, stops `gcc.dg/bitfld-9`
  (`__attribute__((dummy)) int0 : 1;` and `n int1 : 1;` where `n` is a
  `typedef` with implicit `int`); with the member written `int int0`, the
  test passes in all four `gcc.dg` arms when `-funsigned-bitfields
  -fsigned-char` are given and aborts without them.
- **Options the runners do not pass.** `run_gcc_torture_execute.py`, whose
  option list `run_gcc_dg_execute.py` shares, does not apply
  `-funsigned-bitfields`, `-fsigned-char` or `-fstrict-flex-arrays[=N]`,
  which bcc accepts. `gcc.dg/pr101836`, `pr101836_1`, `_2` and `_3` pass in
  A0, B0, A1 and B1 when their `-fstrict-flex-arrays` option is given by
  hand; `bitfld-9` needs `-funsigned-bitfields` and `-fsigned-char` as well
  as the fix above. This record changes no script, so the counts below are
  those of the runners as they are.

Under the GCC identity, **1,615** of the 1,677 top-level sources pass in all
six arms (1,615 on 2026-12-14) and **1,683** of the 1,890 sources of the
recursive run (1,683): the torture runs agree with 2026-12-14 test for test.
`gcc.dg` without the runner's flags: **1,987** of the 2,117 applicable tests
pass in both arms (1,977). With all three flags: 2,009, 2,011, 2,011 and
2,013 in A0, B0, A1 and B1, **2,006** in all four (1,996). Ten tests changed,
all fail → pass in every arm: the three `-frounding-math` tests (#523) and
seven `cleanup-*` tests of `-fexceptions` and `-fnon-call-exceptions`
(#526 and #527). `dfp`: 79, 79, 80, 80, 80 and 80 of 80, as on 2026-12-14.
WebAssembly: 1,481 of 1,677 under the Clang identity (1,480) and
1,547 under GCC's, as on 2026-12-14.

## Since 11 December

| | 2026-12-11 (`518120661`) | 2026-12-12 (`1d5c04dd2`) | 2026-12-14 (`5182d6a62`) | 2026-12-16 (`13469eb03`) |
| --- | ---: | ---: | ---: | ---: |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,532 | 1,533 | 1,533 | 1,533 |
| Torture top level, all six arms, GCC identity | 1,614 | 1,615 | 1,615 | 1,615 |
| Torture recursive, all six arms, Clang identity (of 1,890) | 1,600 | 1,601 | 1,601 | 1,601 |
| Torture recursive, all six arms, GCC identity | 1,682 | 1,682 | 1,683 | 1,683 |
| `ieee/`, GCC identity (of 69; I0/I1/A0/A1/B0/B1) | 69/69/68/68/68/68 | 69/69/68/67/68/67 | 69/69/68/68/68/68 | 69/69/68/68/68/68 |
| `gcc.dg`, no runner flags, A0 / B0 / both (of 2,117) | 1,868 / 1,866 / 1,864 | 1,948 / 1,950 / 1,948 | 1,977 / 1,979 / 1,977 | 1,987 / 1,989 / 1,987 |
| `gcc.dg`, all three flags, A0 / B0 / A1 / B1 / all four | not run | 1,971 / 1,971 / 1,969 / 1,970 / 1,965 | 1,999 / 2,001 / 2,001 / 2,003 / 1,996 | 2,009 / 2,011 / 2,011 / 2,013 / 2,006 |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 59/59/63/63/63/63 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 |
| WebAssembly torture, Clang / GCC identity (of 1,677) | not run | not run | 1,480 / 1,547 | 1,481 / 1,547 |

The 2026-12-11 `gcc.dg` and `dfp` rows are that record's; the 2026-12-12
all-flags row was measured by the 2026-12-14 record with the 2026-12-12
binary under that day's runner, and the WebAssembly survey was first run by
the second differential sweep on 2026-12-14
([record](differential-sweep-2026-12-14.md)). The 2026-12-16 WebAssembly
counts include the rerun of the two tests that timed out under load.

## Commands

```sh
cargo build                                   # dev profile, main at 13469eb03
d=build/scratch.survey1216                    # binary in $d/bin, runs.sh, tools/
bash $d/runs.sh                               # every run below, one after another
bash $d/attr.sh                               # the attribution reruns (below)
```

`runs.sh` is the 2026-12-14 record's `runs.sh` with the binary, worktree and
output changed; each run is niced in its own scope:

```sh
c=build/scratch.r49tBb/corpus/gcc-15.2.0      # the December corpus, unchanged
run() { name=$1; shift; systemd-run --user --scope -q -p MemoryMax=6G -- nice -n 10 \
    python3 scripts/run_gcc_torture_execute.py \
    --source "$c" --bcc "$d/bin/bcc-rust-13469eb03" \
    --output "$d/execute-$name" --output-anywhere \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "$@"; }
run top                                                       # top level, default (Clang) identity
run top-gcc --bcc-option=--compiler-identity=gcc              # top level, GCC identity
run rec --recursive                                           # with ieee/ and builtins/
run rec-gcc --recursive --bcc-option=--compiler-identity=gcc  # the same, GCC identity
run rec-gcc-x --recursive --bcc-option=--compiler-identity=gcc --x-file-options
# gcc.dg: the tracked runner, GCC identity, three workers
dg() { name=$1; shift; python3 scripts/run_gcc_dg_execute.py \
    --source build/scratch.M0ECQg/dg/gcc-15.2.0 --bcc "$d/bin/bcc-rust-13469eb03" \
    --bcc-option=--compiler-identity=gcc --target x86_64-unknown-linux-gnu \
    --output "$d/$name" --output-anywhere --jobs 3 --timeout 60 "$@"; }
dg dg-noflags --arms A0,B0
dg dg-all --arms A0,B0,A1,B1 --additional-sources --target-selectors --shouldfail
# dfp: the harness of #497 and #500, GCC identity, six arms
t=build/scratch.decfloat/dfp/gcc-15.2.0/gcc/testsuite
python3 build/scratch.decenv/run_dfp.py "$d/bin/bcc-rust-13469eb03" "$d/dfp" \
    "$t/gcc.dg/dfp" "$t/c-c++-common/dfp"
# WebAssembly: bin/bcc-clang and bin/bcc-gcc wrap the binary with each identity
for id in clang gcc; do python3 scripts/wasm/survey_torture.py --bcc "$d/bin/bcc-$id" \
    --source "$c/gcc/testsuite/gcc.c-torture/execute" --jobs 2 --json "$d/wasm-torture-$id.json"; done
# comparisons with the 2026-12-14 runs
o=build/scratch.survey1214
python3 $d/tools/compare-m0.py $o/execute-top $d/execute-top     # and the other four
python3 $d/tools/msgdiff.py $o/execute-top $d/execute-top        # failure messages
python3 $d/tools/optdiff.py $o/execute-top $d/execute-top        # options applied
python3 $d/tools/count.py $o/dg-noflags/results.jsonl $d/dg-noflags/results.jsonl
python3 $d/tools/count4.py $o/dg-all/results.jsonl $d/dg-all/results.jsonl
python3 $d/tools/dgmsgdiff.py $o/dg-all $d/dg-all                # gcc.dg failure messages
python3 $d/tools/wasmdiff.py $o/wasm-torture-clang.json $d/wasm-torture-clang.json
```

Four workers and a 60-second deadline per compiler or program process for
the torture runs, three for `gcc.dg`, as before; no process reached the
deadline (the slowest compile took 23 s, the slowest program 5 s), and no
arm crashed the compiler. Elapsed times: 373 s, 420 s, 496 s, 425 s and
598 s for the five torture runs, 403 s and 752 s for the two `gcc.dg` runs,
89 s for `dfp`, and 1,682 s and 1,211 s for the two WebAssembly
runs; the machine's load average was 7 to 13 throughout, against which no
time here is a measurement of the compiler. Every torture and `gcc.dg` run
exits 1, as before, because wrong results and arm disagreements remain in
the raw output.

## Counts per arm

Every torture count equals the 2026-12-14 record's, arm for arm and class
for class; `compare-m0.py` finds no source whose six-arm signature changed
in any of the five runs, and `msgdiff.py` no failing arm whose status,
message (paths normalized) or program exit status changed (646, 138, 1,512,
1,006 and 1,004 failing arms).

Top-level `execute/*.c`, 1,677 sources, default identity (`execute-top`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1539 | 1538 | 1588 | 1581 | 1588 | 1582 |
| frontend-error | 80 | 80 | 80 | 80 | 80 | 80 |
| interpreter-trap | 49 | 44 | 0 | 0 | 0 | 0 |
| wrong-result | 9 | 15 | 9 | 16 | 9 | 15 |

1,533 sources pass in all six arms and 1,581 in all four native arms; 56
have an arm disagreement.

Top level with `--compiler-identity=gcc` (`execute-top-gcc`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1622 | 1621 | 1673 | 1666 | 1674 | 1668 |
| frontend-error | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 51 | 46 | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 1 | 1 | 0 | 0 |

1,615 sources pass in all six arms and 1,666 in all four native arms; 59
have an arm disagreement.

Recursive run, 1,890 sources, default identity (`execute-rec`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1608 | 1607 | 1656 | 1650 | 1656 | 1651 |
| frontend-error | 84 | 86 | 84 | 86 | 84 | 86 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 188 | 181 | 0 | 0 | 0 | 0 |
| wrong-result | 9 | 15 | 9 | 16 | 9 | 15 |
| link-error | 0 | 0 | 140 | 137 | 140 | 137 |

1,601 sources pass in all six arms and 1,649 in all four native arms.
`ieee/` passes 69 / 69 / 68 / 69 / 68 / 69.

Recursive run with `--compiler-identity=gcc` (`execute-rec-gcc`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1691 | 1690 | 1741 | 1734 | 1742 | 1736 |
| frontend-error | 1 | 3 | 1 | 3 | 1 | 3 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 194 | 187 | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 145 | 143 | 144 | 142 |

1,683 sources pass in all six arms and 1,734 in all four native arms; 203
have an arm disagreement. `ieee/` passes 69 / 69 / 68 / 68 / 68 / 68.

With `--x-file-options` (`execute-rec-gcc-x`) the run again differs from
`execute-rec-gcc` only in `ieee/fp-cmp-7`, which links in A1 and B1 under
its `.x` file's `-fno-trapping-math` (A1 1,735, B1 1,737; `ieee/` 69 / 69 /
68 / 69 / 68 / 69); all-six and all-native counts stay 1,683 and 1,734.

### Options the runner now applies

The runner applies `-fexceptions`, `-fnon-call-exceptions` and
`-frounding-math` (with their `-fno-` forms) since #523, #526 and #527, each
with the compiler change that made bcc take the option. `optdiff.py` lists
every source whose applied options changed. In the torture runs it is one:
`20101011-1` now gets its `-fnon-call-exceptions` and keeps its outcome
(T/T/P/P/P/P: the interpreters stop at its `0 / 0` as undefined behaviour,
and the compiled programs pass). In `gcc.dg` it is the
ten tests of the next section and eight that passed already
(`pr110755`, `pr116891` and five `torture/fp-int-convert-*timode*` tests
with `-frounding-math`, `torture/pr110556` with `-fnon-call-exceptions`),
which still pass in every arm.

## `gcc.dg` run tests

The 2,117 applicable sources, selected by `scripts/run_gcc_dg_execute.py`.
The counts and triage continue the running table of
[the `gcc.dg` failure record](gcc-dg-failures-2026-12-12.md), whose section
"Rerun on `main` at `13469eb03` (2026-12-16)" has the details.

| Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | ---: | ---: | ---: | ---: | ---: |
| none | 1,987 (1,977) | 1,989 (1,979) | | | 1,987 (1,977) |
| all three | 2,009 (1,999) | 2,011 (2,001) | 2,011 (2,001) | 2,013 (2,003) | 2,006 (1,996) |

The same ten tests change in both runs, fail → pass in every arm, and no
other test changes class or message (`dgmsgdiff.py`: 258 and 424 failing
arms in both runs, none different):

| PR | Tests | Before |
| --- | --- | --- |
| #523 | `torture/fp-double-convert-float-1`, `torture/fp-uint64-convert-double-1`, `-2` | wrong result in every arm |
| #526 (A0, A1) and #527 (B0, B1) | `cleanup-5`, `cleanup-12`, `cleanup-13` (`-fexceptions`) | front-end error: "cannot find header `unwind.h`" |
| #527 | `cleanup-8`, `-9`, `-10`, `-11` (`-fexceptions -fnon-call-exceptions`) | the same |

Each of these needs both halves, which landed together in the PR named.
Run under the 2026-12-14 runner (`$d/oldrunner`, which drops the option as
one bcc lacks), today's binary gives a wrong result in every arm for all
ten: the cleanups do not run without `-fexceptions`, and the conversions
round to nearest without `-frounding-math`. Under today's runner, the
2026-12-14 binary stops at the option ("unexpected argument"). The kept
binaries of the PRs (`attr.sh`, under today's runner) place each test:
#523's (`build/scratch.round/bcc-rust-pr523`) passes the three
conversions in all four arms; #526's (`build/scratch.eh/bcc-rust-pr526`)
passes `cleanup-5`, `-12` and `-13` in A0 and A1 and refuses B0 and B1
("the native back end does not emit landing pads yet"), and still refuses
`-fnon-call-exceptions`, so `cleanup-8` to `-11` and the native arms are
#527's. #525's binary gives #523's results.

111 tests fail in at least one arm (121): by arm, 48 are wrong results in
all four arms, 34 front-end errors in all four, 17 link errors in all four,
2 lowering refusals in all four, and 10 differ by arm, the 2026-12-14
record's ten. The failure record's new section classifies each.

## Decimal floating point run tests

GCC 15.2's `gcc.dg/dfp` and `c-c++-common/dfp` run tests that host GCC 13.3
builds and passes (80 of 119), under the GCC identity:

| Binary | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `518120661` (2026-12-11; after #493) | 59 | 59 | 63 | 63 | 63 | 63 |
| `1d5c04dd2` (2026-12-12) | 79 | 79 | 80 | 80 | 80 | 80 |
| `5182d6a62` (2026-12-14) | 79 | 79 | 80 | 80 | 80 | 80 |
| `13469eb03` (now) | 79 | 79 | 80 | 80 | 80 | 80 |

The per-test results match the 2026-12-14 run line for line; the one
failure is still `convert-dfp-round-thread.c` in the interpreter, which
creates threads the interpreter does not run.

## WebAssembly

GCC 15.2's 1,677 top-level `execute` sources through the WebAssembly back
end (`--target=wasm32-wasip1 -o test.wasm`, run under Node's WASI by
`scripts/wasm/run.mjs`; no optimizer, the script's flag subset of each
test's `dg-options`, a 20-second deadline per process):

| Class | Clang identity | GCC identity |
| --- | ---: | ---: |
| pass | 1,481 (1,480) | 1,547 |
| frontend-error | 102 (103) | 25 |
| wasm-unsupported | 77 | 85 |
| lowering-unsupported | 4 | 12 |
| wrong-result | 11 | 6 |
| undefined-symbol | 2 | 2 |

Under the Clang identity, `pr61673` and `pr61682` reached the script's
20-second compile deadline in the full run, while the machine's load average
was above 10. Compiled alone they take 1.4 s each (2.3 s with the
2026-12-14 binary), and the script run over the two alone
(`$d/wasm-rerun`) passes both; the table counts them as passing.
Under the GCC identity, `pr58640` and `pr58662` did the same (1.6 s and
1.8 s alone, 1.6 s and 1.4 s with the 2026-12-14 binary) and pass when
rerun.
The one change under the Clang identity is `20101011-1`, front-end error →
pass: the script passes the test's `-fnon-call-exceptions`, which bcc takes
since #527 and which the 2026-12-14 binary refused as an unknown argument;
under Clang's identity the WebAssembly back end ignores it, as Clang does.
Under the GCC identity the test stays a front-end error, now "-fnon-call-exceptions
is not supported for WebAssembly targets" instead of the unknown argument.
Every other test has the 2026-12-14 class; the refusals and wrong results
are those that record lists.

## Remaining failures

The 2026-12-14 triage holds source for source in every torture run. Under
the GCC identity, the 62 top-level sources that do not pass in all six arms
are:

| Signature | Sources | Cause (2026-12-11 triage) |
| --- | ---: | --- |
| T/T/P/P/P/P | 45 | the interpreter reports undefined behaviour (signed overflow, pointers outside their object, uninitialized reads, calls that do not match an old-style definition, `memcpy (p, p, n)`, division by zero), cannot run inline assembly, or meets a nested function's `longjmp` (group (a)) |
| P/W/P/W/P/W | 6 | B3: folds GCC performs when `__OPTIMIZE__` is defined (`20030125-1`, `990208-1`, `fprintf-chk-1`, `printf-chk-1`, `vfprintf-chk-1`, `vprintf-chk-1`) |
| T/P/P/P/P/P | 5 | signed overflow, an uninitialized read or a pointer outside its object that the optimized interpreter no longer reaches (`20090527-1`, `arith-rand`, `arith-rand-ll`, `loop-3b`, `ptr-arith-1`) |
| W/W/W/W/W/W | 2 | `20021127-1` (redefines `llabs`), `eeprof-1` (`-finstrument-functions`) |
| T/T/P/W/P/P | 1 | `20010122-1`: `__builtin_return_address (1)` without frame pointers in LLVM's `-O2` code |
| F/F/F/F/F/F | 1 | `pr117432`: C23 `va_start (ap)`; passes with `-std=gnu23` (GCC 15 defaults to it, bcc to `gnu17`) |
| P/P/L/L/P/P | 1 | `pr51447`: LLVM cannot reserve `%rbx` for a global register variable |
| W/W/P/P/P/P | 1 | `pr64242`: compares the stack pointer with `alloca (0)` results, which are distinct interpreter allocations |

Under the default identity, 144 top-level sources do not pass in all six
arms: these 62, five of which are front-end errors there, and the 82 group
(a) sources that pass under the GCC identity (75 front-end errors for nested
functions, `-fpermissive`, variably modified members and the GCC-only
extensions, six wrong results for wide bit-fields and
`scalar_storage_order`, and `20031003-1`). In the recursive GCC-identity
run, the further failures are the 141 `builtins/` sources the runner builds
without their multi-file harness (T/T/L/L/L/L), `builtins/lib/bfill` and
`bzero` (harness files, not tests), `builtins/uabs-3` (B2), and
`ieee/fp-cmp-7` without its `.x` flag.

The bcc items of the earlier records that are still open:

| | Cause | Status now |
| --- | --- | --- |
| B2 | C2y's `__builtin_uabs` family, accepted by semantic analysis and refused by lowering ("a builtin this compiler does not know") | Open: `builtins/uabs-3` is a lowering refusal in every arm, with and without its `.x` file's `-std=c2y`; `__builtin_uabs (-3)` alone is refused the same way |
| B3 | Six folds GCC's tests demand when `__OPTIMIZE__` is defined | Open, unchanged |

Nothing new appeared: no arm of any run crashed the compiler, and no failure
was traced to wrong code generated for a conforming program. As before,
that is a statement about the failures only: a passing test exits with
status 0, which does not establish that it was compiled correctly.

## What was checked and how

- The torture counts come from each run's `results.jsonl`, by the 2026-12-12
  record's `compare-m0.py`; `msgdiff.py` compares the failure message and
  program exit status of every arm failing in both runs, paths normalized,
  and `optdiff.py` lists the sources whose applied options changed. The
  `gcc.dg` counts come from `count.py` (A0, B0) and `count4.py` (four arms),
  which list every per-test change and flag any arm that passed before and
  does not now; `dgmsgdiff.py` compares the failing arms' messages;
  `wasmdiff.py` does the same for the WebAssembly runs.
- Each change was traced to its PR with the PRs' kept binaries
  (`build/scratch.round`, `fenvround`, `eh`) under today's runner, and with
  today's binary under the 2026-12-14 runner. The PRs' binaries look for
  their bundled Clang in their deleted worktrees; symbolic links from those
  paths to the same pinned LLVM 23.1.5 let them link, and were removed after
  the runs.
- The open items listed in `language-standards.md` were each compiled with
  this binary under the GCC identity on the LLVM and native back ends and in
  the interpreter before being kept.
- Not checked: `builtins/` under its real multi-file harness, DejaGnu's
  `dg-require-effective-target`, `dg-skip-if` and default `gcc.dg` flags,
  and targets other than `x86_64-unknown-linux-gnu` and `wasm32-wasip1`.

The runs' result files, scripts and binary are in `build/scratch.survey1216`
(the test executables were deleted after the runs).
