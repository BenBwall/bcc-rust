Research date: 2026-12-12.

GCC 15.2.0's `gcc.dg` and `gcc.dg/torture` `dg-do run` tests were run again
through bcc, with the runner, selection and options of the
[2026-12-11 survey](gcc-torture-execute-linux-2026-12-11.md#gccdg-run-tests),
to triage every remaining failure and fix the bcc causes that most tests share.
The 2,117 applicable sources are the survey's: the runner's 2,126 minus the nine
tests for other architectures it leaves out (`var-expand3`,
`torture/arm-fp16-*`, `torture/mips-hilo-2`, `torture/pr19683-1`).

The compiler is the **dev-profile** binary. The baseline is `main` at
`7a817b6e7`, after #499 (the survey's B13-B18), #497 and #500; the branch
`agent/gccdg-gaps-2` adds the fixes below.

## Commands

```sh
cargo build                                       # dev profile
d=build/scratch.dg2                               # copies of the survey's lists and tools
bash $d/run-dg.sh $d/bin/bcc-main-7a817b6e7 dg-base
bash $d/run-dg.sh $d/bin/bcc-branch-<head> dg-after
python3 $d/tools/count.py $d/dg-base/results.jsonl $d/dg-after/results.jsonl
python3 -I $d/tools/dg_ref2.py $d dg-base         # host gcc 13.3 with each test's full options
python3 $d/tools/triage.py $d dg-base             # the cause table below
```

`run-dg.sh` is the survey's `runs-dg.sh` with the binary and output as
arguments: GCC identity, arms A0 (LLVM at `-O0`) and B0 (native), four
workers, a 60-second deadline, `--target x86_64-unknown-linux-gnu`, each run in
its own 6 GiB scope. The runner applies only the `dg-options` bcc implements
and none of GCC's default flags, target selectors, effective targets,
`dg-additional-sources` or `dg-shouldfail`.

## Counts

| Binary | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: |
| #499's last run (`1a96741d8`) | 1,883 | 1,885 | 1,883 |
| `main` at `7a817b6e7` (baseline) | 1,887 | 1,889 | 1,887 |
| this branch (`e095d9774`) | 1,912 | 1,914 | 1,912 |
| `main` at `f59ff57ac` (after #502) | 1,912 | 1,914 | 1,912 |
| `agent/small-fixes-4` (`7ae1ab22d`) | 1,914 | 1,916 | 1,914 |
| `main` at `8518664fb` (after #504, `hardbool`) | 1,924 | 1,926 | 1,924 |
| `agent/small-fixes-4` (`2c7e6c317`, merged with it) | 1,926 | 1,928 | 1,926 |
| `agent/gccdg-gaps-3` (`8896f96e7`, before #505) | 1,932 | 1,934 | 1,932 |
| `agent/gccdg-gaps-3` (`97d48897a`, merged with #505) | 1,934 | 1,936 | 1,934 |
| `main` at `ff00af16c` (after #505; the same code as `2c7e6c317`, run again) | 1,929 | 1,930 | 1,928 |
| `agent/signaling-compares` (`2a8a8f252`; `642b2ed89` after review, the same results) | 1,943 | 1,944 | 1,942 |

`agent/signaling-compares` makes the relational operators signaling
comparisons under the GCC identity (`middle-end.md`, "Signaling floating
comparisons"): 14 tests pass in both arms that failed in both, and none
regresses. They are the 11 of the `FE_INVALID` row below and
`torture/builtin-iseqsig-1`, `-2` and `-3`, whose `iseqsig` now raises
"invalid" for a NaN.

Between #499 and `main`, four tests began passing in both arms:
`builtin-tgmath-1`, `-2`, `-3` and `torture/builtin-issignaling-2` (#497).

## Triage of the 230 baseline failures

Each test failing in an arm is counted once, under one cause. The classes:
**R**, bcc rejects valid code or lacks a feature GCC 14 has (bcc identifies as
GCC 14); **M**, bcc miscompiles; **I**, bcc reports an internal error or
panics; **O**, the test needs something outside this work (another target, a
GCC option, plugin, dump scan or optimization the test asserts, threads, LTO,
profile feedback, or what the runner does not apply); **G**, the test fails with
host GCC 13.3 too, built with all its options. "gcc 13.3" below means that
build, run on this host (`ref/gcc13-full.txt`); GCC 14.2's `cc1`
(`build/scratch.011gCi/bin/gcc-14`) settled what GCC 13 lacks, compile-only.

| Class | Tests |
| --- | ---: |
| R, rejects valid code or lacks a GCC 14 feature | 56 |
| M, miscompiles | 0 |
| I, internal error or panic | 0 |
| O, out of scope | 173 |
| G, fails with GCC 13.3 too | 1 |
| Total | 230 |

No failure was an internal error or a miscompile. Every wrong result was read
until its cause was known: each needs an option bcc does not implement, a GCC
optimization the test asserts (type-based alias analysis, `link_error` calls
GCC folds away, a `__builtin_constant_p` that is 1 only once inlined, code
that depends on undefined behaviour), or `FE_INVALID` from an ordered compare
without `FENV_ACCESS`, which Clang does not raise either. One internal error
outside the corpus came up while testing a fix and is fixed (see below).

### R: bcc causes

| Tests | Cause | Status |
| ---: | --- | --- |
| 12 | `hardbool` (GCC 14) is ignored as an unknown attribute (`torture/hardbool*`) | **Fixed** (#504) |
| 10 | C23 tag compatibility: a structure or union with the same tag and corresponding members, in another scope or defined again in the same one (`c23-tag-5`, `c23-tag-alias-4`, `-6`, `-7`, `c23-tag-composite-7`, `-10`, `gnu23-tag-alias-1`, `-6`, `gnu23-tag-composite-3`, `-4`) | **Fixed** |
| 6 | C2y `if` and `switch` declarations, refused by lowering (`c2y-if-decls-1`, `-4`, `-5`, `-6`, `-8`, `-11`) | **Fixed** |
| 6 | Static initializers calling `_FloatN` math builtins (`acosh`, `cbrt`, ...), which GCC folds (`torture/float{16,32,64,128,32x,64x}-builtin`; Clang rejects them too) | **Fixed** (`agent/gccdg-gaps-3`): the `_FloatN` builtins are registered and exact results fold |
| 4 | C23's empty initializer `{}` for a scalar, refused by lowering (`c23-empty-init-1`, `torture/dfp-default-init-1`, `-2`, `-3`) | **Fixed** |
| 3 | `typeof ((_Atomic int) x)` and a call of a function returning `_Atomic int` kept `_Atomic`, and a sole `typeof` parameter naming `void` was reported as unnamed (`c11-typeof-2`, `gnu11-typeof-3`, `c23-typeof-1`) | **Fixed** |
| 2 | C2y named `break` and `continue`, refused by lowering; semantic analysis resolves no target for them either (`c2y-named-loops-4`, `gnu99-named-loops-4`; a GCC 15 feature) | **Fixed** (`agent/gccdg-gaps-3`) |
| 2 | Fixed-underlying enumeration types are unmodeled (`c23-tag-alias-3`; `c23-enum-6`, which also redeclares a tag as `enum s1 : char;` in an inner scope) | **Fixed** (`agent/small-fixes-4`) |
| 1 | `__builtin_prefetch` with a constant read/write or locality argument out of range: GCC warns and uses zero (`builtin-prefetch-1`) | **Fixed** |
| 1 | `<float.h>` had no `FLT16_SNAN` (`torture/float16-nan-floath`) | **Fixed** |
| 9 | One test each, each a new feature: C2y `++` on a complex operand (`c2y-complex-1`), C2y's `1ill` suffix (`c2y-imaginary-constants-11`), a designator into a flexible array member (`pr56078`), aliases of assembler labels (`alias-7`), an `__int128` operand for the `x` constraint (`pr87054`), the `__BC__` complex `__bf16` mode (`torture/bfloat16-complex`), `__builtin_call_with_static_chain` (`cwsc1`), an SSE builtin lowering lacks (`torture/pr50444`), GCC 15's `__builtin_counted_by_ref` (`builtin-counted-by-ref-1`) | Left |

### O and G: outside this work

| Tests | Cause |
| ---: | --- |
| 33 | GCC's object-size precision, `counted_by` and `-fstrict-flex-arrays` |
| 24 | Multi-file tests (`dg-additional-sources`) |
| 20 | A GCC optimization or fold the test asserts: `link_error` calls GCC removes, folds GCC makes at every level (`torture/pr27302`, `torture/builtin-math-7`), an inlined `__builtin_constant_p` (`va-arg-pack-len-1`), undefined behaviour (`fwrapv-2`, `signbit-6`), an undefined `extern` `-O2` removes (`loop-2`) |
| 12 | `_Float128x`, which x86-64 does not have (GCC skips these by effective target) |
| 11 | `FE_INVALID` from an ordered compare with a NaN without `FENV_ACCESS` (`torture/inf-compare-*`, `pr52451`, `pr91323`, `pr93133`); `clang -O0` fails them too. **Fixed** (`agent/signaling-compares`) under the GCC identity, as GCC compiles them; the Clang identity still fails them, as Clang does |
| 10 | GCC's GIMPLE front end |
| 45 | Options bcc does not implement: `-fexceptions` with `unwind.h` (7), `-fsplit-stack` (7), `-foptimize-sibling-calls` (7), `-fsignaling-nans` (5), `-mgeneral-regs-only` (5), `-fstack-protector` (3), `-frounding-math` (3), and one each of `-funsigned-bitfields`, `-mms-bitfields`, `-fprofile-arcs`, `-fshort-wchar`, `-fno-signed-zeros`, `-Ofast`, `--specs`, `-fexec-charset` |
| 8 | What the runner does not apply: an option under a target selector or GCC's default flags (`atomic-store-6`, `strlenopt-64`, `pragma-align`), `${srcdir}` (`pr33919`), an `ilp32` effective target (`attr-ms_struct-1`, `-2`), `dg-shouldfail` (`pr82274-1`, `field-merge-6`: the program fails as the test expects, with bcc as with GCC) |
| 4 | GCC's type-based alias analysis at `-O2` (`alias-14`, `gnu23-tag-alias-2`, `-5`, `-7`) |
| 2 | `-flto` (`gnu23-tag-alias-3`, `pr114713`) |
| 4 | One each: `-fplan9-extensions` (`anon-struct-12`), C23 `nullptr` under GCC 15's default `-std=gnu23` (`torture/pr119973`), `-fshort-enums` not applied (`torture/pr71598-2`), a `[*]` bound in a parameter's compound literal, which Clang rejects too (`vla-stexp-2`) |
| 1 | G: `pr119151` aborts with GCC 13.3 at `-O2` too (libgcc's `_Unwind_Find_FDE`) |

## Fixes

One commit each, each with a program under `tests/fixtures/programs/gcc_dg_*.c`
that `tests/integration/gcc_dg_regressions.rs` runs in the interpreter, LLVM and
native back ends, each without and with `--opt=bcc`.

| Cause | Tests |
| --- | ---: |
| A scalar's C23 `{}` is a zero leaf of its own brace scope, stored or imaged as any zero; a bit-field's `{}` stays refused by name, since its leaf would clear the whole storage unit | 4 |
| Under GCC's rules a cast to an atomic type and a call of a function returning one have the plain type (C17 §6.5.4p5, §6.7.6.3p5), as GCC gives them in every revision; Clang's rules keep `_Atomic`. A sole `typeof` parameter may name `void`, as a typedef name may | 3 |
| C2y `if`/`switch` declaration headers: the declaration runs before the condition, also before one semantic analysis decides; a header without an expression tests its object's value (an array's address), promoted for `switch`; that read counts as a use, so an unreferenced static survives `--opt=bcc` and no `-Wunused-variable` fires | 6 |
| C23 tag compatibility (N3220 §6.2.7p1, §6.7.3.4p1), and the composite of an array of unknown size with one of variable length is the variable length (C99 §6.2.7p3) | 10 |
| `__builtin_prefetch`'s constant arguments out of range are GCC's warning under GCC's rules | 1 |
| `FLT16_SNAN` in `<float.h>` | 1 |

Found while testing the `_Atomic` fix and fixed separately: a function
returning `_Atomic struct s` stopped lowering with the internal error "an
aggregate value has no nominal layout" (on `main` too, under both identities).
Lowering now refuses such a signature by name ("passing or returning an atomic
structure or union by value"): an atomic type may be larger than its non-atomic
one (C11 §6.2.5p27), and its calling convention is not modeled.

Known differences the fixes leave, recorded in `language-standards.md`: bcc
builds no merged record for a composite of two compatible records whose member
composites come from both (it takes the first); an `int` bit-field and a
`signed int` one are the same type to bcc, so GCC's error for redefining one as
the other is not given; GCC's `transaction_safe` type attribute does not make
records incompatible; Clang 23 gives `1 ? &s : &t` the type `void *` for two
compatible records, and bcc follows GCC under both identities.

### Review round

A review of the first head (`c1fa72983`) found these, each now fixed with a
test run on every back end where it runs:

- A variable length array declared in an `if` or `switch` header was not
  released when the statement was a loop's body without braces: such a
  statement records its normal exit twice, and the second record replaced the
  region the exit leaves. 4,096 iterations of `if (volatile int a[n]; 1)` with
  `n = 1024` overflowed an 8 MiB stack on LLVM and native and grew the
  interpreter to 238 MiB; they now run in 44 MiB, `break`, `continue`, `goto`,
  `return` and a `switch`'s fallthrough exit included.
- C23 tag compatibility ignored representation: a twin laid out under
  `#pragma pack`, another `scalar_storage_order`, or with a packed or more
  aligned member was compatible and read at the other's offsets. Compatible
  records now have the same size, alignment, member offsets, byte order,
  bit-field layout and `transparent_union`, as GCC 14 requires.
- `_Atomic struct S s = {};` was an internal error; GCC's rules zero it and
  Clang's refuse it in Clang's words.
- A named member's untagged record type is compatible only with itself under
  GCC's rules, also in a same-scope redefinition (`struct { int x; } a[1];`),
  and compared member by member under Clang's, as each compiler does.
- Two fixed enumerations of one tag compared compatible whatever their
  underlying types (an unmodeled type matched anything); they now compare by
  those types. Same-tag enumerations without a fixed type stay as before
  (GCC 14 and Clang 23 accept them in two scopes and twice in one).
- Tag comparison recomputed pairs reached by several paths: 25 records with
  two pointers each to the next took over 6 s; one comparison now decides each
  pair once, and 200 records with three edges compile in 0.14 s.
- The composite of a pointer to a variable length array and one to an array of
  unknown size now keeps the length in every revision, as GCC 14 and Clang 23
  give it (C99 §6.2.7p3); `main` refused `sizeof` of it. Across the 2,117
  sources compiled with `-std=c17` under both identities, diagnostics differ
  from `main` only for the tests this branch fixes.
- The Windows CI failure was `gcc_prefetch_arguments_out_of_range_are_warnings`:
  its diagnostics half compiled a fixture including `<stdio.h>`, which that
  host lacks; it now compiles a source without headers.

## Changes from baseline to branch

All 25 changes are fail → pass in both arms, and no test passes in fewer arms
than before. The branch run used `e095d9774`; the commit after it only renames
variables for clippy.

| Tests | Baseline (A0/B0) |
| --- | --- |
| `c23-tag-5`, `c23-tag-alias-4`, `-6`, `-7`, `c23-tag-composite-7`, `-10`, `gnu23-tag-alias-1`, `-6`, `gnu23-tag-composite-3`, `-4` | front-end error |
| `c2y-if-decls-1`, `-4`, `-5`, `-6`, `-8`, `-11` | lowering refusal |
| `c23-empty-init-1`, `torture/dfp-default-init-1`, `-2`, `-3` | lowering refusal |
| `c11-typeof-2`, `gnu11-typeof-3`, `c23-typeof-1` | front-end error |
| `builtin-prefetch-1`, `torture/float16-nan-floath` | front-end error |

## What was checked and how

- Counts come from each run's `results.jsonl` by `tools/count.py`, which also
  lists every test whose status changed and flags any arm that passed before
  and does not now.
- Every failure was built and run with host GCC 13.3 and all its options
  (`tools/dg_ref2.py`); the earlier survey's `-O0` builds with GCC 13.3 and the
  pinned Clang were reused. GCC 14.2's `cc1` checked what GCC 13 lacks (C23
  tags, `hardbool`, the `typeof` cases).
- Each fix was compared with GCC 14.2 and Clang 23 on its own test and on
  small programs of its own, including the C23 tag compile tests of `gcc.dg`
  (`c23-tag-*`, `gnu23-tag-*`), whose `dg-error` lines bcc now reports except
  for the three known differences above and the enumeration tests, unchanged.
- Not checked: GCC 15 itself (the C2y fixes follow N3356 and GCC 15's tests),
  targets other than `x86_64-unknown-linux-gnu`, and the multi-file and
  effective-target tests under a real DejaGnu harness.

The runs, the scripts named above and the reference results are in
`build/scratch.dg2`.

## Follow-up: C23 enumerations and tag representation (`agent/small-fixes-4`)

Run with the same runner and options (`build/scratch.sf4/run-dg.sh`, copied
from `scratch.dg2` with the paths changed). `main` at `f59ff57ac` reproduces
1,912 passing in both arms; the branch at `7ae1ab22d` passes 1,914 in both.
The two changes are fail → pass in both arms and no test passes in fewer arms:

| Test | `main` (A0/B0) |
| --- | --- |
| `c23-enum-6` | front-end error |
| `c23-tag-alias-3` | lowering refusal |

The branch models enumerations with a fixed underlying type and retains each
tag's enumerators, so same-tag enumerations compare by their members in two
scopes and a repeated definition in one scope is the same type (see
`language-standards.md`, "C23 enumerations"). It also fixes three findings of
the last review of #502: a redundant `packed`, `aligned` or `_Alignas`, or a
`#pragma pack` that moves nothing, no longer makes twins incompatible, since
compatibility compares each member's placed alignment as GCC compares
`DECL_ALIGN`; and fixed enumerations with other enumerator values or names are
no longer compatible. Diagnostics of the 2,117 sources compiled with
`-std=c17 -fsyntax-only` under both identities differ from `main` only for
`c23-enum-6`, where the underlying type is an extension. GCC 15's compile-only
enumeration tests (`c23-enum-*`, `c23-tag-enum-*`, `c11-enum-*`,
`gnu23-enum-1`) report the same error lines as their `dg-error`s, except
`c11-enum-3` and `-6` (bcc has no `-Wno-c11-c23-compat`), `c23-enum-4`
(enumerations wider than 64 bits, refused as before) and one `_Thread_local`
line of `c23-enum-7`.

After `main` gained `hardbool` (#504) and a review round, the branch was
merged with it and run again: `main` at `8518664fb` passes 1,924 in both
arms and the branch at `2c7e6c317` 1,926, the same two tests fail → pass, no
test passes in fewer arms, and the `-std=c17` diagnostics again differ only
for `c23-enum-6`.

## Third round (`agent/gccdg-gaps-3`)

Run as above (`build/scratch.dg3`, the same lists and `run-dg.sh`) on
`main` at `8518664fb` and on the branch at `8896f96e7`: eight tests change,
each fail → pass in both arms, and none passes in fewer arms than before.
Merged with `main` after #505, the branch (`97d48897a`) passes 1,934 in
both arms: these eight and #505's `c23-enum-6` and `c23-tag-alias-3`, again
with none in fewer arms.

| Tests | Baseline (A0/B0) | Fix |
| --- | --- | --- |
| `c2y-named-loops-4`, `gnu99-named-loops-4` | lowering refusal | C2y named `break` and `continue` resolve to the statement their label names, under GCC's or Clang's rules, through every flow analysis |
| `torture/float16-builtin`, `float32-`, `float64-`, `float128-`, `float32x-`, `float64x-builtin` | lowering refusal | GCC's `_FloatN` and `_FloatNx` math builtins are declared, and math builtins whose result is exact fold in constant expressions, bit for bit as GCC 14.2 folds them |

The same branch answers `__has_attribute`, `__has_c_attribute` and
`__has_cpp_attribute` as GCC 14.2 does under the GCC identity, for the
attributes bcc implements; no `gcc.dg` run test depends on it.

After the review round (`693ccda44`: zero signs, subnormals and argument
conversions in the math folding, GCC's attribute answers limited to what
bcc implements, `-Wc23-c2y-compat`), the run passes 1,934 and 1,936 again,
with no test changed.

What the round leaves: GCC folds an inexact math call too (MPFR's correctly
rounded value, as `__builtin_exp (1.0)`); bcc refuses such a static
initializer by name. GCC 15's named-loop tests were checked against their
`dg-error` and `dg-warning` lines, all of which bcc reports in GCC's words,
except that bcc words the pre-C2y extension diagnostic in its own words as
it does every C2y extension; GCC 15 itself was not run.

## Rerun on `main` at `1d5c04dd2` (2026-12-12)

Run with the same runner, lists and options as the rounds above
(`build/scratch.survey1212/runs.sh`, which also reran the torture survey:
[2026-12-12 torture record](gcc-torture-execute-linux-2026-12-12.md)), on
the dev-profile binary of `main` after #506 and #507. Counted by
`tools/count.py` over the 2,117 applicable sources:

| Binary | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: |
| `main` at `518120661` (the 2026-12-11 survey) | 1,868 | 1,866 | 1,864 |
| `main` at `ff00af16c` (after #505), recounted | 1,926 | 1,928 | 1,926 |
| `agent/signaling-compares` (`642b2ed89`), recounted | 1,940 | 1,942 | 1,940 |
| `main` at `1d5c04dd2` (after #506 and #507) | 1,948 | 1,950 | 1,948 |

From `642b2ed89`, eight tests changed, each fail → pass in both arms, and
none passes in fewer arms: #506's `c2y-named-loops-4`,
`gnu99-named-loops-4` and `torture/float{16,32,64,128,32x,64x}-builtin`.
From the 2026-12-11 survey, 84 tests changed, all fail → pass in both
arms: #499 19 (B13-B18 and `typename-vla-3`, `-4`), #497 4, #502 25, #504
12, #505 2, #507 14 and #506 8. No failing arm fails with another message
than in #507's run (`scratch.sigcmp/sig-after2`), paths aside.

### 1,926 or 1,929: a counting slip, not flakiness

The table above gives `ff00af16c` 1,929 / 1,930 / 1,928 and
`agent/signaling-compares` 1,943 / 1,944 / 1,942. Those two rows are the
runner's own totals over all 2,126 sources it surveys, which include
three of the nine tests for other architectures that every other row
leaves out: `torture/arm-fp16-int-convert-alt` and `-ieee` pass in both
arms, and `torture/pr19683-1` passes in A0 (a wrong result in B0).
Counted over the 2,117 sources like the other rows, they are 1,926 / 1,928
/ 1,926 and 1,940 / 1,942 / 1,940, the corrected rows above. The runs of
`2c7e6c317` (`scratch.sf4/dg-after`) and `ff00af16c`
(`scratch.sigcmp/sig-base2`) agree test for test in both arms, as two
builds of the same code should. The "14 tests pass in both arms" that
#507's section reports is right: 1,940 − 1,926.

No run-to-run variation was found. In no recorded run of this corpus
(`scratch.M0ECQg`, `dg2`, `dg3`, `sf4`, `sigcmp` and this one) did a test
time out in either arm, and every pair of runs of the same code
(`8518664fb` twice; `2c7e6c317` and `ff00af16c`; `2a8a8f252` and
`642b2ed89`, whose review commit changed no result) agrees test for test.
With no flaky test to rerun, none was rerun or excluded. The only
`compiler-crash` in any run is `torture/mips-hilo-2` in B0, one of the
excluded tests: the runner files the assembler's rejection of the MIPS
instruction `mflo` under that class.

### Remaining failures

169 tests fail in an arm (230 at the triage's baseline, 253 on
2026-12-11). Each still falls under the cause the triage above gave it;
the rows that emptied are gone:

| Class | Tests | Change since the triage |
| --- | ---: | --- |
| R, rejects valid code or lacks a GCC 14 feature | 9 | 56 → 9: `hardbool` (12), C23 tags (10), C2y `if`/`switch` declarations (6), `_FloatN` builtins (6), scalar `{}` (4), `typeof` (3), named loops (2), fixed enumerations (2), `__builtin_prefetch` (1) and `FLT16_SNAN` (1) fixed |
| M, miscompiles | 0 | |
| I, internal error or panic | 0 | |
| O, out of scope | 159 | 173 → 159: the 11 `FE_INVALID` tests and `torture/builtin-iseqsig-1`, `-2`, `-3` (#507) |
| G, fails with GCC 13.3 too | 1 | `pr119151` |
| Total | 169 | |

The nine R tests, one cause each, unchanged: C2y `++` on a complex operand
(`c2y-complex-1`), C2y's `1ill` suffix (`c2y-imaginary-constants-11`), a
designator into a flexible array member (`pr56078`), aliases of assembler
labels (`alias-7`), an `__int128` operand for the `x` constraint
(`pr87054`), the `__BC__` complex `__bf16` mode (`torture/bfloat16-complex`),
`__builtin_call_with_static_chain` (`cwsc1`), an SSE builtin lowering lacks
(`torture/pr50444`) and GCC 15's `__builtin_counted_by_ref`
(`builtin-counted-by-ref-1`).

The O tests by cause: GCC's object-size precision, `counted_by` and
`-fstrict-flex-arrays` 33; multi-file tests 24; a GCC optimization the test
asserts 20; `_Float128x` 12; the GIMPLE front end 10; options bcc does not
implement 42 (`-fexceptions` with `unwind.h` 7, `-fsplit-stack` 7,
`-foptimize-sibling-calls` 7, `-mgeneral-regs-only` 5, `-fstack-protector`
3, `-frounding-math` 3, `-fsignaling-nans` 2 (`pr61441`,
`torture/bfloat16-builtin-issignaling-1`), and one each of
`-funsigned-bitfields`, `-mms-bitfields`, `-fprofile-arcs`,
`-fshort-wchar`, `-fno-signed-zeros`, `-Ofast`, `--specs`,
`-fexec-charset`); what the runner does not apply 8; type-based alias
analysis 4; `-flto` 2; and the four single causes of the table above.

Ranked by the tests each would unblock, the causes left that bcc or its
runner could take on:

| Tests | Cause | Where |
| ---: | --- | --- |
| 24 | Build `dg-additional-sources` with the test | runner |
| 8 | Options under a target selector, GCC's default flags, `${srcdir}`, `ilp32`, `dg-shouldfail` | runner (`dg-shouldfail`'s two programs already fail as the tests expect) |
| 7 | `-fexceptions` cleanups through `unwind.h` (`cleanup-5`, `-8` to `-13`) | bcc option |
| 7 | `-foptimize-sibling-calls`: the tests check that calls are tail calls | bcc option and optimizer |
| 7 | `-fsplit-stack` | bcc option |
| 5 | `-mgeneral-regs-only` interrupt handlers | bcc option |
| 1 each | The nine R tests above | bcc |

No remaining cause in which bcc rejects valid code or lacks a GCC 14
feature unblocks more than one test.

## Fourth round (`agent/gccdg-gaps-4`, 2026-12-13)

Run with the tracked runner and all three of its fidelity flags, GCC
identity, arms A0 and B0, three workers, a 60-second deadline
(`build/scratch.dg4`, dev-profile binaries):

```sh
python3 scripts/run_gcc_dg_execute.py --source <gcc-15.2.0> --arms A0,B0 \
    --bcc-option=--compiler-identity=gcc --target x86_64-unknown-linux-gnu \
    --output <dir> --output-anywhere --jobs 3 --timeout 60 \
    --additional-sources --target-selectors --shouldfail
```

| Binary | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: |
| `main` at `352890b9b` | 1,967 | 1,969 | 1,967 |
| `agent/gccdg-gaps-4` at `1363946a4` | 1,980 | 1,981 | 1,980 |

The `main` run agrees test for test with #509's all-flags run
(`scratch.ogf/dg-all`). Thirteen tests change, each to pass in both arms,
and none passes in fewer arms than before.

### Triage of the 150 failures on `main`

Each test failing in an arm is counted once, under one cause; the classes
are the triage's above. Where a row of the 2026-12-12 rerun had another
cause, the data decided:

- The six `-mgeneral-regs-only` tests (`torture/pr68037-1` to `-3`,
  `pr68661-1a`, `pr98219-1`, `-2`; five in the rerun's count) and
  `bf-ms-layout` (`-mms-bitfields`) failed only because the runner dropped
  options bcc implements; bcc spells the first `--general-regs-only`.
- `atomic-store-6` (`-mcx16`, A0 only) failed because the LLVM arm did not
  link libatomic for a program calling `__atomic_store_16` by name.
- `-fsignaling-nans` is not what `pr61441` and
  `torture/bfloat16-builtin-issignaling-1` need: the first asserts GCC's
  fold of `(float) fabs ((double) f)` to `fabsf (f)`, which keeps a
  signaling NaN that the conversion C asks for quiets (`clang -O0` fails it
  too); the second fails only in A0, where LLVM 23 at `-O0` promotes a
  `bf16` argument through `float` and stores it back with `__truncsfbf2`,
  which quiets the NaN (B0 and the interpreter pass; LLVM at `-O1` and
  above passes).
- `pr88598-3` (`-fno-signed-zeros`) asserts GCC's fold of `x * 0` to `+0`;
  the product it computes is `-0`.
- `c23-attr-reproducible-5` and `c23-attr-unsequenced-5` test GCC 15's
  `[[reproducible]]` and `[[unsequenced]]`, which GCC 14.2 refuses ("unknown
  attribute"), through `__builtin_has_attribute` on composite function
  types.

| Class | Tests | Cause |
| --- | ---: | --- |
| R | 1 | `attr-weakref-1`: a bare `weakref` completed by an `alias` on a redeclaration |
| R | 1 | `atomic-lockfree`: `__atomic_is_lock_free` answered inline, never calling libatomic |
| R | 1 | `atomic-store-6`: the LLVM arm does not link libatomic for a direct `__atomic_store_16` call |
| R | 2 | `__builtin_has_attribute` with GCC 15's `reproducible` and `unsequenced` |
| R | 1 | `torture/no-callee-saved-run-1a`: the `no_callee_saved_registers` calling convention |
| R | 9 | The nine single causes of the 2026-12-12 rerun, unchanged |
| O | 7 | Runner: options bcc implements but the runner dropped (`-mgeneral-regs-only` 6, `-mms-bitfields` 1) |
| O | 2 | Options bcc implements on one back end only: `-fstack-protector` (`ssp-1`, `-2`; LLVM only, native ignored it) |
| O | 1 | `-fshort-wchar` (`fshort-wchar`) |
| O | 34 | GCC's object-size precision, `counted_by`, `-fstrict-flex-arrays` |
| O | 22 | A GCC optimization or fold the test asserts: the 20 of the rerun, `pr61441`, `pr88598-3` |
| O | 12 | `_Float128x` |
| O | 10 | GCC's GIMPLE front end |
| O | 7 | `-fexceptions` with `unwind.h` |
| O | 7 | `-fsplit-stack` |
| O | 7 | `-foptimize-sibling-calls` |
| O | 3 | `-frounding-math` |
| O | 1 | `-fstack-protector-explicit` (`stackprotectexplicit1`) |
| O | 7 | One option each: `-funsigned-bitfields` (`bitfld-9`, which also declares a member with no type specifier), `-fprofile-arcs`, `-Ofast`, `--specs`, `-fexec-charset`, `-fno-inline-atomics` (`atomic-noinline`), and LLVM 23's `-O0` `bf16` legalization (`torture/bfloat16-builtin-issignaling-1`, A0) |
| O | 4 | `ilp32` or GCC's default flags (`attr-ms_struct-1`, `-2`, `strlenopt-64`, `pragma-align`) |
| O | 4 | Type-based alias analysis |
| O | 2 | `-flto` |
| O | 4 | One each: `-fplan9-extensions`, GCC 15's `nullptr` default, `-fshort-enums`, `[*]` in a compound literal |
| G | 1 | `pr119151` |
| | 150 | |

### Fixes

One commit each, each with an original program under
`tests/fixtures/programs/gcc_dg_*.c` that `tests/integration/gcc_dg_regressions.rs`
runs in the interpreter, LLVM and native back ends, without and with
`--opt=bcc`, where the program can run in all of them:

| Cause | Tests (A0/B0 before) | Change |
| --- | --- | --- |
| Comparisons beyond an infinity | `ieee/fp-cmp-7` (torture, A1/B1) | `combine` folds `x > +Inf` and `x < -Inf` to false and their negations to true where the comparison may be removed (quiet, or `-fno-trapping-math`/`-ffinite-math-only`), and rewrites `x <= +Inf` to `fcmp ord x, x` keeping the signaling flag (`middle-end.md`, "Signaling floating comparisons") |
| `weakref` + `alias` on a redeclaration | `attr-weakref-1` (F/F) | Under GCC's rules the alias is found by entity; Clang's rules keep Clang's error |
| `__atomic_is_lock_free` | `atomic-lockfree` (W/W), `atomic-store-6` (L/P) | On Linux a size not always lock free calls libatomic's `__atomic_is_lock_free`, as GCC and Clang do; the LLVM driver links `-latomic` for any `__atomic_` routine a module declares without defining |
| Runner options | the six `-mgeneral-regs-only` tests (F/F), `bf-ms-layout` (W/W) | The runners pass `-fsignaling-nans`, `-fexcess-precision=`, `-fno-signed-zeros`, `-mms-bitfields`, and `-mgeneral-regs-only`/`-muintr` in bcc's spelling |
| Native stack protector | `ssp-1`, `ssp-2` (W/W) | The native back end ignored `-fstack-protector*` silently; it now keeps a guard below the pushes, copied from `%fs:40` and checked before each return, for the functions LLVM's `ssp`, `sspstrong` and `sspreq` guard (`middle-end.md`, "Stack protector") |
| `-fshort-wchar` | `fshort-wchar` (W/W) | `wchar_t` is `unsigned short` with UTF-16 wide literals and GCC's or Clang's `__WCHAR_*__` macros |

`ieee/fp-cmp-7` is a torture test: the torture runner's `ieee/` run with
`--x-file-options`, six arms, goes from 69 / 69 / 68 / 68 / 68 / 68 to
69 / 69 / 68 / 69 / 68 / 69 (interpreter, interpreter with `--opt=bcc`,
A0, A1, B0, B1) under the GCC identity and under the Clang identity alike,
with only `fp-cmp-7` changing. A0 and B0 still call `link_error`, as
`clang -O0` does; GCC folds the comparison in its front end at `-O0`.
The `torture/inf-compare-*`, `pr52451`, `pr91323` and `pr93133` tests,
which need the exception kept, pass in A1 and B1 (19 of 19).

### Left, and why

- `__builtin_has_attribute`: the two tests need GCC 15's
  `[[reproducible]]` and `[[unsequenced]]` recorded on function types and
  merged into composite types, which GCC 14.2 itself rejects; bcc records
  neither attribute on types, and its parser has no type-or-expression
  operand for the builtin. Answering for the attributes bcc does record
  would not unblock either test.
- `-foptimize-sibling-calls` (7): the tests check, at `-O2`, that a call in
  tail position reuses the frame (the stack address seen in each
  recursion). That needs sibling calls in both back ends at every level the
  arms run, more than a day's work; not started.
- `-frounding-math` (3): the tests convert constants under a changed
  rounding mode (`float f = 1.3;` after `fesetround`), so the conversion
  must run at execution time; bcc converts constants at translation time
  even under `#pragma STDC FENV_ACCESS ON` (tried: all three still abort on
  both back ends). Deferring inexact constant conversions is a new piece of
  semantic analysis.
- `-funsigned-bitfields`: bcc did not keep whether a bit-field's type was
  written plain `int` (through typedefs too), which the option needs.
  Implemented later on `agent/small-fixes-7` (`language-standards.md`;
  test `gcc_dg_regressions::tests::unsigned_bitfields_make_plain_bit_fields_unsigned`).
- `-fstack-protector-explicit` and the `stack_protect` attribute, which
  bcc accepts and ignores; `-fcf-protection` still reaches only the LLVM
  back end.
- `-fexceptions` with `unwind.h`, `-fsplit-stack`, `-fprofile-arcs`,
  `--specs`, `-Ofast`, `-fexec-charset`, `-fno-inline-atomics`: each needs
  its own subsystem or runtime.
- `no_callee_saved_registers`: a calling convention lowering does not model.

### Review round (2026-12-13)

A review of `81201a320` found these; each is fixed with a regression test
in `tests/integration/gcc_dg_regressions.rs`:

- **libatomic linking.** The first round made the LLVM driver add
  `-latomic` for any `__atomic_` routine a module declares, which neither
  GCC nor Clang does: it resolved a weak reference that must stay null,
  added a `DT_NEEDED` entry, ignored `-nostdlib`, and the native driver's
  multi-source link did not follow it. Lowering's `__atomic_is_lock_free`
  call is now the program's to link (`-latomic`, forwarded in order on both
  back ends, or its own definition). The drivers link exactly what they did
  on `main`: the LLVM driver for its own byte-wise, 128-bit and misaligned
  operations, the native driver for its own libatomic calls (its scan no
  longer counts `__atomic_is_lock_free`, which a program can reach only
  through the builtin or an asm label). GCC's harness adds no `-latomic`
  for top-level `gcc.dg` tests: `atomic-lockfree` defines the routine in
  its auxiliary source, and `atomic-store-6` needs
  `sync_int_128_runtime`, which GCC 15's `target-supports.exp` answers 0
  for every target, so GCC never runs it. The runner does not evaluate
  effective targets, so `atomic-store-6` fails in A0 again (it passes in
  B0 as on `main`); it moves back to the O class. The lib test
  `atomic_programs_execute_in_all_llvm_arms`, which asked a runtime size
  and linked no libatomic, now asks only folding sizes.
- **Stack protector.** The native back end picked guarded functions by
  slot size and could put a scalar between an array and the guard; the
  LLVM back end left the choice to LLVM's reading of byte allocas. Both now
  pick by GCC's rules from each local's classification and order guarded
  frames as GCC does (`middle-end.md`, "Stack protector"): over 29
  generated functions at the four levels, both back ends guard exactly the
  functions GCC 13 and 14 guard (116 of 116). GCC's `stack_protect` and
  `-fstack-protector-explicit` work on both back ends; the native back end
  refuses `-fcf-protection` by name. A write one past a local `char` array
  ends in `SIGABRT` from `__stack_chk_fail` at each level that guards it,
  as with GCC 13.
- **`weak` and `weakref` on redeclarations.** `static f alias ("g");
  extern f weakref;` was accepted. Over the 64 two-declaration
  combinations of `alias`, `weakref`, `weakref ("g")` and `weak` with
  either storage class, bcc's GCC identity now errors exactly where GCC 14
  does in 61; the other three use a `static` function never defined, which
  bcc refuses and GCC only warns about.
- **Wide constants under `-fshort-wchar`.** `L'\U0001f600'` was an error;
  under GCC's rules a wide constant of several `wchar_t` units is GCC's
  warning and keeps the last unit (`0xde00`), `L'ab'` too. Clang's rules
  keep Clang's errors.

After the round (`886521b9a`), the all-flags gcc.dg run passes 1,980 in
A0, 1,982 in B0 and 1,980 in both: `stackprotectexplicit1` now passes in
both arms and `atomic-store-6` fails in A0 again, as on `main`; no test
passes in fewer arms than on `main`. The torture `ieee/` run (six arms,
`--x-file-options`, GCC identity) is unchanged from the first round:
69 / 69 / 68 / 69 / 68 / 69.
## Object sizes (`agent/object-size`, 2026-12-13)

The largest class the triage above left, GCC's object-size precision,
`counted_by` and `-fstrict-flex-arrays`, was taken on from `main` at
`b46490278`. The rules are described, with why each answer is sound, in
`middle-end.md` ("Object sizes", "Subobjects under GCC's rules",
"Ranges"); `language-standards.md` has the user-visible summary.

### How it was measured

The class is the 47 `dg-do run` tests named `builtin-object-size-*`,
`builtin-dynamic-object-size-*`, `strict-flex-array-*`,
`flex-array-counted-by-*` and `pr101836*` (`build/scratch.objsize`,
`tools/measure.py`). Each was built with bcc under the GCC identity, with
its `-D`, `-std` and `-fstrict-flex-arrays` options, in arms A0
(`--llvm-opt=O0`), B0 (`--backend=native`), A1 (`--opt=bcc --llvm-opt=O2
--llvm-codegen-only`) and B1 (`--opt=bcc --backend=native`), and with host
GCC 13.3, GCC 14.2 (`cc1`, linked by GCC 13) and Clang 23.1.5 at the
test's own options and at `-O0`. `tools/instrument.py` wraps every
object-size call to print its value, so each check was compared with
GCC 14's answer rather than only counted.

What the measurement showed first: GCC 14 at `-O2` passes all but six
of these tests (`builtin-object-size-1`, `-3`, `-4`, whose last checks are
GCC 15's, the `counted_by` tests `flex-array-counted-by-3`, `-4`, `-5`,
GCC 15's attribute, and `builtin-dynamic-object-size-pr120780`, a GCC 15
fix), and at `-O0` fails nearly all of them: the precise answers need the
optimizer. bcc gave the same answers with and without `--opt=bcc`, as the
queries it could not answer in semantic analysis (modes 1 and 3 of any
pointer not an `always_inline` wrapper's parameter) never reached the
optimized walk. The survey's runner applies no `-O` option (A0 and B0
are bcc's unoptimized arms), so GCC's `-O2` answers are measured in A1
and B1, which add `--opt=bcc`.

### Failing checks by cause (B1, GCC identity)

Each test prints a line per failing check. Before: `main` at
`b46490278`; after: this branch. A check counts under the rule family
whose commit fixed it; the rows below the line are what is left.

| Cause | Before | After | Fixed by |
| --- | ---: | ---: | --- |
| Modes 1 and 3 of a pointer held in a variable or reached through a pointer: the closest subobject, trailing arrays as flexible arrays (`-fstrict-flex-arrays`, `strict_flex_array`), a smaller allocation bounding a member, GCC's `-O0` answers | 154 | 0 | `e40ce767a` |
| Library calls that return their destination (`memcpy`, `strcpy`, ...), `strdup` and `strndup` sizes, runtime offsets and loops in static queries, parts of complex objects, declared objects of unknown size, members of a VLA's elements | 197 | 0 | `e5d67f58c` |
| Dynamic queries over several objects, joins and loops; `strdup` sized at run time; VLAs in modes 1 and 3 | 92 | 0 | `7908c5a82` |
| `builtin-dynamic-object-size-0`: `alloc_size`, parameter sizes from `access` and VLA parameters (`test_parmsz*`, `test_loop`), `calloc` of runtime counts, dynamic `strndup`, a vector element's address (GCC answers unknown, bcc the element's object) | 46 | 32 | left |
| `counted_by` (GCC 15; GCC 14 fails these too) | 20 | 20 | left |
| bcc more precise than the test expects: `pr120780` (a member of an allocation smaller than its structure: bcc answers what the allocation holds), `builtin-dynamic-object-size-3`:263 and `-4`:259 (a loop that selects among objects: GCC's dynamic pass falls back to its static 0) | 5 | 7 | sound; not copied |
| A pointer comparison GCC folds (`builtin-object-size-15`:25, `r != (char *) &a + 4`) | 2 | 1 | left (comparison folding is #511's) |
| A loop's trip count (`builtin-object-size-3`:622) | 1 | 1 | left |
| Total | 504 | 61 | |

Tests that compile and run, B1: 10 pass before, 32 after (A1 the same);
the nine tests that pass `-fstrict-flex-arrays` did not compile before.
Passing now: `builtin-object-size-1`, `-2`, `-4`, `-6`, `-7`, `-8`,
`-13`, `-pr101832`, `builtin-dynamic-object-size-1`, `-2`, `-6`, `-7`,
`-8`, `-13`, `-15`, `strict-flex-array-2`, `-3`, `pr101836`, `_1` to `_5`,
besides the ten that passed. In A0 and B0, without bcc's optimizer, 30
pass (12 before), as bcc's unoptimized IR already shows most of what
these `-O2` tests ask; `builtin-object-size-16` and its dynamic twin,
GCC's `-O0` test, pass there and fail in A1 and B1 on two
checks each, where GCC 14 at `-O2` answers mode 3 of `&a2x2[0][0] + 1`
with 3, the rest of the array, while the row holds 1 (GCC PR 77293);
bcc's 1 is the bound the mode promises.

No check that passed on `main` fails now except the seven in the "more
precise" row, each a sound answer closer to the bytes left than GCC's.

### The survey

The survey's runner (`scripts/run_gcc_dg_execute.py`, GCC identity, arms
A0 and B0, `--additional-sources --target-selectors --shouldfail`, the
2,117 applicable sources; `build/scratch.objsize/run-dg.sh`):

| Binary | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: |
| `main` at `b46490278` | 1,967 | 1,969 | 1,967 |
| this branch (`631e56bdb`) | 1,981 | 1,983 | 1,981 |

Fourteen tests change, each fail → pass in both arms, and none passes in
fewer arms: `builtin-object-size-1`, `-6`, `-7`, `-8`, `-13`, `-16`,
`-pr101832`, `builtin-dynamic-object-size-1`, `-6`, `-7`, `-8`, `-13`,
`-16` and `strict-flex-array-3`. The runner applies no `-O` option and
does not pass `-fstrict-flex-arrays` (it lists the option as one bcc
lacks), so the `pr101836` tests and `strict-flex-array-2` still fail
there; with the option and `--opt=bcc` (A1, B1) they pass, as the table
above counts. The runner's own A1 and B1 arms were not run over the whole
survey.

### Generated differential testing

`tools/gen.py` writes 3,816 cases (allocation kind: local, global and
`static` arrays and structures, `malloc`, `calloc`, `__builtin_alloca`,
VLAs, `malloc` of a runtime size and of a size smaller than the
structure, a union, a string literal; access path: the object, members,
elements, trailing arrays; offset form: direct, through a variable, a
constant step, a step back, a runtime offset, a conditional, a forward
and a backward loop, a `memcpy` result; modes 0 to 3; static and
dynamic) and records the true bytes left in the object and in GCC's
closest subobject for the run's arguments (both arms of the
conditional for a static query). `tools/classify.py` checks every answer
against them (modes 0 and 1 must not be smaller, 2 and 3 not larger)
and against a reference compiler:

| bcc | Reference | Same | bcc unknown, reference definite | bcc definite, reference unknown | Both definite, different | bcc unsound | Reference unsound |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GCC identity, `--opt=bcc` | GCC 14.2 `-O2` | 3,532 | 0 | 83 | 177 | 0 | 120 |
| GCC identity, `--opt=bcc` | GCC 13.3 `-O2` | 3,532 | 0 | 83 | 177 | 0 | 120 |
| GCC identity, no optimizer | GCC 13.3 `-O0` | 723 | 0 | 3,069 | 0 | 0 | 0 |
| Clang identity, `--opt=bcc` | Clang 23.1.5 `-O2` | 3,750 | 0 | 42 | 0 | 4 | 4 |

The 177 definite differences from GCC are of two kinds, both sound: 120
where GCC's own answer breaks the bound its mode promises (mode 3 after
pointer arithmetic on a member's address answers the rest of the object,
`s.c + 2` answers 10 where `s.c` has 8 left, and the static mode 3 of
`x ? s.a : s.a + 1` answers 10 where one arm has 9), and 57 where bcc's
answer is the exact bytes left and GCC's a larger upper bound (a step
back after a step forward, `p += 4; p -= 3`, where GCC answers the
bytes before the step). The 83 where GCC says unknown are loops and
unsigned runtime offsets bcc bounds as GCC 15 does, and dynamic queries
of loops. Without optimization GCC answers almost nothing a variable or
an inlined call holds; bcc answers 3,069 of those (every one sound), as
GCC's `-O0` test `builtin-object-size-16` checks only that pointer
arithmetic leaves modes 1 and 3 unknown, which bcc follows. The
four unsound Clang-identity answers are Clang's own (mode 3 of a member
of an allocation smaller than its structure, folded from the type in
Clang's front end), and the 42 are static queries of `x ? p : p + 1`,
which LLVM sometimes folds to a ranged offset it bounds and sometimes
answers as unknown.

### `_FORTIFY_SOURCE`

`tests/integration/fortify_glibc.rs` builds two programs with glibc's
headers at `-D_FORTIFY_SOURCE=2` and `=3`: copies within bounds run
cleanly on every back end with and without `--opt=bcc`, and eight
deliberate overflows, each in a child process, are stopped by glibc
exactly when GCC 13 and 14 at `-O2` stop them. `main` let one through
that GCC stops: `strcpy` into a member through a pointer variable
(`p = r.name; strcpy (p, ...)`) at both levels.

### Review round: bounds over GCC's answers

Review of the branch found answers that break the bound their mode
promises, which bcc copied from GCC, and a compile time quadratic in the
number of dynamic queries. The fixes (`27a2e1a4f`; rules in
`middle-end.md`, "Object sizes") follow the contract over GCC:

- `strndup` of a source with no terminator in its object holds the
  count plus one (`char f[2] = {'x', 'y'}; strndup (f, 2)`: 3, where
  GCC 13 and 14 answer 2; was 2).
- A pointer before its subobject or more than one past its end
  (`container_of`, `sp->b - offsetof (struct S, b)`) answers mode 1 from
  the complete object or as unknown, never 0 (was 0); before its
  object's start mode 0 is unknown.
- Mode 3 of a bounded trailing array or union member reached through a
  pointer answers its declared bytes, not the rest of the object
  (`pu->x` of a union in an array: 4, was 32).
- Dynamic queries find block parameters' incoming edges in an index
  built once per round, and the instructions their answers add are
  placed in one pass per round: 8,000 blocks of queries compile in 8.0 s
  (60.3 s before; `main` 5.9 s for the same file, whose queries it
  leaves unanswered). `compile_resources.rs` bounds the CPU time of
  4,000 blocks of queries against as many plain reads (1.6x now, 7.3x
  before).

These cost GCC's tests the checks of those answers. The survey at
`d46127723`, merged with `main` at `579c24a8a` (#511), arms A0 and B0:

| Binary | A0 pass | B0 pass |
| --- | ---: | ---: |
| this branch at `631e56bdb` | 1,981 | 1,983 |
| this branch at `d46127723` | 1,986 | 1,988 |

Thirteen tests pass that #511 fixed, and eight that passed fail:
`builtin-object-size-1`, `-6`, `-8`, `-13` and their dynamic twins (`-2`
already failed in A0 and B0). `-1` checks `&t.buf[-4]` as 0 in mode 0
and `strndup`'s one-short size; `-6`, `-8` and `-13` differ only in mode
3, where they expect the rest of the object. B1 crashes on three tests
(`20001108-1`, `fastmath-1`, `ifelse-2`) as `main` at `579c24a8a` does.

The generated test, extended to 4,440 cases with unterminated `strndup`
sources, pointers moved back from members (`sp->c - 16`, `(char *)
&sp->b - 12`, with steps and loops) and union members through pointers,
each static and dynamic in modes 0 to 3:

| bcc | Reference | Same | bcc unknown, reference definite | bcc definite, reference unknown | Both definite, different | bcc unsound | Reference unsound |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GCC identity, `--opt=bcc` | GCC 14.2 `-O2` | 3,964 | 35 | 80 | 361 | 0 | 310 |
| Clang identity, `--opt=bcc` | Clang 23.1.5 `-O2` | 4,271 | 118 | 45 | 6 | 4 | 16 |

Of the 361 differences from GCC, 287 are where GCC's answer breaks its
bound, 57 where bcc's is exact and GCC's a larger maximum, and 17 where
bcc's maximum is larger (the `strndup` copy's byte, the structure a
member is moved back to); the 35 unknowns are pointers moved before
their object or subobject. The four unsound Clang-identity answers are
still Clang's own mode 3.

`--opt=bcc --emit=ir` of programs that ask no object size
(`tests/fixtures/programs` and every fourth `gcc.c-torture/execute`
test, both identities) is byte-identical to `main` at `579c24a8a` in
1,132 of 1,134 cases. `x86_intrinsics_programs.c` keeps three more
16-byte stack slots in `main` under both identities: `main` already
passes `subobject` hints into `always_inline` intrinsics, and the
branch's address analysis (`addresses.rs`) now reads a hint as its
pointer at offset 0, so `sroa` judges the hinted slot differently.
The program prints the same output.

### What is left

- `alloc_size`, the sizes of pointer parameters GCC takes from `access`
  attributes and VLA parameters, `calloc` of runtime counts in dynamic
  queries, and dynamic `strndup` (`builtin-dynamic-object-size-0`, `-20`).
- `counted_by`, which is GCC 15's (`flex-array-counted-by-2` to `-5`; GCC
  14 rejects `__alignof` of `-2`'s flexible member less strictly than bcc,
  which refuses it as an incomplete type).
- A loop's trip count, and pointer comparisons GCC folds.
- Answers bcc does not copy because they exceed the bytes left in mode 3
  (`builtin-object-size-16` with optimization), or because bcc's are more
  precise than GCC's (`pr120780`).

## Object sizes, second round (`agent/object-size-2`, 2026-12-13)

What the first round left (`alloc_size`, parameter sizes, runtime
`calloc`, dynamic `strndup`), taken on from `main` at `1b84b93fc`; rules and
why each is sound in `middle-end.md` ("Object sizes"). Tools and results
are in `build/scratch.objsize2` (the first round's `tools/`, extended).

### Failing checks by cause (B1, GCC identity)

The 47 object-size tests, each check compared with GCC 14.2's answer
(`tools/measure.py`, `--flex`, arms A0, B0, A1 and B1). Before: `main` at
`1b84b93fc`; after: this branch.

| Cause | Before | After | |
| --- | ---: | ---: | --- |
| `alloc_size` (`test_malloc`, `_long`, `test_calloc`) | 3 | 0 | fixed |
| `calloc` of runtime counts in dynamic queries | 3 | 0 | fixed |
| A conditional over a VLA and another object (`condphi4`, `calloc_condphi`): the VLA's name made the operand count as variably modified | 4 | 0 | fixed |
| Dynamic `strndup` of a runtime count | 2 | 0 | fixed |
| Members of a structure with a member of variable size (`&s.b`): the structure answered from its start, which also broke modes 2 and 3 | 2 | 0 | fixed |
| A member of a VLA element past the array's end (`&bin[48].c[4]`, mode 1) | 1 | 0 | fixed |
| Pointer parameters sized by `access` and VLA bounds (`test_parmsz*`, `test_loop`) | 16 | 16 | not copied: below the object for modes 0 and 1 |
| A vector element's address (`pr105736`): GCC unknown, bcc the element's object | 1 | 1 | sound; not copied |
| GCC answers the first round chose not to copy (`builtin-object-size-1`, `-2`, `-6`, `-8`, `-13` and twins) | 81 | 81 | not copied |
| bcc more precise (`pr120780`, `builtin-dynamic-object-size-3`:263, `-4`:259) | 7 | 7 | sound; not copied |
| `counted_by` (GCC 15) | 22 | 22 | left |
| A pointer comparison GCC folds, a loop's trip count (`builtin-object-size-15`:25, `-3`:622) | 2 | 2 | left |
| Total | 144 | 129 | |

A1 matches B1 (144 → 129); without the optimizer, A0 and B0 go from 169
to 144, the same 15 checks and ten more of `builtin-object-size-2` and
`-4` (mode 1 of members of VLA elements, `&vara[5].a[4]`, which the
deferral now answers). No check that passed fails, in any arm.

Parameter sizes are GCC 14's dynamic answers from `access (mode, ref,
size)` and from array parameter bounds (`char p[n]`, `char p[static n]`;
GCC 13 reads only `access`, and neither reads a constant `[static 8]`), in
every mode. A probe passing a 100-byte buffer with `n = 10` gets 10 in mode
0 from GCC 14: the size bounds the access (GCC manual: "The actual size of
the access may be less but it must not be more"), not the object, and C99
§6.7.5.3p7 makes an array parameter a pointer, so a fortified copy within
the buffer would abort. The test itself expects 160 for a 168-byte array.
Only `[static n]` promises something, a lower bound for modes 2 and 3,
which GCC's tests do not check; bcc leaves parameters unknown.

### Generated differential testing

`tools/gen.py` adds 3,384 cases to the first round's 4,440: `alloc_size`
allocators of one and two arguments, constant and runtime, through a
function, a function pointer, a typedef'd pointer and a structure pointer;
`calloc` of a runtime count; `__builtin_alloca_with_align`; `strndup` of a
runtime count; and pointer parameters with `access`, a VLA bound, `[static
10]` and `[static n]`; each access path, offset form, mode 0 to 3, static
and dynamic.

| bcc | Reference | Same | bcc unknown, reference definite | bcc definite, reference unknown | Both definite, different | bcc unsound | Reference unsound |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| GCC identity, `--opt=bcc` | GCC 14.2 `-O2` | 6,878 | 321 | 166 | 459 | 0 | 505 |
| GCC identity, `--opt=bcc` | GCC 13.3 `-O2` | 7,062 | 137 | 166 | 459 | 0 | 397 |
| Clang identity, `--opt=bcc` | Clang 23.1.5 `-O2` | 7,556 | 118 | 144 | 6 | 4 | 16 |

The 184 more unknowns against GCC 14 than GCC 13 are the parameter cases
GCC 14 sizes, 108 of them below the object. The four unsound
Clang-identity answers are the first round's (mode 3 of a member of an
allocation smaller than its structure, Clang's own answer); none is of
mode 0 or 1.

### `_FORTIFY_SOURCE`, compile time and code

`fortify_overflows.c` gains a custom `alloc_size` allocator copied one byte
past (stopped at both levels) and runtime one- and two-argument allocators
(stopped at level 3 only), exactly as GCC 13.3 and 14.2 at `-O2` stop them;
`fortify_in_bounds.c` copies up to the end of such an object and from one
past it. `compile_resources.rs` bounds 4,000 blocks of `alloc_size` calls
with queries against as many without (1.43 times as long in a debug build).
`--opt=bcc --emit=ir` of programs that ask no object size (the 1,142 runs
of `tests/fixtures/programs` and every fourth torture test, both
identities) is byte-identical to `main`.

The survey's runner (GCC identity, all three fidelity flags, arms A0, B0,
A1 and B1, 2,117 sources; `build/scratch.objsize2/run-dg.sh`) gives the
same class for every source and arm on `main` at `1b84b93fc` and on this
branch: 1,993, 1,995, 1,991 and 1,994 pass. The object-size checks fixed
here sit in tests that still fail there on the parameter checks, and the
runner applies no `-O` option. A1 and B1 crash on `20001108-1`,
`fastmath-1` and `ifelse-2` in both, the `gvn` bug #514 fixes.

## Sibling calls (`agent/sibling-calls`, 2026-12-13)

The seven tests the triage filed under `-foptimize-sibling-calls`
(`sibcall-1`, `-2`, `-3`, `-4`, `-6`, `-9` and `-10`) check at `-O2` that a
call in tail position reuses its caller's frame: a self- or mutually
recursive `void` function's leaf call finds its local at the same address
at depth 0 and 7 (or 8), and an indirect call's callee sees its caller's
caller's return address. `sibcall-7` checks the opposite under
`-fno-optimize-sibling-calls`, and `sibcall-8` passes either way.

bcc now makes sibling calls (`middle-end.md`, "Sibling calls"): the
optimizer marks calls in tail position whose callee cannot reach the
caller's frame, on by default whenever the bcc optimizer runs (GCC turns
the option on at `-O2`), and the option turns the marking on or off at every
level; the native back end jumps after its epilogue, LLVM gets `tail`, the
interpreter replaces the frame. The runner drops `-O2`, so arms A0 and B0
run without the optimizer; it now passes `-foptimize-sibling-calls` and
`-fno-optimize-sibling-calls` through (`LANGUAGE_FLAGS`), which is what
these tests state, and LLVM makes the `tail` calls sibling calls at `-O0`
too. GCC itself does nothing for the option at `-O0`; the tests ask for
`-O2`, which the runner leaves out.

Run with the tracked runner, all three fidelity flags, GCC identity, arms
A0 and B0, three workers, a 60-second deadline (`build/scratch.tail/dg-final`,
dev-profile binary `cef71ed9d`), against this round's `886521b9a` run
above: A0 passes 1,980 → 1,987 and B0 1,982 → 1,989; the seven tests pass in
both arms and no test changes otherwise. All seven also pass in A1 and B1
(with `--opt=bcc`, by default), and `sibcall-7` passes with
`-fno-optimize-sibling-calls` in all four arms. The interpreter makes the
calls but cannot pass the tests that compare stack addresses, since its
objects are not on a machine stack (`sibcall-6` passes there).

The GCC torture `execute` survey on arms A1 and B1 (`--opt=bcc`, where the
optimizer marks sibling calls in every program), both identities, top level
and recursive (`build/scratch.tail/execute-final-*`), against the
2026-12-12 baseline: no source passes in fewer arms; Clang identity top
level 1,581 / 1,582 and GCC 1,666 / 1,668 as before, recursive one more in
each (`ieee/fp-cmp-7`, and `ieee/compare-fp-3` under GCC's), which #509
fixed after the baseline.

## Fifth round (`agent/gccdg-gaps-5`, 2026-12-13)

The single-cause gaps of the triage, and the folds the tests assert, taken
on from `main` at `5d611f951`. Run with the tracked runner, all three
fidelity flags, GCC identity, arms A0, B0, A1 and B1, three workers, a
60-second deadline (`build/scratch.dg5/run-dg.sh`, dev-profile binaries),
counted over the 2,117 applicable sources (`tools/count4.py`):

| Binary | A0 pass | B0 pass | A1 pass | B1 pass | Pass in all four |
| --- | ---: | ---: | ---: | ---: | ---: |
| `main` at `5d611f951` | 1,993 | 1,995 | 1,994 | 1,997 | 1,990 |
| this branch at `425894a34` | 1,999 | 2,001 | 2,001 | 2,003 | 1,996 |

Seven tests change and none passes in fewer arms: `alias-7`,
`c2y-complex-1`, `c2y-imaginary-constants-11`, `pr56078`, `pr87054` and
`torture/pr50444` fail → pass in all four arms; `fwrapv-2` passes in A1 as
well as B1 (the division rule below); `cwsc1` goes from a refusal to a wrong
result (below). The later `22b247d33` changes only code structure.

### The 127 failures on `main`

Each test failing in an arm is counted once. Since the fourth round's 150
(`main` at `352890b9b`), the sibling-call (7), `-mgeneral-regs-only` (6),
stack-protector, `-fshort-wchar`, `weakref`, `__atomic_is_lock_free` and
`-mms-bitfields` rows emptied and the object-size row went from 34 to 30;
no new cause appeared.

| Class | Tests | Cause | Tests by name |
| --- | ---: | --- | --- |
| R | 6 | fixed here | `alias-7`, `c2y-complex-1`, `c2y-imaginary-constants-11`, `pr56078`, `pr87054`, `torture/pr50444` |
| R | 1 | builtin implemented; the test reads the chain through an uninitialized register variable (GCC only) | `cwsc1` |
| R | 5 | left | `builtin-counted-by-ref-1`, `c23-attr-reproducible-5`, `c23-attr-unsequenced-5`, `torture/bfloat16-complex`, `torture/no-callee-saved-run-1a` |
| O | 30 | object sizes, counted_by, -fstrict-flex-arrays | `builtin-dynamic-object-size-0`, `builtin-dynamic-object-size-1`, `builtin-dynamic-object-size-13`, `builtin-dynamic-object-size-15`, `builtin-dynamic-object-size-16`, `builtin-dynamic-object-size-2`, `builtin-dynamic-object-size-20`, `builtin-dynamic-object-size-3`, `builtin-dynamic-object-size-4`, `builtin-dynamic-object-size-5`, `builtin-dynamic-object-size-6`, `builtin-dynamic-object-size-8`, `builtin-dynamic-object-size-pr120780`, `builtin-object-size-1`, `builtin-object-size-13`, `builtin-object-size-15`, `builtin-object-size-16`, `builtin-object-size-2`, `builtin-object-size-3`, `builtin-object-size-4`, `builtin-object-size-6`, `builtin-object-size-8`, `flex-array-counted-by-2`, `flex-array-counted-by-3`, `flex-array-counted-by-4`, `flex-array-counted-by-5`, `pr101836`, `pr101836_1`, `pr101836_2`, `pr101836_3` |
| O | 22 | a GCC fold or optimization the test asserts | `20031102-1`, `addr_equal-1`, `builtin-bswap-12`, `builtins-32`, `fold-cstring`, `fold-cvect`, `fwrapv-2`, `loop-2`, `noreturn-8`, `pr19633-1`, `pr27959-2`, `pr27959`, `pr48837`, `pr61441`, `pr88598-3`, `signbit-6`, `strlenopt-81`, `torture/builtin-math-7`, `torture/pr27302-2`, `torture/pr27302`, `va-arg-pack-len-1`, `vrp-overflow-1` |
| O | 12 | _Float128x | `torture/float128x-basic`, `torture/float128x-builtin-issignaling-1`, `torture/float128x-builtin`, `torture/float128x-complex`, `torture/float128x-floath`, `torture/float128x-nan-floath`, `torture/float128x-nan`, `torture/float128x-tg-2`, `torture/float128x-tg-3`, `torture/float128x-tg`, `torture/fp-int-convert-float128x-timode`, `torture/fp-int-convert-float128x` |
| O | 10 | GIMPLE front end | `gimplefe-14`, `pr109732`, `pr119071`, `pr80170`, `pr93820-2`, `pr98211`, `torture/20191011-1`, `torture/pr117363-1`, `torture/pr89595`, `torture/pr93586` |
| O | 7 | -fexceptions with unwind.h | `cleanup-10`, `cleanup-11`, `cleanup-12`, `cleanup-13`, `cleanup-5`, `cleanup-8`, `cleanup-9` |
| O | 7 | -fsplit-stack | `pr85388-1`, `pr85388-2`, `pr85388-3`, `split-1`, `split-2`, `split-3`, `split-5` |
| O | 3 | -frounding-math | `torture/fp-double-convert-float-1`, `torture/fp-uint64-convert-double-1`, `torture/fp-uint64-convert-double-2` |
| O | 7 | one option each | `atomic-noinline`, `bitfld-9`, `gcov-info-to-gcda`, `sinatan-1`, `spec-options`, `torture/bfloat16-builtin-issignaling-1`, `utf8-1` |
| O | 4 | ilp32 or GCC's default flags | `attr-ms_struct-1`, `attr-ms_struct-2`, `pragma-align`, `strlenopt-64` |
| O | 4 | type-based alias analysis | `alias-14`, `gnu23-tag-alias-2`, `gnu23-tag-alias-5`, `gnu23-tag-alias-7` |
| O | 2 | -flto | `gnu23-tag-alias-3`, `pr114713` |
| O | 4 | one each (plan9, GCC 15 nullptr default, -fshort-enums, [*] literal) | `anon-struct-12`, `torture/pr119973`, `torture/pr71598-2`, `vla-stexp-2` |
| O | 2 | effective target or dg-shouldfail the runner does not evaluate | `atomic-store-6`, `field-merge-6` |
| G | 1 | fails with GCC 13.3 | `pr119151` |

### The R class, one commit each

| Cause | Test | Change |
| --- | --- | --- |
| A designator into a flexible array member | `pr56078` | Under the GCC identity a designator may lead into the member of a static object's own initializer (`.b[2] = 'a'`), which extends it as its own list would; the symbol is sized as GCC 14 sizes it (`{ 1, .b[5] = 1 }` is 10 bytes), `sizeof` unchanged. GCC refuses it in an automatic object and in a nested structure, Clang everywhere, and so does bcc (`language-standards.md`, "A designator into a flexible array member") |
| `__int128` for `x` | `pr87054` | A 16-byte value takes a whole SSE register for `x`: `__int128`, `__float128` and vectors (GCC and Clang), `_Decimal128` and 16-byte arrays, structures and unions (GCC only). LLVM gets `i128`/`fp128` with `x`; the native back end loads the register from a temporary with `movups` and stores outputs from it |
| An SSE builtin | `torture/pr50444` | GCC's `__builtin_ia32_{and,andn,or,xor}{ps,pd}` and `__builtin_ia32_p{and,andn,or,xor}128` (GCC identity, x86), expanded into bitwise operations on 64-bit halves, so the interpreter runs them too |
| Aliases of assembler labels | `alias-7` | Alias targets resolve by symbol, an assembler label replacing the C name, as both compilers resolve them; an alias's own label names the emitted alias |
| `1ill` | `c2y-imaginary-constants-11` | The `i` or `j` of an imaginary integer constant may stand anywhere among its suffix letters, not between the two `l`s of `ll`, as in GCC and Clang. The test's subject, N3298's diagnostic for integer imaginary constants in C2y, is a `-pedantic` warning; bcc reports every imaginary constant as a GNU extension |
| `++` on a complex operand | `c2y-complex-1` | `++` and `--` step the real part and keep the imaginary part, sign of zero included (C2y's N3259, Ballman; implemented by GCC 15). GCC 14 and Clang take it in every mode with a `-pedantic` warning, each in its own words, which bcc gives before C2y; in C2y it is silent under both identities, the precedent of named loops and `if` declarations |
| `__builtin_call_with_static_chain` | `cwsc1` | Implemented under both identities (Clang 23 has it too): the call is made through the callee's address with the chained signature, so the chain is in `%r10` (LLVM `nest`) on every back end; the interpreter lets a callee that takes no chain ignore it. Misuse is refused in each compiler's words. The test still fails, as it does with Clang 23: it reads the chain through an uninitialized local register variable, which GCC reads from `%r10` and bcc does not (a local register variable is its register only as an `asm` operand). GCC 13 and 14 pass no chain on a direct call to a function that takes none, where Clang and bcc pass it |

Left:

- `__BC__` (`torture/bfloat16-complex`): complex `_Float16` through
  `mode (HC)` does not work either: bcc's `mode` attribute knows `SF`, `DF`,
  `XF`, `TF` and `KF` and their complex forms, not `HF`, `HC`, `BF` or `BC`,
  though GCC 14 takes all four on x86-64 and Clang 23 takes `HF`/`HC` (as
  `__fp16`, not `_Float16`). `BC` needs a complex `__bf16` type, which bcc
  lacks (GCC 14 spells it only through the mode; Clang refuses
  `_Complex __bf16`): a new scalar type through layout, arithmetic and the
  ABI.
- `__builtin_counted_by_ref` (`builtin-counted-by-ref-1`) and
  `__builtin_has_attribute` with `reproducible`/`unsequenced`
  (`c23-attr-*-5`): GCC 15's.
- `no_callee_saved_registers` (`torture/no-callee-saved-run-1a`, GCC 14):
  LLVM 23 has the function attribute `"no_callee_saved_registers"` (the
  callee saves nothing; a caller of a declaration carrying it saves `%rbx`,
  `%rbp` and `%r12`-`%r15` around the call, checked with LLVM 23.1.5), and
  the native back end could clobber every register at such a call and skip
  the callee's saves. But GCC makes it a property of the function type, and
  bcc keeps calling conventions out of its function types: a call through a
  pointer would not know to save the registers, so taking such a function's
  address would have to be refused, and GCC 14's callee at `-O2` also uses
  `%rbp` without saving it, which a caller keeping a frame pointer must then
  save. Not started; still refused by name ("calling conventions").

### The folds the tests assert

The 22 tests of the fold class, each built with GCC 14.2 (`-S`, linked by
GCC 13) at `-O0` and at its own level, Clang 23.1.5 at `-O0`, and bcc's
unoptimized and optimized IR (`build/scratch.dg5/folds/`):

| Test | Fails in | What the test needs | GCC 14 `-O0` | Class |
| --- | --- | --- | --- | --- |
| `20031102-1`, `pr27959`, `pr27959-2`, `pr48837` | all | inlining a C99 inline-only definition, whose body bcc's IR does not have | no | optimizer (inline-only bodies), not a fold |
| `addr_equal-1` | all | distinct objects and functions compare unequal, `p != p` is false, a non-weak alias equals its target, a `__builtin_constant_p` answered after inlining | partly (it still aborts) | GCC-specific overall |
| `builtin-bswap-12` | all | a 128-bit load forwarded from two 64-bit stores to a union | no | optimizer (store forwarding) |
| `builtins-32` | all | plainly declared `signbit`, `signbitf`, `signbitl` taken as GCC's library builtins | no | GNU implicit builtin |
| `fold-cstring`, `fold-cvect` | all | bcc folds every read; the unused internal object that names the undefined symbol remains | no | optimizer (unused internal globals) |
| `loop-2` | all | none: it passes with gcc.dg's default `-ansi -pedantic-errors`, which the runner does not apply to a test without `dg-options` | — | runner |
| `noreturn-8` | all | inferring that a function never returns | no | optimizer |
| `pr19633-1` | all | alias analysis of a by-value structure, a global and a stack slot | no | optimizer |
| `strlenopt-81` | all | GCC's string-length pass | no | GCC-specific |
| `torture/builtin-math-7` | all | the complex product `(1+ε)(1-ε)` folded correctly rounded (MPC), real part `-0x1p-104` where bcc folds 0 | yes | GCC-specific rounding |
| `torture/pr27302` | A0, B0 | `(a < b) != (b > a)` is 0 | yes | already folded by `--opt=bcc` (A1, B1 pass) |
| `torture/pr27302-2` | all | `a - C < b` ⇔ `a - (C - 1) <= b` and its siblings, under undefined signed overflow | yes | GCC-specific canonicalization |
| `vrp-overflow-1` | all | ranges from earlier branches, `x <=u x - C` rules | no | value ranges |
| `fwrapv-2` | A0, B0 (A1 before) | `(2 * x) / 2` is `x` where signed overflow is undefined | yes | optimizer: rule 10 below; A1 now passes |
| `signbit-6` | all | `(-x) >> 31` as `-(x > 0)`, which assumes no overflow; and `optimize ("O0")` on one function | no | GCC-specific |
| `va-arg-pack-len-1` | A0, B0, A1 | `__builtin_constant_p` of an argument answered after `always_inline` expansion, which the LLVM arm does before the query is closed | no | pass ordering |
| `pr61441` | all | `(float) fabs ((double) f)` as `fabsf (f)`, which keeps a signaling NaN the conversion quiets | yes | GCC-specific (not sound for sNaN) |
| `pr88598-3` | all | `x * 0` as `+0` under `-fno-signed-zeros`, wrong for `-0`, NaN and infinities | no | GCC-specific |

None of them needs a front-end fold of plain C semantics: of the five GCC
folds at `-O0`, `pr27302` is already folded by the optimizer, `pr27302-2`
and `fwrapv-2` rely on undefined signed overflow (bcc's front end has no
such layer; its IR carries the fact as `nsw`), `pr61441` changes the value
of a signaling NaN, and `builtin-math-7` asks for GCC's correctly rounded
complex arithmetic. Two general, sound folds came out of the analysis and
are implemented, each with unit tests:

- `fold` and `sccp` decide a pointer compared with itself as they do an
  integer (`p == p`, `p <= p`), which `addr_equal-1` asserts among others.
- `combine` rule 10: `sdiv (imul nsw x, c), c` and `udiv (imul nuw x, c), c`
  are `x` for a constant `c` other than 0 (`fwrapv-2`); a wrapping product
  stays, so `-fwrapv` keeps `(2 * INT_MAX) / 2` at -1.

`scripts/gcc_identity_differential.py`, seeds 1 to 2,000, both identities
(`build/scratch.dg5/diff1`): every bcc arm agrees with the interpreter's
reference on all 2,000 GCC-identity programs and the 1,103 the Clang identity
takes. The seven findings are in the reference compilers' arms (six where
GCC 14 at `-O2` differs, one where GCC 13 at `-O0` raises a flag), the same
seven with `main`'s binary.

The GCC torture `execute` survey on arms A1 and B1 (`--opt=bcc`), recursive,
both identities (`build/scratch.dg5/execute-*`), gives the same class for
every source with `main` at `5d611f951` and with this branch at `425894a34`:
Clang identity 1,650 / 1,651 of 1,890 (top level 1,581 / 1,582 of 1,677), GCC
identity 1,734 / 1,736 (top level 1,666 / 1,668), as in the sibling-call
round.

Left for later, by the analysis above: inline-only bodies for the optimizer
(four tests), removing unused internal globals (two), answering
`__builtin_constant_p` after `always_inline` expansion on the LLVM arm (one),
the runner's default `-ansi -pedantic-errors` (one), store forwarding and
alias analysis (two), value ranges and noreturn inference (two).

### Review round (2026-12-14)

A review of `bf2f037d3` confirmed the folds (`-fwrapv`, 8 to 128 bits,
pointers one past the end), the flexible array objects' bytes, sizes and
`__builtin_object_size`, the twelve SSE builtins and the ordinary imaginary
suffixes, and found these; each is fixed with a regression test in
`tests/integration/gcc_dg_regressions.rs`:

- **Nested static chain calls.** Lowering kept one pending chain for the
  next call, so `__builtin_call_with_static_chain (g
  (__builtin_call_with_static_chain (f (), &b)), &a)` passed `&b` to `f` and
  nothing to `g`. Each chain now waits for its own call expression; an
  argument, the chain, the callee, `?:`, a comma and a statement expression
  each hold a nested builtin in `gcc_dg_static_chain_nesting.c`, whose
  output GCC 14 (`-O0`, `-O2`) and Clang 23 print too.
- **WebAssembly.** A chained `call_indirect` trapped on the callee's table
  signature; the back end refuses it by name, as Clang 23 does.
- **Trampolines in the interpreter.** An explicit chain through a pointer to
  a nested function stopped with "indirect call with the wrong signature";
  the trampoline's chain now replaces it, as GCC's trampolines overwrite
  `%r10` (GCC 14 prints the nested function's result).
- **Aliases of shared symbols.** A declaration of the symbol by its C name
  after a labelled definition (`int f (void) __asm__ ("g"); ... extern int
  g (void);`) hid the definition; the definition now wins in any order.
  Over the reviewer's fifteen alias probes, each bcc identity and back end
  now accepts exactly what GCC 14 accepts, except `al_cross.c`, which
  defines `g` twice (a function labelled `g` and an object `g`): GCC's
  assembly fails ("symbol `g' is already defined") and bcc refuses it by
  name.
- **`x` with an array input.** An input is an rvalue, so an array or
  function is its address, which GCC and Clang hold in an SSE register;
  lowering had no SSE type for a pointer.
- **`++` on an `_Atomic` complex operand** reaches lowering, which refuses
  every atomic complex object; the refusal now says "atomic complex
  objects". Implementing them (libatomic's 16-byte loads and
  compare-exchanges, as GCC 14 calls them) is not a small addition to
  lowering, which refuses the type wherever it appears; left.
- IR tests pin the folds' edges: factors -1 and the minimum, `exact`
  divisions, products with the other wrap flag only, a poison factor, and
  every predicate of a self-compared pointer.

## Rerun on `main` at `5182d6a62` (2026-12-14)

Run with the tracked runner (`scripts/run_gcc_dg_execute.py`), GCC identity,
three workers, a 60-second deadline, on the dev-profile binary of `main`
after #520 (`build/scratch.survey1214/runs.sh`, which also reran the torture,
`dfp` and WebAssembly surveys:
[2026-12-14 torture record](gcc-torture-execute-linux-2026-12-14.md)). Both
countings of the rounds above, over the 2,117 applicable sources:

| Binary | Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `main` at `1d5c04dd2` (2026-12-12) | none | 1,948 | 1,950 | | | 1,948 |
| `main` at `5182d6a62` | none | 1,977 | 1,979 | | | 1,977 |
| `main` at `1d5c04dd2` (2026-12-12), rerun now | all three | 1,971 | 1,971 | 1,969 | 1,970 | 1,965 |
| `agent/gccdg-gaps-5` at `425894a34` (fifth round) | all three | 1,999 | 2,001 | 2,001 | 2,003 | 1,996 |
| `main` at `5182d6a62` | all three | 1,999 | 2,001 | 2,001 | 2,003 | 1,996 |

The flagless rows are the 2026-12-12 rerun's counting; its run used the
untracked selection lists and `run_gcc_torture_execute.py`, and the tracked
runner selects the same 2,117 tests (`gcc.dg` 1,002 / 1,003 / 1,002 of
1,104, `gcc.dg/torture` 975 / 976 / 975 of 1,013 now). The 2026-12-12
binary's all-flags row was measured for this rerun: it is today's runner
over that binary, so the tests whose options bcc learned since (the
`sibcall` tests' `-foptimize-sibling-calls`, `-fshort-wchar`,
`-fstack-protector-explicit`) are front-end errors there ("unexpected
argument"), as they were for the binary itself. That binary looks for its
bundled Clang at the path of its deleted worktree; a symbolic link from
that path to the same pinned LLVM 23.1.5 let it link, and was removed after
the run.

**No test passes in fewer arms than before** in either comparison, and
`main` agrees with the fifth round's branch run test for test in all four
arms. Every failing arm fails with the message it had there except
`c23-attr-reproducible-5` and `c23-attr-unsequenced-5`, which #517's
refusal of `__builtin_has_attribute` by name now stops at the builtin
("`__builtin_has_attribute` is not supported") instead of at its unknown
operand.

Changes without the runner's flags, arms A0 and B0, since 2026-12-12 (32
tests, every one in both arms):

| PR | Tests | Change |
| --- | --- | --- |
| #511 | `bf-ms-layout`, `torture/pr68037-1`, `-2`, `-3`, `torture/pr98219-1`, `-2` | fail → pass: the runner passes `-mms-bitfields` and `-mgeneral-regs-only` |
| #511 | `fshort-wchar`, `ssp-1`, `ssp-2`, `stackprotectexplicit1` | fail → pass |
| #511 | `atomic-lockfree` (wrong result → link error), `attr-weakref-1` (front-end error → link error) | both pass with `--additional-sources`, which builds the auxiliary source each needs |
| #512 | `builtin-object-size-7`, `-16`, `-pr101832`, `builtin-dynamic-object-size-7`, `-16`, `strict-flex-array-3` | fail → pass |
| #513 | `sibcall-1`, `-2`, `-3`, `-4`, `-6`, `-9`, `-10` | fail → pass |
| #518 | `alias-7`, `c2y-complex-1`, `c2y-imaginary-constants-11`, `pr56078`, `pr87054`, `torture/pr50444` | fail → pass |
| #518 | `cwsc1` | lowering refusal → wrong result (the fifth round's R row) |

Changes with all three flags, arms A0, B0, A1 and B1, from the 2026-12-12
binary (37 tests):

| PR | Tests | Change |
| --- | --- | --- |
| #511 | `atomic-lockfree`, `attr-weakref-1`, `fshort-wchar`, `ssp-1`, `ssp-2`, `stackprotectexplicit1` | fail → pass in all four (`ssp-1`, `-2` passed in A0 and A1 before) |
| #512 | `builtin-object-size-7`, `-pr101832`, `builtin-dynamic-object-size-7`, `strict-flex-array-3` | fail → pass in all four |
| #512 | `builtin-object-size-16`, `builtin-dynamic-object-size-16` | fail → pass in A0 and B0 (A1 and B1: GCC's `-O2` answer bcc does not copy, above) |
| #512 | `builtin-object-size-4`, `builtin-dynamic-object-size-15` | fail → pass in A1 and B1 (bisected on the kept binaries of #511 and #512, B1 built through `--emit=asm`) |
| #513 | `sibcall-1` to `-4`, `-6` to `-10`, `stack-check-7`, `-8`, `pr47028` | front-end error → pass: the runner passes `-foptimize-sibling-calls` and `-fno-optimize-sibling-calls`, which bcc now takes |
| #514 | `20001108-1`, `fastmath-1`, `ifelse-2` | compiler crash in A1 and B1 (`gvn`) → pass |
| #518 | `alias-7`, `c2y-complex-1`, `c2y-imaginary-constants-11`, `pr56078`, `pr87054`, `torture/pr50444` | fail → pass in all four |
| #518 | `fwrapv-2` | passes in A1 as well as B1 (`combine` rule 10) |
| #518 | `cwsc1` | lowering refusal → wrong result |

### Remaining failures (all flags)

121 tests fail in at least one of the four arms (127 on `main` at
`5d611f951`, the fifth round's count; 152 for the 2026-12-12 binary under
today's runner). They are the fifth round's 127 minus its six R fixes, each
under the cause that round gave it; no new cause appeared:

| Class | Tests | Cause |
| --- | ---: | --- |
| R | 2 | GCC 14 features: `mode (BC)`, a complex `__bf16` (`torture/bfloat16-complex`; `HF`, `HC` and `BF` are refused too); the `no_callee_saved_registers` calling convention (`torture/no-callee-saved-run-1a`, refused by lowering) |
| R | 3 | `__builtin_has_attribute` (GCC 9 on), which bcc refuses by name, asked about GCC 15's `reproducible` and `unsequenced` (`c23-attr-reproducible-5`, `c23-attr-unsequenced-5`; GCC 14 rejects these attributes too); GCC 15's `__builtin_counted_by_ref` (`builtin-counted-by-ref-1`, refused by lowering) |
| R | 1 | `cwsc1`: the builtin works; the test reads the chain through an uninitialized local register variable, which only GCC reads from `%r10` (Clang 23 fails it too) |
| O | 30 | object sizes: GCC answers bcc does not copy, `counted_by` (GCC 15), parameter sizes from `access` and array bounds, a loop's trip count, a pointer comparison GCC folds |
| O | 22 | a GCC fold or optimization the test asserts (the fifth round's "The folds the tests assert": the optimizer's inline-only bodies 4, unused internal globals 2, store forwarding and alias analysis 2, value ranges and noreturn inference 2, pass ordering 1, the runner's default flags 1, folds only `--opt=bcc` makes, so A0 and B0 fail, 2 (`torture/pr27302`, `fwrapv-2`), GCC-specific folds, canonicalizations and implicit builtins 8) |
| O | 12 | `_Float128x`, which GCC 14 does not support on x86-64 either |
| O | 10 | GCC's GIMPLE front end |
| O | 7 | `-fexceptions` cleanups through `unwind.h` |
| O | 7 | `-fsplit-stack` |
| O | 3 | `-frounding-math` |
| O | 7 | one option each: `-fno-inline-atomics`, `-funsigned-bitfields`, `-fprofile-arcs`, `-Ofast`, `--specs`, `-fexec-charset`, and LLVM 23's `-O0` `bf16` legalization (`torture/bfloat16-builtin-issignaling-1`, A0 only) |
| O | 4 | `ilp32` or GCC's default flags |
| O | 4 | type-based alias analysis |
| O | 2 | `-flto` |
| O | 4 | one each: `-fplan9-extensions`, GCC 15's `nullptr` default, `-fshort-enums`, `[*]` in a compound literal |
| O | 2 | an effective target or `dg-shouldfail` the runner does not evaluate (`atomic-store-6` in the LLVM arms, `field-merge-6` in A1 and B1) |
| G | 1 | `pr119151` fails with GCC 13.3 too |
| | 121 | |

By arm: 51 tests are wrong results in all four arms, 41 front-end errors in
all four, 17 link errors in all four, 2 lowering refusals in all four, and 10
differ by arm (`atomic-store-6`, `builtin-object-size-4`, `-16`,
`builtin-dynamic-object-size-15`, `-16`, `field-merge-6`, `fwrapv-2`,
`va-arg-pack-len-1`, `torture/bfloat16-builtin-issignaling-1`,
`torture/pr27302`), each for the reason the fifth round and the
optimized-arms record give.

Of these, bcc lacks a GCC 14 feature in two tests, each with its own cause
(`mode (BC)` and `no_callee_saved_registers`), and in two more lacks
`__builtin_has_attribute`, though those tests also need GCC 15's
attributes; `__builtin_counted_by_ref` is GCC 15's. The largest causes left
that bcc could take on are options: `-fexceptions` with `unwind.h` (7),
`-fsplit-stack` (7) and `-frounding-math` (3), each a subsystem of its own
(the fourth round's "Left, and why"), then the optimizer's inline-only
bodies (4).

## Dynamic rounding modes (`agent/rounding-math`, 2026-12-14)

The three tests the fifth round left under `-frounding-math`
(`torture/fp-double-convert-float-1`, `fp-uint64-convert-double-1` and
`-2`) pass in all four arms. They change the rounding mode with
`fesetround` and convert constants after it (`float f = 1.3;`, a
`uint64_t` constant to `double`); bcc now accepts `-frounding-math`, keeps
such a conversion for run time where the environment is accessible, and
the runners pass the option through (`middle-end.md`, "Dynamic rounding
modes"). The interpreter, which refused `fesetround` by name, passes them
too.

Rerun with the branch's binary against the 2026-12-14 rerun of `main`
(`5182d6a62`), same runner flags:

| Run | Arms | Before | After |
| --- | --- | ---: | ---: |
| gcc.dg, no runner flags | A0, B0 | 1977, 1979 | 1980, 1982 |
| gcc.dg, `--additional-sources --target-selectors --shouldfail` | A0, B0, A1, B1 | 1999, 2001, 2001, 2003 | 2002, 2004, 2004, 2006 |

No other test changed class in any arm. The torture `execute` surveys of
the same record (both identities, top level and recursive, with and
without `.x` options, six arms) are unchanged, test for test, and the
decimal floating tests stay at 79 of 80 in the interpreter and 80 of 80 in
the compiled arms.

The causes left that bcc could take on are now `-fexceptions` with
`unwind.h` (7) and `-fsplit-stack` (7).

## Rerun on `main` at `13469eb03` (2026-12-16)

Run as the 2026-12-14 rerun, with the tracked runner, GCC identity, three
workers and a 60-second deadline, on the dev-profile binary of `main` after
#528 (`build/scratch.survey1216/runs.sh`, which also reran the torture,
`dfp` and WebAssembly surveys:
[2026-12-16 torture record](gcc-torture-execute-linux-2026-12-16.md)):

| Binary | Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `main` at `5182d6a62` (2026-12-14) | none | 1,977 | 1,979 | | | 1,977 |
| `main` at `13469eb03` | none | 1,987 | 1,989 | | | 1,987 |
| `main` at `5182d6a62` (2026-12-14) | all three | 1,999 | 2,001 | 2,001 | 2,003 | 1,996 |
| `main` at `13469eb03` | all three | 2,009 | 2,011 | 2,011 | 2,013 | 2,006 |

**No test passes in fewer arms than before**, and every arm failing in both
runs fails with the same message (258 and 424 such arms). The same ten tests
change in both countings, fail → pass in every arm:

| PR | Tests | Before |
| --- | --- | --- |
| #523 | `torture/fp-double-convert-float-1`, `torture/fp-uint64-convert-double-1`, `-2` | wrong result |
| #526 (A0, A1), #527 (B0, B1) | `cleanup-5`, `-12`, `-13` | front-end error ("cannot find header `unwind.h`") |
| #527 | `cleanup-8`, `-9`, `-10`, `-11` | the same |

Each is a compiler change and a runner change that landed in the same PR:
bcc takes `-frounding-math` (#523), `-fexceptions` with its `unwind.h`
(#526) and `-fnon-call-exceptions` (#527), and the runner applies the option
since then. Today's binary under the 2026-12-14 runner, which drops these
options, gives a wrong result in every arm for all ten (no cleanup runs
without `-fexceptions`; the conversions round to nearest without
`-frounding-math`); the 2026-12-14 binary under today's runner stops at the
option. #526's kept binary passes `cleanup-5`, `-12` and `-13` in A0 and A1
only ("the native back end does not emit landing pads yet") and refuses
`-fnon-call-exceptions`; #523's passes the three conversions in all four
arms. Eight tests that passed before now also get an option they ask for
(`-frounding-math`: `pr110755`, `pr116891`, `torture/fp-int-convert-timode-1`
to `-4`, `torture/fp-int-convert-float128-timode-3`; `-fnon-call-exceptions`:
`torture/pr110556`) and still pass in every arm.

The other changes since 2026-12-14 that the triage names move no count
here: `-funsigned-bitfields` (#522) and `-fno-strict-aliasing` (#522) are
accepted now, but the runner does not pass `-funsigned-bitfields`
(`bitfld-9`, below) and drops `-fno-strict-aliasing` from 11 tests that pass
without it; the unwind-table options (#524), `FENV_ROUND` (#525) and atomic
complex objects (#519) appear in no remaining failure.

### Remaining failures (all flags)

111 tests fail in at least one of the four arms (121 on 2026-12-14): the
2026-12-14 list minus the ten above. By arm, 48 are wrong results in all
four arms, 34 front-end errors in all four, 17 link errors in all four, 2
lowering refusals in all four, and 10 differ by arm, the ten the 2026-12-14
section names. Two causes were reclassified after checking them with this
binary:

- `bitfld-9` (2026-12-14: the option `-funsigned-bitfields`) stops at a
  front-end bug: bcc refuses a member declared with no type specifier,
  C89's implicit `int` (C89 §3.5.2), in every language mode; the test
  declares `__attribute__((dummy)) int0 : 1;` under `-std=gnu89`. GCC 13.3
  and Clang 23.1.5 take `struct s { const a; };` in C89 mode, and so did no
  bcc binary since 2026-12-12. With that member written `int int0`, the
  test passes in all four arms given `-funsigned-bitfields -fsigned-char`,
  which bcc takes and the runner does not pass, and aborts without them.
- `pr101836`, `pr101836_1`, `_2` and `_3` (2026-12-14: object sizes) pass in
  all four arms when compiled by hand with their `-fstrict-flex-arrays[=N]`
  option, which bcc takes (since #512) and the runner does not pass (the
  object-size round's survey noted it for these tests).

| Class | Tests | Cause | Tests by name |
| --- | ---: | --- | --- |
| R | 5 | GCC 14 or 15 features bcc refuses | `torture/bfloat16-complex` (`mode (BC)`), `torture/no-callee-saved-run-1a` (`no_callee_saved_registers`), `c23-attr-reproducible-5`, `c23-attr-unsequenced-5` (`__builtin_has_attribute`, refused by name, asked about GCC 15 attributes), `builtin-counted-by-ref-1` (GCC 15's `__builtin_counted_by_ref`) |
| R | 1 | C89 implicit `int` in a member declaration (above), then the runner's options | `bitfld-9` |
| R | 1 | the builtin works; the test reads the chain through an uninitialized register variable (GCC only; Clang 23 fails it too) | `cwsc1` |
| runner | 4 | `-fstrict-flex-arrays` not passed | `pr101836`, `pr101836_1`, `pr101836_2`, `pr101836_3` |
| O | 26 | object sizes: GCC answers bcc does not copy, `counted_by` (GCC 15), parameter sizes from `access` and array bounds, a loop's trip count, a pointer comparison GCC folds | `builtin-dynamic-object-size-0`, `-1`, `-2`, `-3`, `-4`, `-5`, `-6`, `-8`, `-13`, `-15`, `-16`, `-20`, `-pr120780`, `builtin-object-size-1`, `-2`, `-3`, `-4`, `-6`, `-8`, `-13`, `-15`, `-16`, `flex-array-counted-by-2`, `-3`, `-4`, `-5` |
| O | 22 | a GCC fold or optimization the test asserts (the fifth round's "The folds the tests assert") | `20031102-1`, `addr_equal-1`, `builtin-bswap-12`, `builtins-32`, `fold-cstring`, `fold-cvect`, `fwrapv-2`, `loop-2`, `noreturn-8`, `pr19633-1`, `pr27959`, `pr27959-2`, `pr48837`, `pr61441`, `pr88598-3`, `signbit-6`, `strlenopt-81`, `torture/builtin-math-7`, `torture/pr27302`, `torture/pr27302-2`, `va-arg-pack-len-1`, `vrp-overflow-1` |
| O | 12 | `_Float128x`, which GCC 14 lacks on x86-64 too | `torture/float128x-*` (10), `torture/fp-int-convert-float128x`, `-timode` |
| O | 10 | GCC's GIMPLE front end | `gimplefe-14`, `pr109732`, `pr119071`, `pr80170`, `pr93820-2`, `pr98211`, `torture/20191011-1`, `torture/pr117363-1`, `torture/pr89595`, `torture/pr93586` |
| O | 7 | `-fsplit-stack` | `pr85388-1`, `-2`, `-3`, `split-1`, `-2`, `-3`, `-5` |
| O | 6 | one option each: `-fno-inline-atomics`, `-fprofile-arcs`, `-Ofast`, `--specs`, `-fexec-charset`, and LLVM 23's `-O0` `bf16` legalization (A0 only) | `atomic-noinline`, `gcov-info-to-gcda`, `sinatan-1`, `spec-options`, `utf8-1`, `torture/bfloat16-builtin-issignaling-1` |
| O | 4 | `ilp32` or GCC's default flags | `attr-ms_struct-1`, `-2`, `pragma-align`, `strlenopt-64` |
| O | 4 | type-based alias analysis | `alias-14`, `gnu23-tag-alias-2`, `-5`, `-7` |
| O | 2 | `-flto` | `gnu23-tag-alias-3`, `pr114713` |
| O | 4 | one each: `-fplan9-extensions`, GCC 15's `nullptr` default, `-fshort-enums`, `[*]` in a compound literal | `anon-struct-12`, `torture/pr119973`, `torture/pr71598-2`, `vla-stexp-2` |
| O | 2 | an effective target or `dg-shouldfail` the runner does not evaluate | `atomic-store-6` (LLVM arms), `field-merge-6` (A1, B1) |
| G | 1 | fails with GCC 13.3 too | `pr119151` |
| | 111 | | |

Each option in the `-fsplit-stack` and one-option rows is still an
"unexpected argument" (`-Ofast`: "invalid integral value"), and each
feature in the R rows is still refused as the row says, checked with this
binary on the LLVM and native back ends and in the interpreter.

What bcc could take on, by tests: `-fsplit-stack` (7), the runner's
missing options (`-fstrict-flex-arrays` 4, `-funsigned-bitfields` and
`-fsigned-char` for `bitfld-9` with the front-end fix), the optimizer's
inline-only bodies (4 of the 22 folds), and one test each for
`__builtin_has_attribute` (two, though both also need GCC 15's
attributes), `mode (BC)`, `no_callee_saved_registers` and
`__builtin_counted_by_ref`. The `-fexceptions` and `-frounding-math` rows
of 2026-12-14 are empty.

## Rerun on `main` at `e9c75d604` (2026-12-17), and two options

Run as the 2026-12-16 rerun, with the tracked runner, GCC identity, three
workers and a 60-second deadline, on the dev-profile binary of `main` after
#532, #533, #534 and #535 (`build/scratch.survey1217/runs.sh`, which also
reran the torture, `dfp` and WebAssembly surveys:
[2026-12-17 torture record](gcc-torture-execute-linux-2026-12-17.md)), and
once more with `--implemented-options`, the option list #532 added
(`scripts/gcc_survey_options.list`), from an export of `main`'s own
`scripts/`. The branch `agent/survey-1217` then implements
`-finstrument-functions` and `-fshort-enums`, and its binary was run the
same three ways under the branch's runners:

| Binary | Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `main` at `13469eb03` (2026-12-16) | none | 1,987 | 1,989 | | | 1,987 |
| `main` at `e9c75d604` | none | 1,987 | 1,989 | | | 1,987 |
| `agent/survey-1217` | none | 1,987 | 1,989 | | | 1,987 |
| `main` at `13469eb03` (2026-12-16) | all three | 2,009 | 2,011 | 2,011 | 2,013 | 2,006 |
| `main` at `e9c75d604` | all three | 2,009 | 2,011 | 2,016 | 2,018 | 2,006 |
| `agent/survey-1217` | all three | 2,009 | 2,011 | 2,016 | 2,018 | 2,006 |
| `main` at `e9c75d604` | all three, `--implemented-options` | 2,017 | 2,023 | 2,024 | 2,030 | 2,014 |
| `agent/survey-1217` | all three, `--implemented-options` | 2,018 | 2,024 | 2,025 | 2,031 | 2,015 |

**No test passes in fewer arms than on 2026-12-16** under the same runner
flags, and every arm failing in both runs fails with the same message, but
for #532's `bitfld-9` (258 and 414 such arms). The changes:

| PR | Tests | Change |
| --- | --- | --- |
| #532 | `20031102-1`, `loop-2`, `pr27959`, `pr27959-2`, `pr48837` | link error → pass in A1 and B1 (all three flags): calls of C99 inline-only functions take the inline body where bcc's optimizer runs; A0 and B0 still fail to link, as GCC's and Clang's `-O0` code does |
| #532 | `bitfld-9` | front-end error ("missing type specifier") → wrong result, both countings: the member's implicit `int` is accepted, and the test needs `-funsigned-bitfields -fsigned-char`, which only `--implemented-options` passes |

With `--implemented-options` on `main` (no 2026-12-16 run to compare), the
list passes `-fstrict-flex-arrays` and `-funsigned-bitfields -fsigned-char`
(#532: `pr101836`, `_1`, `_2`, `_3` and `bitfld-9` pass in every arm) and
`-fsplit-stack` (#533: `split-1`, `-2`, `-5`, `pr85388-1`, `-2` pass in every
arm; `split-3` and `pr85388-3` pass in B0 and B1; `split-6` and `pr85388-5`,
which passed only because the option was dropped, are refused by name in
A0 and A1 with `split-3` and `pr85388-3`: LLVM 23 gives a variadic function
no stack-limit check). These are #533's own after-counts.

The runs of 2026-12-17 first read the option list from the branch's
worktree, which already named the two new options, so `main`'s binary was
handed `-finstrument-functions` for `20001117-1` and refused it; that run
was discarded and repeated from `main`'s `scripts/`, which the table uses.

### `-finstrument-functions` and `-fshort-enums`

Both were refused as unknown arguments; the GCC identity's personality
refused `-fshort-enums` as an option that changes the program.

- `-finstrument-functions` makes lowering call
  `__cyg_profile_func_enter (this_fn, call_site)` at each function's entry and
  `__cyg_profile_func_exit` before each return, after the return's cleanups
  and before a `musttail` call, so the LLVM and native back ends and the
  interpreter run the same calls ([middle-end.md](../../middle-end.md),
  "Function instrumentation"). `no_instrument_function` and naked functions
  are left alone; interrupt handlers and WebAssembly targets, which have no
  return address to report, are refused by name. `20001117-1` passed before
  only because the runner dropped the option; it passes with it now, and
  the torture `eeprof-1`, which checks the calls' order and addresses,
  passes in all six arms under both identities.
- `-fshort-enums` gives every enumeration without a fixed underlying type
  the smallest integer type its range fits, as GNU `packed` gives one
  (`language-standards.md`); `torture/pr71598-2`, which stores through
  `unsigned short *` and `unsigned char *` into such enumerations, passes in
  every arm.

The branch's binary gives `main`'s class in every arm and `main`'s
message in every failing arm without the runner's flags and with all three
(258 and 414 arms). With `--implemented-options` the one change is
`torture/pr71598-2`, front-end error → pass in every arm; `20001117-1` gets
its option and passes in every arm, as it did without it; the other 370
failing arms keep their messages.

### Remaining failures (all flags, `--implemented-options`)

(The review round below corrects five of these causes and places every
test by its first failing construct; its table replaces this one.)

102 tests fail in at least one of the four arms on the branch (103 on
`main`; 111 on 2026-12-16 without the option list). By cause, ranked:

| Class | Tests | Cause | Tests by name |
| --- | ---: | --- | --- |
| O | 26 | object sizes: GCC answers bcc does not copy, `counted_by` (GCC 15), parameter sizes from `access` and array bounds, a loop's trip count, a pointer comparison GCC folds | `builtin-dynamic-object-size-0`, `-1`, `-2`, `-3`, `-4`, `-5`, `-6`, `-8`, `-13`, `-15`, `-16`, `-20`, `-pr120780`, `builtin-object-size-1`, `-2`, `-3`, `-4`, `-6`, `-8`, `-13`, `-15`, `-16`, `flex-array-counted-by-2`, `-3`, `-4`, `-5` |
| O | 22 | a GCC fold or optimization the test asserts; the first five fail only to link in A0 and B0 since #532 | `20031102-1`, `loop-2`, `pr27959`, `pr27959-2`, `pr48837`, `addr_equal-1`, `builtin-bswap-12`, `builtins-32`, `fold-cstring`, `fold-cvect`, `fwrapv-2`, `noreturn-8`, `pr19633-1`, `pr61441`, `pr88598-3`, `signbit-6`, `strlenopt-81`, `torture/builtin-math-7`, `torture/pr27302`, `torture/pr27302-2`, `va-arg-pack-len-1`, `vrp-overflow-1` |
| O | 12 | `_Float128x`, which GCC 14 lacks on x86-64 too | `torture/float128x-*` (10), `torture/fp-int-convert-float128x`, `-timode` |
| O | 10 | GCC's GIMPLE front end | `gimplefe-14`, `pr109732`, `pr119071`, `pr80170`, `pr93820-2`, `pr98211`, `torture/20191011-1`, `torture/pr117363-1`, `torture/pr89595`, `torture/pr93586` |
| R | 5 | GCC 14 or 15 features bcc refuses | `torture/bfloat16-complex` (`mode (BC)`), `torture/no-callee-saved-run-1a` (`no_callee_saved_registers`), `c23-attr-reproducible-5`, `c23-attr-unsequenced-5` (`__builtin_has_attribute` on GCC 15 attributes), `builtin-counted-by-ref-1` |
| R | 4 | `-fsplit-stack` in a variadic function on the LLVM arms (A0, A1; B0 and B1 pass) | `split-3`, `split-6`, `pr85388-3`, `pr85388-5` |
| O | 5 | one option each: `-fno-inline-atomics`, `-fprofile-arcs`, `-Ofast` (and GCC's `sin (atan (x))` fold), `--specs`, `-fexec-charset=ISO-8859-2` | `atomic-noinline`, `gcov-info-to-gcda`, `sinatan-1`, `spec-options`, `utf8-1` |
| O | 1 | LLVM 23's `-O0` `bf16` legalization (A0 only) | `torture/bfloat16-builtin-issignaling-1` |
| runner | 4 | `ilp32` (`attr-ms_struct-1`, `-2`), GCC's default `-ansi` (`pragma-align`'s implicit `int main`), a dropped `-Wno-incompatible-pointer-types` (`strlenopt-64` passes in all four arms with it) | `attr-ms_struct-1`, `-2`, `pragma-align`, `strlenopt-64` |
| O | 4 | type-based alias analysis | `alias-14`, `gnu23-tag-alias-2`, `-5`, `-7` |
| O | 2 | `-flto` | `gnu23-tag-alias-3`, `pr114713` |
| O | 3 | one each: `-fplan9-extensions`, GCC 15's `nullptr` default, `[*]` in a member of a structure declared in a prototype (bcc and Clang 23 reject it, GCC takes it) | `anon-struct-12`, `torture/pr119973`, `vla-stexp-2` |
| runner | 2 | an effective target or `dg-shouldfail` the runner does not evaluate | `atomic-store-6` (LLVM arms), `field-merge-6` (A1, B1) |
| R | 1 | the builtin works; the test reads the chain through an uninitialized register variable (Clang 23 fails it too) | `cwsc1` |
| G | 1 | fails with GCC 13.3 too | `pr119151` |
| | 102 | | |

`strlenopt-64` moves from "`ilp32` or GCC's default flags" to the runner:
it fails only because the runner passes no `-W` option, and with its
`-Wno-incompatible-pointer-types` it passes in A0, B0, A1 and B1.

One of these is wrong code in a configuration bcc supports:
`torture/bfloat16-builtin-issignaling-1` on the LLVM back end without
optimization (below, "Second review round"). None of the clusters of three or more
is bcc's to take on: they assert GCC's optimizer (object sizes, folds,
alias analysis), lie outside the GCC 14 identity (`_Float128x`, the
GIMPLE front end), or are LLVM's limit (`-fsplit-stack` in variadic
functions, refused by name). The single options left are each a subsystem
for one test: `-fno-inline-atomics` (every atomic operation as a libatomic
call), `-fexec-charset` (a conversion table per character set),
`-fplan9-extensions`, `-fprofile-arcs` and `--specs`.

### Review round (2026-12-17)

The branch's review found that the table above filed three tests under the
wrong cause and one under the wrong cluster, so every remaining failure was
placed again by its first failing construct
(`build/scratch.survey1217/tools/first_failure.py`): for an error or a
refusal, the first error of its first failing arm, rebuilt with the
runner's recorded command; for a link error, the undefined symbols; for a
wrong result, the check that failed, from a copy whose `abort ()` and
`__builtin_abort ()` calls report their line, or from the `Failure at
line` output of the object-size tests' own `FAIL ()` (run unbuffered).
The object-size lines bcc fails were then compared with GCC 13.3's and
Clang 23's own failing lines at `-O0` and `-O2`
(`build/scratch.survey1217/objsize/cmp.out`).

What changed:

- `flex-array-counted-by-2` (object sizes) stopped at `__alignof__` of a
  flexible array member (line 86), a front-end defect: GCC and Clang give
  the element type's alignment. Fixed; the test passes in every arm.
- `pr114713` (`-flto`) passes in every arm under `-std=gnu23`, GCC 15's
  default dialect, in which its second definition of a tag is allowed; it
  joins `torture/pr119973` under GCC 15's default.
- `gnu23-tag-alias-3` (`-flto`) is type-based alias analysis: GCC 13.3 and
  Clang 23 pass it at `-O2` without LTO and abort at `-O0`, as bcc does.
- `field-merge-6` (runner) is not a `dg-shouldfail` the runner ignores: it
  applies it, and the test needs a null dereference to crash that bcc's
  optimized arms, like GCC 13.3's `-O2` code, need not keep.
- `atomic-store-6` (runner) needs `-latomic` on the LLVM arms, which the
  runner does not pass; `signbit-6` (folds) relies on negating `INT32_MIN`,
  as its comment says.
- `pr61441` (folds) passes with GCC even at `-O0`, a front-end fold of
  `(float) fabs ((double) f)`; `builtins-32` (folds) passes with GCC at `-O1`
  and `-O2`, where it expands `signbit`, and fails to link at `-O0`, as GCC
  14.2's `-O0` code keeps the three calls; Clang 23 fails both at every
  level. (The second review corrected `builtins-32`.)

Every object-size line bcc fails is also failed by Clang 23 at the same
level, or is an answer only GCC's `-O2` or bcc's own optimized arm gives
(`builtin-object-size-15` line 25 needs a pointer comparison folded, which
bcc's optimizer does not do and Clang's does); no object-size failure is a
defect of bcc's queries as Clang answers them.

The branch's final binary (`1806f18a4`) under the branch's runners:

| Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | ---: | ---: | ---: | ---: | ---: |
| none | 1,988 (1,987) | 1,990 (1,989) | | | 1,988 (1,987) |
| all three | 2,010 (2,009) | 2,012 (2,011) | 2,017 (2,016) | 2,019 (2,018) | 2,007 (2,006) |
| all three, `--implemented-options` | 2,019 (2,017) | 2,025 (2,023) | 2,026 (2,024) | 2,032 (2,030) | 2,016 (2,014) |

(`main` at `e9c75d604` in parentheses.) The changes are
`flex-array-counted-by-2` (front-end error → pass in every arm, all three
countings) and, under `--implemented-options`, `torture/pr71598-2`
(`-fshort-enums`); every other failing arm keeps its message (256, 410 and
366 arms).

The 101 tests that still fail in at least one arm, by their first failing
construct:

| Test | A0/B0/A1/B1 | First failing construct (first failing arm) | Cause |
| --- | --- | --- | --- |
| `pr119151` | W/W/W/W | abort at line 114: __builtin_abort (); | fails with GCC 13.3 |
| `atomic-store-6` | L/P/L/P | undefined: __atomic_store_16 | runner flags |
| `attr-ms_struct-1` | W/W/W/W | abort at line 141: abort (); | runner flags |
| `attr-ms_struct-2` | W/W/W/W | abort at line 33: abort (); | runner flags |
| `pragma-align` | F/F/F/F | error: return type defaults to int: main [-Wimplicit-int] --> pragma-align.c:40:1 | runner flags |
| `strlenopt-64` | F/F/F/F | error: incompatible pointer types in conversion [-Wincompatible-pointer-types] --> strlenopt-64.c:27:11 | runner flags |
| `builtin-dynamic-object-size-0` | W/W/W/W | 17 FAIL lines, first 725: if (test_alloc_nested_structs (42) != 42 - sizeof (int)) FAIL ();; 732: != __builtin_strlen (argv[0]) + 1) FAIL ();; 735: != | object sizes |
| `builtin-dynamic-object-size-1` | W/W/W/W | 2 FAIL lines, first 550: if (__builtin_object_size (p, 0) != 0) FAIL ();; 667: if (__builtin_object_size (res, 0) != 64) FAIL (); | object sizes |
| `builtin-dynamic-object-size-13` | W/W/W/W | 48 FAIL lines, first 86: TF (a1->a2, s);; 88: TF (a2->a2, s);; 114: TF (b1->b2.a2, s); | object sizes |
| `builtin-dynamic-object-size-15` | W/W/P/P | 1 FAIL lines, first 12: if (__builtin_object_size (a.buf1 + (0 + 4), 1) != 5) FAIL (); | object sizes |
| `builtin-dynamic-object-size-16` | P/P/W/W | line 119, then 123 (A1): `__builtin_object_size` of a pointer into a multidimensional array under type 3, GCC's answer (Clang 23 at `-O2` fails both) | object sizes |
| `builtin-dynamic-object-size-2` | W/W/W/W | 9 FAIL lines, first 143: if (__builtin_object_size (extb + 10, 1) != sizeof (extb) - 10) FAIL ();; 162: if (__builtin_object_size (var + 10, 1) != x)  | object sizes |
| `builtin-dynamic-object-size-20` | W/W/W/W | abort at line 39: __builtin_abort(); | object sizes |
| `builtin-dynamic-object-size-3` | W/W/W/W | 1 FAIL lines, first 263: if (__builtin_object_size (r, 2) != 0) FAIL (); | object sizes |
| `builtin-dynamic-object-size-4` | W/W/W/W | 5 FAIL lines, first 130: if (__builtin_object_size (extb + 10, 3) != sizeof (extb) - 10) FAIL ();; 149: if (__builtin_object_size (var + 10, 3) != x)  | object sizes |
| `builtin-dynamic-object-size-5` | W/W/W/W | line 25 of `builtin-object-size-5.c`: the size after a loop of `x` steps, which GCC computes from the trip count (Clang fails it too) | object sizes |
| `builtin-dynamic-object-size-6` | W/W/W/W | 2 FAIL lines, first 211: if (__builtin_object_size (&p->c, 3) != s - __builtin_offsetof (struct A, c)) FAIL ();; 226: if (__builtin_object_size (c, 3) | object sizes |
| `builtin-dynamic-object-size-8` | W/W/W/W | 48 FAIL lines, first 78: TF (a1->a2, s);; 81: TF (a2->a2, s);; 91: TF (b1->b2.a2, s); | object sizes |
| `builtin-dynamic-object-size-pr120780` | W/W/W/W | 12 FAIL lines, first 34: if (__builtin_dynamic_object_size (&sdata->mesh, 1) != expected) FAIL ();; 77: if (__builtin_dynamic_object_size (&sdata->u.d | object sizes |
| `builtin-object-size-1` | W/W/W/W | 2 FAIL lines, first 550: if (__builtin_object_size (p, 0) != 0) FAIL ();; 667: if (__builtin_object_size (res, 0) != 64) FAIL (); | object sizes |
| `builtin-object-size-13` | W/W/W/W | 48 FAIL lines, first 86: TF (a1->a2, s);; 88: TF (a2->a2, s);; 114: TF (b1->b2.a2, s); | object sizes |
| `builtin-object-size-15` | W/W/W/W | 2 FAIL lines, first 12: if (__builtin_object_size (a.buf1 + (0 + 4), 1) != 5) FAIL ();; 25: if (__builtin_object_size (t, 1) != 6) FAIL (); | object sizes |
| `builtin-object-size-16` | P/P/W/W | abort at line 204: __builtin_abort (); | object sizes |
| `builtin-object-size-2` | W/W/W/W | 6 FAIL lines, first 143: if (__builtin_object_size (extb + 10, 1) != sizeof (extb) - 10) FAIL ();; 218: if (__builtin_object_size ("abcd\0efg" + 5, 1) | object sizes |
| `builtin-object-size-3` | W/W/W/W | 1 FAIL lines, first 622: if (__builtin_object_size (p - 3, 2) != 3) FAIL (); | object sizes |
| `builtin-object-size-4` | W/W/P/P | 2 FAIL lines, first 130: if (__builtin_object_size (extb + 10, 3) != sizeof (extb) - 10) FAIL ();; 205: if (__builtin_object_size ("abcd\0efg" + 5, 3) | object sizes |
| `builtin-object-size-6` | W/W/W/W | 2 FAIL lines, first 211: if (__builtin_object_size (&p->c, 3) != s - __builtin_offsetof (struct A, c)) FAIL ();; 226: if (__builtin_object_size (c, 3) | object sizes |
| `builtin-object-size-8` | W/W/W/W | 48 FAIL lines, first 78: TF (a1->a2, s);; 81: TF (a2->a2, s);; 91: TF (b1->b2.a2, s); | object sizes |
| `flex-array-counted-by-3` | W/W/W/W | 2 FAIL lines, first 52: EXPECT(__builtin_dynamic_object_size(array_annotated->c, 1),; 54: EXPECT(__builtin_dynamic_object_size(array_nested_annotated- | object sizes |
| `flex-array-counted-by-4` | W/W/W/W | 16 FAIL lines, first 74: EXPECT(__builtin_dynamic_object_size(p->array, 0),; 77: EXPECT(__builtin_dynamic_object_size(p->array, 1),; 80: EXPECT(__buil | object sizes |
| `flex-array-counted-by-5` | W/W/W/W | 2 FAIL lines, first 39: EXPECT(__builtin_dynamic_object_size(array_annotated->c, 1), 0);; 40: EXPECT(__builtin_dynamic_object_size(array_nested_annota | object sizes |
| `20031102-1` | L/L/P/P | undefined: InlineFunc | GCC fold |
| `addr_equal-1` | L/L/L/L | undefined: inline_fn0 inline_fn1 undef_fn0 undef_var0 | GCC fold |
| `builtin-bswap-12` | L/L/L/L | undefined: link_error | GCC fold |
| `builtins-32` | L/L/L/L | undefined: signbit signbitf signbitl | GCC fold |
| `fold-cstring` | L/L/L/L | undefined: blah | GCC fold |
| `fold-cvect` | L/L/L/L | undefined: blah | GCC fold |
| `fwrapv-2` | W/W/P/P | abort at line 26: abort (); | GCC fold |
| `loop-2` | L/L/P/P | undefined: tag | GCC fold |
| `noreturn-8` | L/L/L/L | undefined: noreturn_autodetection_failed | GCC fold |
| `pr19633-1` | L/L/L/L | undefined: link_error | GCC fold |
| `pr27959-2` | L/L/P/P | undefined: bar | GCC fold |
| `pr27959` | L/L/P/P | undefined: bar | GCC fold |
| `pr48837` | L/L/P/P | undefined: bar | GCC fold |
| `pr61441` | W/W/W/W | abort at line 46: __builtin_abort(); | GCC fold |
| `pr88598-3` | W/W/W/W | abort at line 24: __builtin_abort (); | GCC fold |
| `strlenopt-81` | L/L/L/L | undefined: test_on_line_102_not_eliminated test_on_line_161_not_eliminated test_on_line_177_not_eliminated | GCC fold |
| `torture/builtin-math-7` | L/L/L/L | undefined: link_error | GCC fold |
| `torture/pr27302-2` | L/L/L/L | undefined: link_error | GCC fold |
| `torture/pr27302` | L/L/P/P | undefined: link_error | GCC fold |
| `va-arg-pack-len-1` | W/W/W/P | abort at line 32: abort (); | GCC fold |
| `vrp-overflow-1` | L/L/L/L | undefined: unreachable | GCC fold |
| `torture/float128x-basic` | F/F/F/F | error: invalid floating constant --> floatn-basic.h:27:24 | _Float128x |
| `torture/float128x-builtin-issignaling-1` | F/F/F/F | error: invalid floating constant --> builtin-issignaling-1.c:85:38 | _Float128x |
| `torture/float128x-builtin` | F/F/F/F | error: invalid floating constant --> floatn-builtin.h:81:28 | _Float128x |
| `torture/float128x-complex` | F/F/F/F | error: invalid floating constant --> floatn-complex.h:26:24 | _Float128x |
| `torture/float128x-floath` | F/F/F/F | error: invalid floating constant --> floatn-floath.h:29:26 | _Float128x |
| `torture/float128x-nan-floath` | F/F/F/F | error: unknown type name _Float128x --> floatn-nan-floath.h:26:10 | _Float128x |
| `torture/float128x-nan` | F/F/F/F | error: unknown type name _Float128x --> floatn-nan.h:25:10 | _Float128x |
| `torture/float128x-tg-2` | F/F/F/F | error: invalid floating constant --> floatn-tg-2.h:29:27 | _Float128x |
| `torture/float128x-tg-3` | F/F/F/F | error: invalid floating constant --> floatn-tg-3.h:43:27 | _Float128x |
| `torture/float128x-tg` | F/F/F/F | error: invalid floating constant --> floatn-tg.h:28:27 | _Float128x |
| `torture/fp-int-convert-float128x-timode` | F/F/F/F | error: unknown type name _Float128x --> fp-int-convert-float128x-timode.c:14:29 | _Float128x |
| `torture/fp-int-convert-float128x` | F/F/F/F | error: unknown type name _Float128x --> fp-int-convert-float128x.c:14:40 | _Float128x |
| `gimplefe-14` | F/F/F/F | error: expected ;, found identifier main --> gimplefe-14.c:5:1 | GIMPLE front end |
| `pr109732` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> pr109732.c:9:31 | GIMPLE front end |
| `pr119071` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> pr119071.c:7:28 | GIMPLE front end |
| `pr80170` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> pr80170.c:21:25 | GIMPLE front end |
| `pr93820-2` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> pr93820-2.c:9:29 | GIMPLE front end |
| `pr98211` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> pr98211.c:6:29 | GIMPLE front end |
| `torture/20191011-1` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> 20191011-1.c:10:28 | GIMPLE front end |
| `torture/pr117363-1` | F/F/F/F | error: expected ;, found identifier test2 --> pr117363-1.c:12:1 | GIMPLE front end |
| `torture/pr89595` | F/F/F/F | error: expected , or ) after the parameter name, found ( --> pr89595.c:5:23 | GIMPLE front end |
| `torture/pr93586` | F/F/F/F | error: expected ,, =, ;, or a function body after the declarator, found identifier foo --> p | GIMPLE front end |
| `atomic-noinline` | W/W/W/W | abort at line 25: abort (); | one option |
| `gcov-info-to-gcda` | L/L/L/L | <unknown>:0: Undefined temporary symbol .LPBX2 | one option |
| `sinatan-1` | W/W/W/W | abort at line 85: abort (); | one option |
| `spec-options` | W/W/W/W | abort at line 14: abort(); | one option |
| `utf8-1` | W/W/W/W | abort at line 35: __builtin_abort (); | one option |
| `torture/bfloat16-builtin-issignaling-1` | W/P/P/P | a signaling `__bf16` NaN passed by value reaches the callee quiet in A0: LLVM 23's `-O0` instruction selection copies it through `float` with `__truncsfbf2` (wrong code, shared with Clang 23 `-O0`) | LLVM bf16 at -O0 |
| `alias-14` | W/W/W/W | abort at line 42: __builtin_abort (); | alias analysis |
| `gnu23-tag-alias-2` | W/W/W/W | abort at line 69: __builtin_abort(); | alias analysis |
| `gnu23-tag-alias-3` | W/W/W/W | abort at line 67: __builtin_abort(); | alias analysis |
| `gnu23-tag-alias-5` | W/W/W/W | abort at line 85: __builtin_abort(); | alias analysis |
| `gnu23-tag-alias-7` | W/W/W/W | abort at line 73: __builtin_abort(); | alias analysis |
| `pr114713` | F/F/F/F | error: tag is already defined: foo --> pr114713.c:28:1 | GCC 15 gnu23 default |
| `torture/pr119973` | F/F/F/F | error: identifier has no visible declaration: nullptr --> pr119973.c:29:9 | GCC 15 gnu23 default |
| `anon-struct-12` | F/F/F/F | error: incompatible pointer types in conversion [-Wincompatible-pointer-types] --> anon-struct-12.c:15:11 | GCC only |
| `vla-stexp-2` | F/F/F/F | error: [*] array bound outside a function prototype declaration --> vla-stexp-2.c:21:16 | GCC only |
| `builtin-counted-by-ref-1` | U/U/U/U | error: not yet supported by lowering: a type built from an extension semantic analysis does not model --> bu | refused by name |
| `c23-attr-reproducible-5` | F/F/F/F | error: __builtin_has_attribute is not supported --> c23-attr-reproducible-5.c:16:10 | refused by name |
| `c23-attr-unsequenced-5` | F/F/F/F | error: __builtin_has_attribute is not supported --> c23-attr-unsequenced-5.c:16:10 | refused by name |
| `torture/bfloat16-complex` | F/F/F/F | error: invalid mode attribute --> bfloat16-complex.c:11:32 | refused by name |
| `torture/no-callee-saved-run-1a` | U/U/U/U | error: not yet supported by lowering: calling conventions --> no-callee-saved-run-1a.c:5:4 | refused by name |
| `pr85388-3` | L/P/L/P | @down: -fsplit-stack cannot be given to a variadic function, which LLVM 23 cannot g | -fsplit-stack variadic (LLVM) |
| `pr85388-5` | L/P/L/P | @down: -fsplit-stack cannot be given to a variadic function, which LLVM 23 cannot g | -fsplit-stack variadic (LLVM) |
| `split-3` | L/P/L/P | @down: -fsplit-stack cannot be given to a variadic function, which LLVM 23 cannot giv | -fsplit-stack variadic (LLVM) |
| `split-6` | L/P/L/P | @down: -fsplit-stack cannot be given to a variadic function, which LLVM 23 cannot giv | -fsplit-stack variadic (LLVM) |
| `cwsc1` | W/W/W/W | abort at line 41: abort(); | undefined behaviour |
| `field-merge-6` | P/P/W/W | exits 0 in A1, where `dg-shouldfail` expects the null dereference to crash | undefined behaviour |
| `signbit-6` | W/W/W/W | abort at line 61: __builtin_abort (); | undefined behaviour |

### Second review round (2026-12-17)

The second review confirmed the per-test table above and corrected three
of its details, now in place: `builtins-32` passes with GCC 13.3 only from
`-O1` (it fails to link at `-O0`), `builtin-dynamic-object-size-16` first
fails at line 119, and `torture/bfloat16-builtin-issignaling-1` is wrong code
in a supported configuration, the LLVM back end without optimization: a
signaling `__bf16` NaN passed by value reaches the callee quiet, because
LLVM 23's `-O0` instruction selection moves it through `float` with
`__truncsfbf2`. Clang 23 at `-O0` gives the same wrong answer; GCC 13.3,
bcc's native back end and both compilers' LLVM code at `-O2` are right. bcc
cannot avoid it short of passing every `__bf16` to LLVM in another form
than `bfloat`, so it is recorded
([2026-12-17 torture record](gcc-torture-execute-linux-2026-12-17.md),
"Second review round", which also lists the `mode` and `-finstrument-functions`
fixes of that round). The counts above are unchanged by them: no `gcc.dg`
run test uses `mode` on an enumeration or a weak inline definition with
the option.


## Rerun on `main` at `ea6fac64d` (2026-12-18)

Run as the 2026-12-17 rerun, with the tracked runner, GCC identity, three
workers and a 60-second deadline, on the dev-profile binary of `main` after
#538, #537, #539, #540 and #541 (`build/scratch.sweep1218/runs.sh`, part of
the [regression sweep](regression-sweep-2026-12-18.md), which also reran
the torture, `dfp` and WebAssembly surveys:
[2026-12-18 torture record](gcc-torture-execute-linux-2026-12-18.md)). #543
merged (`ffb9eb053`) after them. The baseline is the 2026-12-17
branch binary (#538's final head) under the same runners:

| Binary | Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 2026-12-17 branch (#538) | none | 1,988 | 1,990 | | | 1,988 |
| `main` at `ea6fac64d` | none | 1,988 | 1,990 | | | 1,988 |
| 2026-12-17 branch (#538) | all three | 2,010 | 2,012 | 2,017 | 2,019 | 2,007 |
| `main` at `ea6fac64d` | all three | 2,010 | 2,012 | 2,017 | 2,019 | 2,007 |
| 2026-12-17 branch (#538) | all three, `--implemented-options` | 2,019 | 2,025 | 2,026 | 2,032 | 2,016 |
| `main` at `ea6fac64d` | all three, `--implemented-options` | 2,019 | 2,025 | 2,026 | 2,032 | 2,016 |

**No change.** Every test has its 2026-12-17 class in every arm, and every
arm failing in both runs fails with the same message (256, 410 and 366
such arms; `count4.py` and `dgmsgdiff2.py` from
`build/scratch.survey1217/tools/`). What the five pull requests could have
changed here and did not:

- **The error limit (#537).** The GCC identity has none by default, as GCC
  has none, and the option list keeps `-fmax-errors=` out of what the
  runners pass; no run test failing at the front end stops earlier.
- **`-ffp-contract=`, `-m<feature>` and `-fuse-ld=` (#537, #540, #539).**
  #537 added the three `-ffp-contract=` values to the option list
  `--implemented-options` passes, but no run test the runners select names
  one (only `vect/vect-cond-arith-7` and `tree-ssa/pr40921` do, outside the
  survey's directories), and none names `-fuse-ld=`; the `-m` options #540
  made known change no test's class.
- **The x86 intrinsics (#540).** The `gcc.dg` run tests that include
  `<x86intrin.h>` or `<immintrin.h>` have the class they had; the new
  headers add declarations none of the failing tests reached.
- **Memory (#541).** No run reached its deadline or the scope's memory cap.

The per-test table of failures above ("Review round (2026-12-17)") holds
test for test, so its clusters, causes and the one wrong-code entry
(`torture/bfloat16-builtin-issignaling-1` on A0) are unchanged. The sweep's
own fixes touch none of these tests: `-finstrument-functions` with the
intrinsic headers (`20001117-1` includes none), Clang's `-Wreturn-type`
(the GCC identity, and warnings the runner does not read), and the
Microsoft layout of an aligned record under `#pragma pack` (another target).

The branch's binary before the merge (`3132ae704`) gives `main`'s class in
every arm and `main`'s message in every failing arm in all three countings.
After #543 merged, the branch merged it (`95cc64dca`) and its binary ran
the three countings again, since #543 changes diagnostics (C2y groups,
Clang's attribute namespace under the GCC identity) a `-Werror` or
`dg-warning` test could meet: 1,988 / 1,990; 2,010 / 2,012 / 2,017 / 2,019
and 2,007 in all four; 2,019 / 2,025 / 2,026 / 2,032 and 2,016 in all four,
every test and failing message as on `ea6fac64d`.

## Rerun on `main` at `a3982f96b` (2026-12-20)

Run as the 2026-12-18 rerun: the tracked runner, GCC identity, three
workers, a 60-second deadline. The binary is the dev-profile build of
`main` after #542 and #544 to #556 (`build/scratch.sweep1220/runs.sh`, part
of the [regression sweep](regression-sweep-2026-12-20.md); the
[2026-12-20 torture record](gcc-torture-execute-linux-2026-12-20.md) has
the other surveys). The baseline is the binary of `9eacc239a` (#545's
merge, the end of the 2026-12-18 sweep), run with its own runner beside
`main` at the same time. Its counts equal the 2026-12-18 rerun's:

| Binary | Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `9eacc239a` | none | 1,988 | 1,990 | | | 1,988 |
| `main` at `a3982f96b` | none | 1,987 | 1,989 | | | 1,987 |
| `9eacc239a` | all three | 2,010 | 2,012 | 2,017 | 2,019 | 2,007 |
| `main` at `a3982f96b` | all three | 2,009 | 2,011 | 2,016 | 2,018 | 2,006 |
| `9eacc239a` | all three, `--implemented-options` | 2,019 | 2,025 | 2,026 | 2,032 | 2,016 |
| `main` at `a3982f96b` | all three, `--implemented-options` | 2,018 | 2,024 | 2,025 | 2,031 | 2,015 |

Two tests changed class, the same way in every arm of all three countings,
and both changes are #546's:

- **`pr91734`**: pass → refused by name ("not yet supported by lowering: an
  `optimize` attribute option that would change what the program means,
  such as `wrapv`, `fast-math` or `no-builtin`"). Its ten functions carry
  `optimize ("Ofast")`. The baseline ignored the attribute and computed the
  exact `sqrtf` comparisons the test checks. #546 refuses the `fast-math`
  family in the attribute and the pragma because bcc has no per-function
  options (`language-standards.md`). Ignoring a permissive option would be
  sound, which the sweep record discusses (O3).
- **`sinatan-1`**: wrong result → refused by name, for the same attribute.
  Its expected output needs GCC's `sin (atan (x))` fold under `Ofast`, so it
  stays a failure, now one named for its cause. It was the cluster O entry
  "`-Ofast` (and GCC's `sin (atan (x))` fold)".

Every other arm failing in both runs fails with the same message (256, 410
and 366 such arms), except the eight `torture/float128x-*` tests (all
arms, all countings): their first error is now "unknown type name
`_Float128x`", which comes first in the source, before "invalid floating
constant". That is #542's reading order, and their class is unchanged. The
per-test failure table of "Review round (2026-12-17)" therefore holds, with
`pr91734` added to cluster O (refused by name: one option each) beside
`sinatan-1`.

What else the merged pull requests could have changed here and did not:
#548's and #555's warnings (no run test uses `-Werror` on them; the runner
reads no warnings); #551's rule for declaring GCC's builtins (every test
that includes `<x86intrin.h>` or `<immintrin.h>` has its class); #553's
AVX-512 headers and vector-call refusal (no run test passes a vector
between functions of different features); #554's interpreter rounding
barrier (no interpreter arm here); #556's huge pages (no run reached the
deadline or the memory cap).

WebAssembly (GCC identity, no runner flags, W0), against #550's merged run
in the [WebAssembly triage](wasm-arm-triage-2026-12-19.md): 1,800 and
1,800, every test with its class and every failing arm (317) with its
message.

## Rerun on `main` at `29d2456b3` (2026-12-24)

Run as the 2026-12-20 rerun, as part of the
[regression sweep of 2026-12-24](regression-sweep-2026-12-24.md): the
tracked runner, GCC identity, three workers, a 60-second deadline, the
dev-profile binary of `main` after #557 to #564 beside the binary of the
2026-12-20 rerun (`a3982f96b`) with its own runner. The baseline's counts
equal the 2026-12-20 rerun's:

| Binary | Runner flags | A0 pass | B0 pass | A1 pass | B1 pass | Pass in every arm run |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| `a3982f96b` | none | 1,987 | 1,989 | | | 1,987 |
| `main` at `29d2456b3` | none | 1,988 | 1,990 | | | 1,988 |
| `a3982f96b` | all three | 2,009 | 2,011 | 2,016 | 2,018 | 2,006 |
| `main` at `29d2456b3` | all three | 2,010 | 2,012 | 2,017 | 2,019 | 2,007 |
| `a3982f96b` | all three, `--implemented-options` | 2,018 | 2,024 | 2,025 | 2,031 | 2,015 |
| `main` at `29d2456b3` | all three, `--implemented-options` | 2,019 | 2,025 | 2,026 | 2,032 | 2,016 |

The two tests the 2026-12-20 rerun moved went back, the same way in every
arm of all three countings, both from #562's classification of `optimize`
options, which ignores the ones that only permit transformations:
`pr91734` passes again, and `sinatan-1` is a wrong result again (cluster O:
its expected output needs GCC's `sin (atan (x))` fold under `Ofast`). Every
other arm failing in both runs fails with the same message (256, 410 and
366 such arms).
