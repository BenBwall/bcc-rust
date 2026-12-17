Research date: 2026-12-17.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
in all six arms of `scripts/run_gcc_torture_execute.py`, with the corpus,
deadline and options of the [2026-12-16 record](gcc-torture-execute-linux-2026-12-16.md),
which this record supersedes, so every count compares one for one: top level
and recursive, under the default (Clang) identity and under
`--compiler-identity=gcc`, and once more recursively under the GCC identity
with `--x-file-options`. The same binary also ran the `gcc.dg` and
`gcc.dg/torture` `dg-do run` tests with `scripts/run_gcc_dg_execute.py` (GCC
identity) without its fidelity flags on arms A0 and B0, with all three on
arms A0, B0, A1 and B1, and with all three and `--implemented-options`
(#532's option list, `scripts/gcc_survey_options.list`); GCC's decimal
floating point run tests in all six arms; and GCC's `execute` tests through
the WebAssembly back end (`scripts/wasm/survey_torture.py`) under both
identities. Two follow-up checks of #534 ran on the same binary: the
GCC-identity differential (`scripts/gcc_identity_differential.py`) and the
malformed-input sweep (`scripts/malformed_input_sweep.py`).

The compiler is the **dev-profile** (unoptimized, `cargo build`) binary of
`main` at `e9c75d604`. The 2026-12-16 record measured `13469eb03`; between
them landed #531 (that record), #530 (performance follow-ups), #532 (small
fixes 8: C89 implicit `int` members, the runners' `--implemented-options`,
calls of inline-only functions under `--opt=bcc`), #533 (`-fsplit-stack` on
both back ends), #535 (the conformance campaign's ABI, layout and lexing
fixes) and #534 (the malformed-input sweep's 26 fixes). Host: Linux 6.8.0
x86-64, 8 CPUs shared with other agents' builds; host `gcc` 13.3.0 and the
pinned `target/llvm/bin/clang` 23.1.5 are the reference compilers, Node
26.13.1 runs the WebAssembly programs.

**No regression.** No torture, `gcc.dg`, `dfp` or WebAssembly source passes in
fewer arms than on 2026-12-16 under the same runner, and every failing arm
fails with the same message, except the ones #532 and #533 changed on
purpose (below). The GCC-identity differential found nothing in 1,600
programs, and the malformed-input sweep found only the classes #534's
record leaves open. The survey's triage then fixed two option clusters in
this branch:

- **`-finstrument-functions`** (torture `eeprof-1`, `gcc.dg/20001117-1`):
  each function calls `__cyg_profile_func_enter` and
  `__cyg_profile_func_exit`, which lowering writes, so both back ends and
  the interpreter run them ([middle-end.md](../../middle-end.md), "Function
  instrumentation").
- **`-fshort-enums`** (`gcc.dg/torture/pr71598-2`): every enumeration without a
  fixed underlying type takes the smallest type its range fits, as GNU
  `packed` makes one do.

Both options were refused before ("unexpected argument"). The runners pass
them under `--implemented-options` (the list names them now), so the
counts of the older countings do not move; with it, `eeprof-1` passes in
all six arms under both identities and `pr71598-2` in all four `gcc.dg`
arms.

## Since 11 December

| | 2026-12-11 (`518120661`) | 2026-12-12 (`1d5c04dd2`) | 2026-12-14 (`5182d6a62`) | 2026-12-16 (`13469eb03`) | 2026-12-17 (`e9c75d604`) | this branch |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Torture top level, all six arms, Clang identity (of 1,677) | 1,532 | 1,533 | 1,533 | 1,533 | 1,533 | 1,533 |
| the same with `--implemented-options` | | | | | 1,533 | 1,534 |
| Torture top level, all six arms, GCC identity | 1,614 | 1,615 | 1,615 | 1,615 | 1,615 | 1,615 |
| the same with `--implemented-options` | | | | | 1,615 | 1,616 |
| Torture recursive, all six arms, Clang identity (of 1,890) | 1,600 | 1,601 | 1,601 | 1,601 | 1,601 | not rerun |
| Torture recursive, all six arms, GCC identity | 1,682 | 1,682 | 1,683 | 1,683 | 1,683 | not rerun |
| `ieee/`, GCC identity (of 69; I0/I1/A0/A1/B0/B1) | 69/69/68/68/68/68 | 69/69/68/67/68/67 | 69/69/68/68/68/68 | 69/69/68/68/68/68 | 69/69/68/68/68/68 | not rerun |
| `gcc.dg`, no runner flags, A0 / B0 / both (of 2,117) | 1,868 / 1,866 / 1,864 | 1,948 / 1,950 / 1,948 | 1,977 / 1,979 / 1,977 | 1,987 / 1,989 / 1,987 | 1,987 / 1,989 / 1,987 | 1,987 / 1,989 / 1,987 |
| `gcc.dg`, all three flags, A0 / B0 / A1 / B1 / all four | not run | 1,971 / 1,971 / 1,969 / 1,970 / 1,965 | 1,999 / 2,001 / 2,001 / 2,003 / 1,996 | 2,009 / 2,011 / 2,011 / 2,013 / 2,006 | 2,009 / 2,011 / 2,016 / 2,018 / 2,006 | 2,009 / 2,011 / 2,016 / 2,018 / 2,006 |
| `gcc.dg`, all three flags and `--implemented-options` | | | | | 2,017 / 2,023 / 2,024 / 2,030 / 2,014 | 2,018 / 2,024 / 2,025 / 2,031 / 2,015 |
| `dfp`, I0/I1/A0/A1/B0/B1 (of 80) | 59/59/63/63/63/63 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | 79/79/80/80/80/80 | not rerun |
| WebAssembly torture, Clang / GCC identity (of 1,677) | not run | not run | 1,480 / 1,547 | 1,481 / 1,547 | 1,481 / 1,547 | 1,481 / 1,547 |

The branch column is measured with the branch's binary (`4fcae604f`, whose
code the later commits do not change) under the branch's runners. The
recursive torture runs, `ieee/` and `dfp` were not rerun on the branch: the
two options appear in no source of theirs but `eeprof-1`, which the
top-level runs cover, and the plain runs of the branch binary equal
`main`'s test for test (below). On WebAssembly `eeprof-1` stays a failure
under both identities: the target has no return addresses, so the option
is refused by name ("-finstrument-functions on this target") instead of
being an unknown argument.

## Commands

```sh
cargo build                                   # dev profile, main at e9c75d604
d=build/scratch.survey1217                    # binaries in $d/bin, runs.sh, after.sh, tools/
bash $d/runs.sh                               # every run on main, one after another
bash $d/after.sh                              # the runs after the fixes (below)
```

`runs.sh` is the 2026-12-16 record's `runs.sh` with the binary, worktree and
output changed, and one more `gcc.dg` run:

```sh
dg dg-impl --arms A0,B0,A1,B1 --additional-sources --target-selectors --shouldfail --implemented-options
```

That run read its option list from this branch's worktree, which already
named the two new options, so `main`'s binary was handed
`-finstrument-functions` for `20001117-1` and refused it. It was rerun as
`dg-impl-main` from an export of `main`'s `scripts/` (`$d/mainscripts`,
`git archive e9c75d604 scripts`), whose list is `main`'s own; the table and
everything below use that run. `after.sh` runs, one at a time:
`main`'s binary under `main`'s runners with `--implemented-options` at the
top level under both identities, and the branch binary under the branch's
runners at the top level under both identities with and without
`--implemented-options`, and the three `gcc.dg` countings.

```sh
# #534's checks on main's binary, two workers, 4 GB scope without swap
python3 scripts/gcc_identity_differential.py --bcc $B --output $d/diff-r1 --seed 1 --count 1000 --jobs 2
python3 scripts/gcc_identity_differential.py --bcc $B --output $d/diff-r2 --seed 1 --count 300 --jobs 2 --shapes r2
python3 scripts/gcc_identity_differential.py --bcc $B --output $d/diff-r3 --seed 1 --count 300 --jobs 2 --shapes r3
python3 scripts/malformed_input_sweep.py corpus --output $d/mcorpus --gcc-dg <gcc.dg> --generated 100
python3 scripts/malformed_input_sweep.py run --bcc $B --corpus $d/mcorpus --output $d/msweep \
    --seed 1 --count 20000 --jobs 2 --rss-cap-mb 1000     # in a 2.5 GB scope without swap
```

Four workers and a 60-second deadline per compiler or program process for
the torture runs, three for `gcc.dg`, as before; no process reached the
deadline, and no arm crashed the compiler. Elapsed times on `main`: 323 s,
292 s, 363 s, 640 s and 389 s for the five torture runs, 283 s, 644 s and
901 s for the three `gcc.dg` runs, 59 s for `dfp`, and 1,475 s and 1,321 s
for the two WebAssembly runs; the load average was 8 to 12 throughout,
against which no time here is a measurement of the compiler. Every torture
and `gcc.dg` run exits 1, as before, because wrong results and arm
disagreements remain in the raw output.

## Counts per arm on `main`

Every torture count equals the 2026-12-16 record's, arm for arm and class
for class: `compare-m0.py` finds no source whose six-arm signature changed
in any of the five runs, and `msgdiff.py` no failing arm whose status,
message (paths normalized) or program exit status changed (646, 138, 1,512,
1,006 and 1,004 failing arms). The per-arm tables of the 2026-12-16 record
therefore hold unchanged; the top level under the GCC identity is

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1622 | 1621 | 1673 | 1666 | 1674 | 1668 |
| frontend-error | 1 | 1 | 1 | 1 | 1 | 1 |
| interpreter-trap | 51 | 46 | 0 | 0 | 0 | 0 |
| wrong-result | 3 | 9 | 2 | 9 | 2 | 8 |
| link-error | 0 | 0 | 1 | 1 | 0 | 0 |

and under the default identity 1,539 / 1,538 / 1,588 / 1,581 / 1,588 /
1,582 pass. `--implemented-options` changes no torture result on `main`
(`top-impl-main`, `top-gcc-impl-main` equal `top`, `top-gcc` test for test):
the options it adds that `main` implements change nothing at the top level.

`dfp`: 79, 79, 80, 80, 80 and 80 of 80, each test with its 2026-12-16 result;
the failure is still `convert-dfp-round-thread.c` in the interpreter.
WebAssembly: 1,481 (Clang identity) and 1,547 (GCC identity); every test
has its 2026-12-16 class. The four tests that reached the 20-second compile
deadline under load on 2026-12-16 (`pr61673`, `pr61682`, `pr58640`,
`pr58662`), counted there as passing after a rerun, passed in the full run
this time.

## Status changes since 2026-12-16

Under the runners as they were on 2026-12-16 (no `--implemented-options`),
six `gcc.dg` tests changed, all from #532, and nothing else in any survey:

| PR | Tests | Change | Counting |
| --- | --- | --- | --- |
| #532 (inline-only calls under `--opt=bcc`) | `20031102-1`, `loop-2`, `pr27959`, `pr27959-2`, `pr48837` | link error → pass in A1 and B1; A0 and B0 still fail to link, as GCC's and Clang's `-O0` code does | all three flags |
| #532 (C89 implicit `int` members) | `bitfld-9` | front-end error ("missing type specifier") → wrong result in every arm, without the `-funsigned-bitfields -fsigned-char` the runner does not pass | both |

With `--implemented-options`, which #532 added (off by default) and which
has no 2026-12-16 run, `main` passes 2,017 / 2,023 / 2,024 / 2,030 in A0 /
B0 / A1 / B1 and 2,014 in all four, which are #533's own after-counts. Against
`main`'s all-flags run, the list changes these tests:

| PR | Tests | Change |
| --- | --- | --- |
| #532 | `bitfld-9` (`-funsigned-bitfields -fsigned-char`), `pr101836`, `pr101836_1`, `_2`, `_3` (`-fstrict-flex-arrays`) | wrong result → pass in every arm |
| #533 | `split-1`, `split-2`, `split-5`, `pr85388-1`, `pr85388-2` | wrong result (the option was dropped) → pass in every arm |
| #533 | `split-3`, `pr85388-3` | wrong result → pass in B0 and B1; refused by name in A0 and A1 ("-fsplit-stack cannot be given to a variadic function, which LLVM 23 cannot give a stack-limit check") |
| #533 | `split-6`, `pr85388-5` | pass → the same refusal in A0 and A1 (pass in B0 and B1): they passed only because the option was dropped |

The runner files a code-generation refusal as a link error ("cannot build
…"), so the four `-fsplit-stack` refusals appear in that class. #534 and
#535 change no survey result: their fixes are for malformed input, ABI
details of `_Atomic` and vector aggregates, and lexing in system headers,
none of which these tests reach.

## The checks #534 merged without

`scripts/gcc_identity_differential.py` on `main`'s binary: round one's
shapes, seeds 1-1,000, no finding (1,000 programs under the GCC identity and
543 under Clang's on bcc's eight arms, 529 against GCC 13.3), as #534's
branch run found; round two, seeds 1-300, no finding (300 and 282; 223
against GCC 13.3); round three, seeds 1-300, no finding (259 and 300; 118
against GCC 13.3). Round three logs 43 programs whose GCC-identity reference
refuses by name (41 `-fnon-call-exceptions` traps in a cleanup's scope, two
`-fnon-call-exceptions` beside LLVM's optimizer on A2 and A3), which the
script records and does not count as findings.

`scripts/malformed_input_sweep.py` on `main`'s binary over a fresh corpus
(the repository's fixtures, 100 generated programs per differential shape
set and GCC 15.2's `gcc.dg`), two workers, a 1,000 MB resident cap from the
first seed: 16,000 inputs (seeds 1 to 16,000, when the run reached its
two-hour limit), with 16,000 and 15,403 semantic runs under the Clang and
GCC identities and, for the 1,745 and 2,080 inputs each accepted, every
lowering mode and back end. No run ended by a signal, a panic, an internal
error, a verifier failure or an LLVM error. The 51 findings (38 memory, 13
timeouts) were these:

| Inputs | Finding | Assessment |
| --- | --- | --- |
| a file that includes itself (`pp:self-include`, also with recursive macros), 5 seeds | over 10 s in the semantic run or `--tokens` | #534's record, "Not bcc's, or left": no error limit. Seed 2,426 alone takes 30 s and 650 MB and writes 9,608 errors, where GCC 13.3 stops at its fatal missing include (0.24 s) and Clang at 20 errors (0.30 s) |
| `nesting:array-default` (2^18 dimensions) | over 10 s | #534's record: quadratic in GCC and Clang too |
| `nesting:macro-default`, 3 seeds | over the 1,000 MB cap | #534's record: quadratic argument pre-expansion, as in GCC and Clang |
| `nesting:*-default` of casts, statement expressions, `if`, braces, `while` and attributes (2^18 ± 1 levels), 16 seeds | 1,000 to 1,057 MB, just over the 1,000 MB cap | the recursive descent's frames at the 2^18 nesting limit, linear (`(int)` nested 32,768 / 65,536 / 131,072 times: 246 / 443 / 825 MB). 262,143 levels take 1,051 MB (casts) and 1,080 MB (statement expressions) on `main`, 1,052 and 1,081 MB on `13469eb03` and 1,049 and 1,078 MB on #534's base binary: not a regression. #534's own sweep used a 600 MB cap for its first 15,000 seeds and 1 GB after |

| `nesting:struct-default` under `--tokens` (seed 14,776, 3.6 MB) | over 10 s | 6.1 s alone, and 6.1 s with `13469eb03`: a linear listing of half a million tokens, timed out under load (#534's record: amplification) |
| `--emit=wat` of a mutated `gcc.dg/ipa/ipa-icf-27.c` (seed 14,782) | over 10 s | 1.5 s alone: the load average was about 12 |

So the follow-up checks found no regression, and nothing to fix in this
branch.

## The fixes

| Fix | Tests | Before | After |
| --- | --- | --- | --- |
| `-finstrument-functions` | torture `eeprof-1` | wrong result in every arm (the runner dropped the option, "unexpected argument" to bcc) | pass in all six arms under both identities with `--implemented-options` |
| | `gcc.dg/20001117-1` | pass without its option; front-end error with it | pass in all four arms with the option |
| `-fshort-enums` | `gcc.dg/torture/pr71598-2` | front-end error ("unexpected argument") in every arm | pass in all four arms |

Each was checked on the LLVM and native back ends, with and without bcc's
optimizer, and in the interpreter, under both identities, by hand and by
the new tests (`tests/integration/instrument_functions.rs`, the fixture
`tests/fixtures/programs/instrument_functions.c`; `gcc_dg_short_enums.c`
in `tests/integration/gcc_dg_regressions.rs`, whose output with
`-fshort-enums` is GCC 13.3's with the option). Programs that use neither
option compile byte-identically to `main`: `--emit=ir` with and without
`--opt=bcc`, `--emit=llvm`, native assembly with and without `--opt=bcc
-O2`, and `-E`, under both identities, over `tests/fixtures/programs`,
`tests/fixtures/lowering`, `benches/c` and every 16th torture source: 3,110
outputs identical, 562 failures identical on both binaries, none different.

The plain top-level runs of the branch binary (`top-after`,
`top-gcc-after`) equal `main`'s test for test and message for message. With
`--implemented-options`, against `main`'s binary under `main`'s runners with
the same flag (`top-impl-main`, `top-gcc-impl-main`), the one change is
`eeprof-1`, W/W/W/W/W/W → P/P/P/P/P/P under both identities: all six arms
pass 1,534 (1,533) under the Clang identity and 1,616 (1,615) under GCC's,
all four native arms 1,582 (1,581) and 1,667 (1,666), and every other
failing arm keeps its message (640 and 132 arms).

`gcc.dg` with the branch binary: without the runner's flags and with all
three, every test has `main`'s class in every arm and every failing arm its
message (258 and 414 arms). With `--implemented-options` the one change is
`torture/pr71598-2`, front-end error → pass in all four arms (2,018 /
2,024 / 2,025 / 2,031, and 2,015 in all four); `20001117-1` now gets its
`-finstrument-functions` and still passes in every arm, and the other 370
failing arms keep their messages.

## Remaining failures and their causes

The 2026-12-16 triage holds source for source in every torture run. Under
the GCC identity, the 62 top-level sources that do not pass in all six arms
on `main` are:

| Signature | Sources | Cause |
| --- | ---: | --- |
| T/T/P/P/P/P | 45 | the interpreter refuses inline assembly by design (23: "only compiled code can run"), reports undefined behaviour (21: a branch on poison 9 and poison passed to a `noundef` parameter or result 4, from signed overflow, uninitialized reads and pointers outside their object; calls through a mismatched type 6; division by zero 1; an overlapping `memcpy` 1), or meets a `longjmp` out of a `qsort` comparison (`nestfunc-6`), which it does not run |
| P/W/P/W/P/W | 6 | folds GCC performs when `__OPTIMIZE__` is defined (`20030125-1`, `990208-1`, `fprintf-chk-1`, `printf-chk-1`, `vfprintf-chk-1`, `vprintf-chk-1`) |
| T/P/P/P/P/P | 5 | undefined behaviour the optimized interpreter no longer reaches (`20090527-1`, `arith-rand`, `arith-rand-ll`, `loop-3b`, `ptr-arith-1`) |
| W/W/W/W/W/W | 2 | `20021127-1` (defines `llabs`, a reserved name, C99 §7.1.3, and expects GCC's builtin), `eeprof-1` (`-finstrument-functions`, **fixed**: passes with `--implemented-options`) |
| T/T/P/W/P/P | 1 | `20010122-1`: `__builtin_return_address (1)` without frame pointers in LLVM's `-O2` code, which GCC's manual leaves unreliable |
| F/F/F/F/F/F | 1 | `pr117432`: C23 `va_start (ap)`; passes with `-std=gnu23` (GCC 15's default; bcc's GCC identity is GCC 14.2's `gnu17`) |
| P/P/L/L/P/P | 1 | `pr51447`: LLVM cannot reserve `%rbx` for a global register variable (refused) |
| W/W/P/P/P/P | 1 | `pr64242`: compares the stack pointer with `alloca (0)` results, which are distinct interpreter allocations |

Under the default identity, 144 top-level sources do not pass in all six
arms: these 62 and the 82 that pass under the GCC identity. **Each of the 82
was checked against the pinned Clang 23.1.5** (`clang -O0` with the
runner's options, then run): Clang rejects all 75 front-end errors, with the
errors bcc gives (nested functions 26, implicit `int` 25, variably modified
members 8, implicit function declarations 7, the unknown builtins
`__builtin_shuffle` and `__builtin_apply` 3, incompatible pointers 2, and
one each of an initialized flexible member, a GNU decimal type, the address
of a vector element and a `return` without a value), and the other seven (`20031003-1`,
`20230630-2`, `-4`, `bitfld-3`, `bitfld-5`, `pr32244-1`, `pr34971`) compile
under Clang and abort there too, as they do under bcc's Clang identity
(wide bit-fields, `scalar_storage_order`, and `20031003-1`'s GCC-specific
float conversion). No test that Clang compiles and passes fails under bcc's
Clang identity.

The `gcc.dg` failures, ranked by cluster, on `main` under all three flags
and `--implemented-options` (103 tests failing in at least one arm), with
what this branch fixed:

| Rank | Cluster | Tests | Fixable here? |
| ---: | --- | ---: | --- |
| 1 | object sizes GCC computes and bcc does not copy (`counted_by`, GCC 15; parameter sizes from `access` and array bounds; a loop's trip count; answers only GCC's `-O2` gives) | 26 | no: GCC-specific optimizer results, and the parameter sizes a deliberate choice (`language-standards.md`, attribute table) |
| 2 | a GCC fold or optimization the test asserts | 22 | no: GCC-specific optimizer results (five of them, the inline-only calls, pass in A1 and B1 since #532 and fail to link in A0 and B0 as GCC's `-O0` code does) |
| 3 | `_Float128x` | 12 | no: GCC 14 lacks it on x86-64 too (designed gap) |
| 4 | GCC's GIMPLE front end | 10 | no: GCC-internal |
| 5 | `-fsplit-stack` in a variadic function on the LLVM arms (`split-3`, `-6`, `pr85388-3`, `-5`) | 4 (A0, A1) | no: LLVM 23 has no stack-limit check for variadic functions; refused by name (#533), and the native back end passes them |
| 6 | type-based alias analysis | 4 | no: GCC-specific optimizer results |
| 7 | GCC's default DejaGnu flags or `ilp32` (`attr-ms_struct-1`, `-2` need `ilp32`; `pragma-align` needs `-ansi`'s implicit `int`; `strlenopt-64` needs its own `-Wno-incompatible-pointer-types`, which the runner drops: it passes in all four arms with it) | 4 | runner: the runner passes no `-W` option |
| 8 | features bcc refuses by name (`mode (BC)`, `no_callee_saved_registers`, `__builtin_has_attribute` asked about GCC 15 attributes, GCC 15's `__builtin_counted_by_ref`) | 5 | no: GCC 14 has none of them but `mode (BC)` and `no_callee_saved_registers`, one test each |
| 9 | one option each: `-fno-inline-atomics` (`atomic-noinline`), `-fprofile-arcs`, `-Ofast` (`sinatan-1`, which also asserts GCC's `sin (atan (x))` fold), `--specs`, `-fexec-charset=ISO-8859-2` (`utf8-1`, an iconv conversion; Clang has only UTF-8), LLVM 23's `-O0` `bf16` legalization (A0 only) | 6 | no single cause; each refused by name |
| 10 | `-flto` | 2 | no |
| 11 | one each: `-fplan9-extensions` (`anon-struct-12`), GCC 15's `nullptr` default (`torture/pr119973`), `-fshort-enums` (`torture/pr71598-2`), `[*]` in a member of a structure declared in a prototype (`vla-stexp-2`, which bcc and Clang 23 reject and GCC accepts) | 4 | **`-fshort-enums` fixed**; the others GCC-only |
| 12 | an effective target or `dg-shouldfail` the runner does not evaluate (`atomic-store-6`, `field-merge-6`) | 2 | runner |
| 13 | `cwsc1` (reads the static chain through an uninitialized register variable; Clang 23 fails it too) | 1 | no |
| 14 | `pr119151`, which fails with GCC 13.3 too | 1 | no |
| | | 103 | |

No cluster is a miscompile or an unexplained arm disagreement. The 19
tests whose arms disagree are the inline-only calls that link only where
bcc's optimizer runs (`20031102-1`, `loop-2`, `pr27959`, `pr27959-2`,
`pr48837`, `torture/pr27302`), the four `-fsplit-stack` refusals on LLVM,
the object-size answers that depend on bcc's optimizer
(`builtin-object-size-4`, `-16`, `builtin-dynamic-object-size-15`, `-16`),
`fwrapv-2` (a fold only `--opt=bcc` makes), `va-arg-pack-len-1`,
`atomic-store-6`, `field-merge-6` and LLVM's `bf16` legalization at `-O0`,
each as the 2026-12-14 and 2026-12-16 records explain. Of the clusters of three or more
with one cause, none is bcc's to fix: object sizes, folds and alias
analysis assert GCC's optimizer, `_Float128x` and the GIMPLE front end are
outside the GCC 14 identity, and the `-fsplit-stack` refusals are LLVM's
limit. The cheap single-option fixes were the two options this branch
implements; `-fno-inline-atomics` (a call of a libatomic routine for every
atomic operation) is the largest of those left, at one test.

## What was checked and how

- The torture counts come from each run's `results.jsonl`, by the 2026-12-12
  record's `compare-m0.py`; `msgdiff.py` compares the failure message and
  program exit status of every arm failing in both runs, paths normalized.
  The `gcc.dg` counts come from `count.py` (A0, B0) and `count4.py` (four
  arms), which list every per-test change and flag any arm that passed
  before and does not now; `dgmsgdiff.py` compares the failing arms'
  messages; `wasmdiff.py` does the same for the WebAssembly runs.
- Each change was traced to its pull request by what it changed and by
  #532's and #533's own measurements, which these numbers reproduce exactly
  (#533's after-counts 2,017 / 2,023 / 2,024 / 2,030).
- The Clang-identity gap was compiled and run with the pinned Clang
  (`$d/tools/clanggap.sh`, results in `$d/clanggap/`).
- Not checked: `builtins/` under its real multi-file harness, DejaGnu's
  `dg-require-effective-target`, `dg-skip-if` and default `gcc.dg` flags,
  and targets other than `x86_64-unknown-linux-gnu` and `wasm32-wasip1`.

The runs' result files, scripts and binaries are in `build/scratch.survey1217`
(the test executables were deleted after the runs).
