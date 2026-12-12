Superseded by the [2026-12-12 rerun](gcc-torture-execute-linux-2026-12-12.md), which keeps this record's options and marks each B item's status.

Research date: 2026-12-11.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed again through bcc code
generation on an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`,
in all six arms of `scripts/run_gcc_torture_execute.py`, with the deadline and
options of the [2026-12-06 record](gcc-torture-execute-linux-2026-12-06.md),
so the class counts compare one for one. As a second data point, GCC's
`gcc.dg` and `gcc.dg/torture` `dg-do run` tests were run in arms A0 and B0
under the GCC identity.

The compiler is the **dev-profile** (unoptimized, `cargo build`) binary of
`main` at `518120661`. The December record measured `a4b9758cc`; between them
landed, among others, x87 operands in native inline assembly (#485), label
addresses across nested functions (#486), `always_inline` at `-O0` on every
back end (#487), `__builtin_apply` (#488), global register variables (#489),
`scalar_storage_order` (#491), decimal floating types (#493), the stream
library builtins (#480), nested flexible-array string initializers (#481),
interpreter signals and long double helpers (#482), optimizer folds with a
late `__builtin_constant_p` (#483), native jump tables (#478) and the
optimizer's compile-time work (#490, #492, #494). Host: Linux 6.8.0 x86-64,
glibc 2.39, 8 CPUs; host `gcc` 13.3.0 and the pinned `target/llvm/bin/clang`
23.1.5 are the reference compilers in the triage.

**No source regressed.** In each of the three runs that have a December
counterpart, no source passes in fewer arms than it did in December, and no
arm of any source that passed in December fails now. Under the GCC identity,
1,614 of the 1,677 top-level sources pass in all six arms (1,598 in
December); the 63 that do not are all explained below, and only three of
their causes are bcc gaps: the rest of December's B2 (`__builtin_uabs`),
the rest of B3 (six folds GCC's tests demand when `__OPTIMIZE__` is
defined), and `pr51447` in the LLVM arms, which LLVM cannot build. No arm
crashes the compiler, and no failure of a native arm was traced to wrong code
generated for a conforming program. That is a statement about the failures
only: a test passes when its program exits with status 0, which does not
establish that the program was compiled correctly.

The `gcc.dg` run is broader and rougher: 1,864 of 2,117 applicable tests
pass in both arms, and it found five small bcc gaps (B13-B17) and three
pre-existing internal errors (B18), listed with the torture causes below.

## Commands

```sh
cargo build                                   # dev profile, main at 518120661
d=$(mktemp -d build/scratch.XXXXXX)           # build/scratch.M0ECQg
c=build/scratch.r49tBb/corpus/gcc-15.2.0      # the December corpus, unchanged
run() { name=$1; shift; systemd-run --user --scope -q -p MemoryMax=6G -- \
    python3 scripts/run_gcc_torture_execute.py \
    --source "$c" --bcc "$d/bin/bcc-rust-518120661" \
    --output "$d/execute-$name" --output-anywhere \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "$@"; }
run top                                                       # top level, default (Clang) identity
run top-gcc --bcc-option=--compiler-identity=gcc              # top level, GCC identity
run rec --recursive                                           # with ieee/ and builtins/
run rec-gcc --recursive --bcc-option=--compiler-identity=gcc  # the same, GCC identity
```

These are the December options: four workers, a 60-second deadline per
compiler or program process (no process reached it), a 1 GiB address-space
limit per program, each run in its own 6 GiB scope. The corpus is the one the
December survey verified and extracted, with its five hand-extracted `gcc.dg`
includes. The runner differs from December's only by #491's `-fsso-struct`
pass-through, which no execute source states. Elapsed times: 243 s, 277 s,
289 s and 197 s (December: 193 s, 171 s and 193 s for the first three, with
the binary of the same profile; other builds shared the host in both).
Every run exits 1, as in December, because wrong results and arm
disagreements remain in the raw output even where the triage explains them.
The top-level sources of the recursive runs have the same signature in every
arm as in the top-level runs of the same identity.

## Counts per arm

Each cell is the count now, with December's in parentheses where it
differs.

Top-level `execute/*.c`, 1,677 sources, default identity (`execute-top`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1538 (1537) | 1536 (1533) | 1588 | 1581 (1575) | 1588 (1587) | 1582 (1575) |
| frontend-error | 80 (79) | 80 (79) | 80 (79) | 80 (79) | 80 (79) | 80 (79) |
| lowering-unsupported | 0 (1) | 0 (1) | 0 (1) | 0 (1) | 0 (1) | 0 (1) |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 0 (1) | 0 (1) |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 50 | 46 | 0 | 0 | 0 | 0 |
| wrong-result | 9 (10) | 15 (18) | 9 | 16 (18) | 9 | 15 (17) |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 0 | 0 (4) | 0 | 0 (4) |

1,532 sources pass in all six arms (1,525) and 1,581 in all four native arms
(1,574); 57 have an arm disagreement (64). The one more front-end error is
`pr47237`: `__builtin_apply` now exists under the GCC identity only, as in
GCC, so under Clang's it is an undeclared identifier instead of a lowering
refusal.

Top level with `--compiler-identity=gcc` (`execute-top-gcc`), the fairer
reading of a GCC test suite:

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1621 (1610) | 1619 (1606) | 1673 (1664) | 1666 (1651) | 1674 (1663) | 1668 (1651) |
| frontend-error | 1 (8) | 1 (8) | 1 (8) | 1 (8) | 1 (8) | 1 (8) |
| lowering-unsupported | 0 (3) | 0 (3) | 0 (3) | 0 (3) | 0 (3) | 0 (3) |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 0 (1) | 0 (1) |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 52 | 48 | 0 | 0 | 0 | 0 |
| wrong-result | 3 (4) | 9 (12) | 2 | 9 (11) | 2 | 8 (10) |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 1 (0) | 1 (4) | 0 | 0 (4) |

1,614 sources pass in all six arms (1,598) and 1,666 in all four native arms
(1,650); 60 have an arm disagreement (66). The new A0 link error is
`pr51447`, which was a front-end error in every arm (B6).

Recursive run, 1,890 sources, default identity (`execute-rec`):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1607 (1602) | 1605 (1598) | 1656 | 1649 (1640) | 1656 (1655) | 1650 (1640) |
| frontend-error | 84 (79) | 86 (81) | 84 (79) | 86 (81) | 84 (79) | 86 (81) |
| lowering-unsupported | 1 (6) | 1 (6) | 1 (6) | 1 (6) | 1 (6) | 1 (6) |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 0 (1) | 0 (1) |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 189 (193) | 183 (187) | 0 | 0 | 0 | 0 |
| wrong-result | 9 (10) | 15 (18) | 9 | 16 (18) | 9 | 15 (17) |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 140 | 138 (145) | 140 | 138 (145) |

1,600 sources pass in all six arms (1,586) and 1,649 in all four native arms
(1,639). `ieee/` (69 sources) now passes 69 / 69 / 68 / 68 / 68 / 68
(December 65 / 65 / 68 / 65 / 68 / 65); the one failure is `fp-cmp-7`, which
does not link without optimization with GCC or Clang either. `builtins/`
(144 sources) still passes nowhere, for want of GCC's multi-file harness
(see the December record); four more of its sources are front-end errors
than in December (`abs-3`, `fprintf`, `fputs`, `printf`), because the library
builtins they call now exist under the GCC identity only, as in GCC and Clang
(B2).

Recursive run with `--compiler-identity=gcc` (`execute-rec-gcc`; December
ran the recursive set under the default identity only, so the parentheses
here are December's default-identity counts):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1690 (1602) | 1688 (1598) | 1741 (1656) | 1734 (1640) | 1742 (1655) | 1736 (1640) |
| frontend-error | 1 (79) | 3 (81) | 1 (79) | 3 (81) | 1 (79) | 3 (81) |
| lowering-unsupported | 1 (6) | 1 (6) | 1 (6) | 1 (6) | 1 (6) | 1 (6) |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 0 (1) | 0 (1) |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 195 (193) | 189 (187) | 0 | 0 | 0 | 0 |
| wrong-result | 3 (10) | 9 (18) | 2 (9) | 9 (18) | 2 (9) | 8 (17) |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 145 (140) | 143 (145) | 144 (140) | 142 (145) |

1,682 sources pass in all six arms and 1,734 in all four native arms.
`ieee/` passes as under the default identity. In `builtins/`, 141 sources
lack the harness (no `main` in the interpreter, a link error compiled),
`lib/bfill.c` and `lib/bzero.c` are front-end errors in the optimized arms
(they call an undeclared `abort` under `__OPTIMIZE__`, which GCC 14 and
later reject too), and `uabs-3` stops in lowering (B2).

## Changes since December

### Regressions

None. `compare.py OLD NEW` (in the scratch directory's `tools/`) lists every
source whose six-arm signature changed and flags any arm that passed in
December and does not now; it flags none in `top`, `top-gcc` or `rec`.
`rec-gcc` has no December counterpart; its top-level sources match `top-gcc`
arm for arm, and its `ieee/` sources match `rec`.

### Newly passing

Signatures are I0/I1/A0/A1/B0/B1 (interpret, interpret-bcc, A0, A1, B0, B1)
with P pass, F front-end error, U lowering refusal, N native refusal, T
interpreter trap, W wrong result, L link error.

| Source | December | Now | Identity | Cause |
| --- | --- | --- | --- | --- |
| 20020720-1, 20041114-1, compare-3, shiftopt-1 | P/P/P/L/P/L | all pass | both | B3 folds (#483) |
| bcp-1, builtin-constant | P/W/P/W/P/W | all pass | both | late `__builtin_constant_p` (#483) |
| ieee/compare-fp-3, ieee/fp-cmp-6, ieee/fp-cmp-9 | P/P/P/L/P/L | all pass | default (December ran no GCC-identity recursive set) | B3 folds (#483) |
| pr17377 | W/W/P/P/P/P | all pass | both | B1 (#476) |
| 990413-2 | T/T/P/P/N/N | T/T/P/P/P/P | both | B4, x87 operands natively (#485); the interpreter refuses inline assembly |
| ieee/fp-cmp-1, ieee/fp-cmp-2, ieee/fp-cmp-3 | T/T/P/P/P/P | all pass | default | B11, interpreter signals (#482) |
| ieee/cdivchkld | T/T/P/P/P/P | all pass | default | B12, interpreter long double helpers (#482) |
| 920415-1, 920721-4 | U/U/U/U/U/U | all pass | GCC | B5 (#486) |
| pr47237 | U/U/U/U/U/U | all pass | GCC | B8 (#488) |
| pr51447 | F/F/F/F/F/F | P/P/L/L/P/P | GCC | B6 (#489) |
| 20230630-2, 20230630-4, pr86659-1, pr87623 | F/F/F/F/F/F | all pass | GCC | B7 (#491) |
| pr80692 | F/F/F/F/F/F | all pass | GCC | B9 (#493) |
| pr28865 | F/F/F/F/F/F | all pass | GCC | B10 (#481) |

Under the default identity, five sources changed without passing more arms:
`pr47237` and `builtins/abs-3`, `fprintf`, `fputs` and `printf` went from
U/U/U/U/U/U to F/F/F/F/F/F, because what they call now exists under the GCC
identity only (Clang has no `__builtin_apply`, `__builtin_imaxabs`,
`__builtin_fputs` or `__builtin_printf_unlocked` either).

## Triage

Every source that does not pass in all six arms under the GCC identity, and
the default-identity differences.

### (a) The test assumes something bcc legitimately differs on

| Cause | Sources | Default | GCC id |
| --- | --- | --- | --- |
| Nested functions; Clang has none, and bcc accepts them under the GCC identity only | 20000822-1, 20010209-1, 20010605-1, 20030501-1, 20040520-1, 20090219-1, 920415-1, 920428-2, 920501-7, 920612-2, 920721-4, 921017-1, 921215-1, 931002-1, comp-goto-2, nest-align-1, nest-stdar-1, nestfunc-1, nestfunc-2, nestfunc-5, nestfunc-7, pr103405, pr22061-3, pr22061-4, pr24135, pr71494 | F | pass |
| Same, and the nested function then meets another cause | 20061220-1 (inline assembly in the interpreter), nestfunc-3 (signed overflow: `sum` doubles 1,000 times), nestfunc-6 (`longjmp` out of a `qsort` comparison in the interpreter), pr51447 (B6: LLVM cannot reserve `%rbx`) | F | T/T/P/P/P/P, the same, the same, P/P/L/L/P/P |
| The source states `-fpermissive` for its implicit `int` or implicit function declarations. Clang ignores the option and rejects them, as bcc does under its identity | 20000412-3, 20010605-2, 20020314-1, 20020819-1, 20031211-2, 20040223-1, 20041019-1, 20120427-1, 20120427-2, 920908-2, 921110-1, 930111-1, 930208-1, 930702-1, 930818-1, 931017-1, 931018-1, 931208-1, 941101-1, 941110-1, 950322-1, 950426-1, 950512-1, 950621-1, 960218-1, 960402-1, cmpsf-1, cmpsi-1, cmpsi-2, divmod-1, pr22061-1, pr55875 | F | pass |
| Variably modified structure members (GCC only) | 20020412-1, 20040308-1, 20040423-1, 20041218-2, 20070919-1, align-nest, pr41935, pr82210 | F | pass |
| GCC extensions bcc implements under the GCC identity only, which Clang rejects: `__builtin_apply` (pr47237), decimal floating types (pr80692), a string for a flexible array member of a union member (pr28865) | pr47237, pr80692, pr28865 | F | pass |
| `__builtin_shuffle` (GCC only) | pr85331, pr94591 | F | pass |
| Address of a vector element (GCC only) | pr108292 | F | pass |
| A pointer argument that does not match an old-style definition, or `&array` for `__builtin_setjmp`'s buffer: an error in Clang 23, accepted by GCC | 920302-1, pr60003 | F | pass |
| `return;` in a function returning a value under `-std=gnu89`: an error in Clang in every mode | 920728-1 | F | pass |
| A bit-field wider than `int` keeps its declared width in GCC and promotes to its declared type in Clang (C99 §6.7.2.1p4 leaves other bit-field types implementation-defined) | bitfld-3, bitfld-5, pr32244-1, pr34971 | W in all arms; Clang aborts too | pass |
| Out-of-range floating conversion (`(int)2147483648.0f`, C99 §6.3.1.4p1); GCC folds it to `INT_MAX` | 20031003-1 | T/T/W/W/W/W; Clang aborts too | pass |
| `scalar_storage_order("big-endian")` is ignored with a warning under Clang's identity, as Clang does | 20230630-2, 20230630-4 (W in all arms), pr86659-1, pr87623 (pass: they only compare two layouts) | W or pass | pass |
| C23 `va_start (ap)` and `f (...)`: GCC 15 defaults to `gnu23`, bcc to `gnu17`; the source passes in every arm with `-std=gnu23` | pr117432 | F | F |
| The test defines `llabs` to abort and expects the call to be expanded inline (C99 §7.1.3: redefining a library function is undefined) | 20021127-1 | W in all arms | same |
| `-finstrument-functions` is not implemented, so the profiling hooks are never called | eeprof-1 | W in all arms; fails with gcc and clang without the option too | same |
| Requires an optimization GCC performs when `__OPTIMIZE__` is defined, which `--opt=bcc` defines (B3) | 20030125-1, 990208-1, fprintf-chk-1, printf-chk-1, vfprintf-chk-1, vprintf-chk-1 | P/W/P/W/P/W | same |
| Calls `link_error` unless the compiler optimizes; fails to link with `gcc -O0` and `clang -O0` too | ieee/fp-cmp-7 | P/P/L/L/L/L | same |
| `__builtin_return_address (1)` walks the frame-pointer chain, and LLVM's `-O2` code omits frame pointers (see the December record; `clang -O2` aborts too). The interpreter refuses a return address above level 0 | 20010122-1 | T/T/P/W/P/P | same |
| Undefined behaviour the interpreter reports and compiled code tolerates: signed overflow (920730-1, loop-3b, arith-rand, arith-rand-ll), pointers outside their object (920922-1, 991014-1, loop-2e, pr103255, pr34176, ptr-arith-1, 20011121-1, pr79286, return-addr), uninitialized reads (20030404-1, 20090527-1, 20100430-1, pr101188), a call that does not match the old-style definition (20001101, 20051012-1, 920501-1, 921202-1, 921208-2, pr67037), `memcpy (p, p, n)` (string-opt-18), integer division by zero, where the test expects the processor's `SIGFPE` (20101011-1, C99 §6.5.5p5; new to this row, see B11) | 25 sources | T/T/P/P/P/P or T/P/P/P/P/P | same |
| Inline assembly, which the interpreter cannot run | 20020107-1, 20030222-1, 20071220-1, 20071220-2, 990130-1, 990413-2, pr103376, pr110252-2, pr38533, pr40657, pr41239, pr43385, pr43560, pr45695, pr49279, pr49390, pr52286, pr65053-2, pr65956, pr84524, pr85156, stkalign | T/T/P/P/P/P | same |
| `main (int)` with a GNU alias; the interpreter enters `main` with no or two arguments | alias-4 | T/T/P/P/P/P | same |
| Compares the stack pointer after `__builtin_longjmp` with `alloca (0)` results; interpreter objects are distinct allocations | pr64242 | W/W/P/P/P/P | same |
| `builtins/` needs GCC's multi-file harness (see the December record); `abs-3`, `fprintf`, `fputs` and `printf` call library builtins that exist under the GCC identity only, as in Clang | 144 sources | T/T/L/L/L/L, those four F, `uabs-3` U | T/T/L/L/L/L, `uabs-3` U |

### (b) bcc bugs and missing features

B1-B12 are December's items. B13-B18 are new, all found by the `gcc.dg` run
below and all present in December's binary too; the torture survey found no
new bcc cause. None of them is wrong native code for a conforming program.

| | Cause | Sources | Status |
| --- | --- | --- | --- |
| B1 | Interpreter: `__builtin_return_address (0)` differed in each activation | pr17377 | **Fixed** (#476): passes in all six arms |
| B2 | Lowering refused library builtins it had no descriptor for | builtins/abs-3, fprintf, fputs, printf, uabs-3 | **Partly fixed** (#480): `__builtin_imaxabs`, `__builtin_fputs`, `__builtin_fprintf`, `__builtin_printf_unlocked` and the `v*printf` family now compile under the GCC identity, and their sources reach the harness's link error like the rest of `builtins/`; Clang's identity rejects them as Clang does. Open: C2y's `__builtin_uabs` family, which semantic analysis accepts and lowering still refuses ("a builtin this compiler does not know"; `uabs-3` also wants `-std=c2y` from its `.x` file, which the runner does not read) |
| B3 | `--opt=bcc` defines `__OPTIMIZE__` but does not perform folds GCC's tests then demand | 15 sources in December, 6 now | **Partly fixed** (#483): 9 of the 15 pass in all arms. Open: 20030125-1 (narrow `floor ((double) f)` to `floorf (f)`), 990208-1 (inline a function in which a label's address is taken, so two inlined copies give two addresses), fprintf-chk-1, printf-chk-1, vfprintf-chk-1, vprintf-chk-1 (rewrite `__printf_chk`, `__fprintf_chk`, `__vprintf_chk` and `__vfprintf_chk` with a constant format into `puts`, `putchar` or `fputs`; the tests define the `_chk` functions to abort when called for such a format) |
| B4 | Native back end: inline assembly with x87 stack operands | 990413-2 | **Fixed** (#485): passes in A0-B1; the interpreter refuses inline assembly, group (a) |
| B5 | The address of an enclosing function's label taken in a nested function | 920415-1, 920721-4 | **Fixed** (#486): pass in all six arms under the GCC identity |
| B6 | Global register variables | pr51447 | **Fixed** (#489) for the interpreter and the native back end: P/P/L/L/P/P. The LLVM arms refuse the variable by name when they build the executable, because LLVM 23 cannot reserve `%rbx` on x86-64 (it can reserve `%r8`-`%r15`); this is LLVM's limit, not a bcc gap |
| B7 | `scalar_storage_order` | 20230630-2, 20230630-4, pr86659-1, pr87623 | **Fixed** (#491) under the GCC identity: all four pass in all six arms. Under Clang's identity the attribute is ignored with a warning as Clang does, group (a) |
| B8 | `__builtin_apply`, `__builtin_apply_args`, `__builtin_return` | pr47237 | **Fixed** (#488) under the GCC identity: passes in all six arms |
| B9 | Decimal floating point | pr80692 | **Fixed** (#493) under the GCC identity: passes in all six arms |
| B10 | A static string initializer for a flexible array member of a structure that is a union member | pr28865 | **Fixed** (#481) under the GCC identity: passes in all six arms; Clang's identity rejects it as Clang does |
| B11 | Interpreter host: no `signal` | 20101011-1, ieee/fp-cmp-1, ieee/fp-cmp-2, ieee/fp-cmp-3 | **Fixed** (#482): the three `ieee/` sources pass in all six arms. 20101011-1 now runs until its integer division by zero, which the interpreter reports as undefined behaviour; the test expects the processor's `SIGFPE`, so it moves to group (a) |
| B12 | Interpreter host: no f80 or f128 library functions | ieee/cdivchkld | **Fixed** (#482): passes in all six arms |
| B13 | Native back end: a function defined by `__attribute__ ((ifunc ("resolver")))` is dropped, so the program does not link (`undefined symbol`), where the LLVM back end emits a GNU indirect function. `language-standards.md` still lists `ifunc` as refused by lowering, which is no longer the case | gcc.dg attr-ifunc-1, -3, -4, -5 (B0 link error; A0 passes) | Open; small to medium (emit `.type sym, @gnu_indirect_function` and the resolver, or refuse by name as `native-unsupported`) |
| B14 | `wb` and `uwb` constants are rejected before C23 (`invalid octal integer constant 0uwb`, `integer constant is too large`), though bcc accepts `_BitInt` there as a reported extension, as GCC and Clang accept both | gcc.dg bitint-109, bitint-121, bitint-124, builtin-stdc-bit-1, builtin-stdc-rotate-1, builtin-stdc-rotate-4, torture/bitint-76 | Open; small |
| B15 | C23 digit separators: `0x0'e-0xe` is lexed as one preprocessing number, taking `e-` after a separator as an exponent; C23 §6.4.8 reaches `e sign` only from a preceding pp-number, so it is `0x0'e`, `-`, `0xe`, as GCC and Clang lex it | gcc.dg c23-digit-separators-1 | Open; small |
| B16 | `alignas (0)` in a declaration without a declarator (`alignas (0) struct s;`) is an error; GCC and Clang warn that it is ignored (an alignment of zero has no effect, C11 §6.7.5p6) | gcc.dg c11-align-2 | Open; small |
| B17 | `<stddef.h>` does not define C23's `unreachable` macro (C23 §7.21.1) | gcc.dg c23-unreachable-1 | Open; small |
| B18 | Internal errors: "VLA bound was not evaluated" for a variably modified member type of a compound literal inside `sizeof` (typename-vla-5, -6), and "an automatic object is used outside its function" for a nested function whose parameter type has a variably modified structure reading the enclosing function's object (pr106465). Both occur with December's binary too | gcc.dg typename-vla-5, typename-vla-6, pr106465 | Open; medium. GCC 15 accepts all three; Clang rejects variably modified structure members, and GCC 13 gets typename-vla-5's size wrong (the fix is in GCC 15) |

Reduced reproducers for the open items (the December record has those of
B2 and B3):

```c
/* B2, --compiler-identity=gcc: "not yet supported by lowering: a builtin
   this compiler does not know". */
int main (void) { return __builtin_uabs (-1) != 1u; }
```

```c
/* B13, --backend=native: "ld.lld: error: undefined symbol: magic";
   exits 0 through the LLVM back end. */
static int impl (void) { return 42; }
static int (*resolve (void)) (void) { return impl; }
int magic (void) __attribute__ ((ifunc ("resolve")));
int main (void) { return magic () != 42; }
```

```c
/* B14, -std=c11: "invalid octal integer constant `0uwb`"; accepted with
   -std=c23, and by gcc and clang in C11 mode. */
int main (void) { return 0uwb + 0wb; }
```

```c
/* B15, -std=c23: "invalid hexadecimal integer constant `0x0'e-0xe`". */
_Static_assert (0x0'e-0xe == 0, "");
int main (void) { return 0; }
```

```c
/* B16, -std=c11: "invalid alignment specifier". */
#include <stdalign.h>
alignas (0) struct s;
int main (void) { return 0; }
```

```c
/* B17, -std=c23: "#error no". */
#include <stddef.h>
#ifndef unreachable
#error no
#endif
int main (void) { return 0; }
```

```c
/* B18, --compiler-identity=gcc: "internal error: lowering is missing a
   semantic fact: VLA bound was not evaluated". */
int main (void) {
  int a = 1;
  char tmp[2];
  return sizeof (*(++a, (struct { char (*x)[a]; }){ &tmp }).x) != 2;
}
```

pr106465's internal error needs the test's own nested functions; the smaller
forms tried (a nested function whose parameter type is
`struct { char p[++n]; } *`) compile and run correctly.

## `gcc.dg` run tests

The corpus directory holds only `gcc.c-torture` and five `gcc.dg` files, so
`gcc/testsuite/gcc.dg`, `c-c++-common`, `gcc.c-torture` and `lib` were
extracted into the scratch directory from the same verified archive. The
runner needs no change: given `gcc.dg` as `--source`, with `--recursive`,
it takes the sources named by `--match`, one per test.

```sh
g=$d/dg/gcc-15.2.0/gcc/testsuite/gcc.dg
python3 -I $d/tools/dg_select.py "$g" . > $d/dg-top.list           # dg-do run, x86-64 Linux selectors
python3 -I $d/tools/dg_select.py "$g" torture > $d/dg-torture.list
args=(); while read -r f; do args+=(--match "$f"); done < <(cat $d/dg-top.list $d/dg-torture.list)
python3 scripts/run_gcc_torture_execute.py --source "$g" --recursive \
    --bcc "$d/bin/bcc-rust-518120661" --output "$d/dg-run" --output-anywhere \
    --arms A0,B0 --bcc-option=--compiler-identity=gcc \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "${args[@]}"
```

The selection takes every `dg-do run` test of `gcc.dg` (1,105 of 1,118) and
`gcc.dg/torture` (1,021 of 1,022) whose `dg-do run` target selector admits
x86-64 Linux (13 and 3 skipped: Solaris, Darwin, MinGW, m68k). Nine more that
slipped through a substring match on `*-*-*` (`var-expand3`, `torture/arm-fp16-*`,
`torture/mips-hilo-2`, `torture/pr19683-1`, for PowerPC, Arm and MIPS) are
left out of the counts below, which leaves 2,117. The first run lacked the
headers outside `gcc.dg` that 16 tests include; after extracting them, those
16 were rerun (`dg-run-headers`) and all pass in both arms, and the counts use
that rerun. Selecting by 2,124 `--match` patterns took the runner about 14
minutes before the 266-second survey began, as it matches every pattern
against every one of the 17,982 files.

This survey is rougher than the torture one. The runner applies only the
`dg-options` bcc implements, so a test that states `-O2` runs unoptimized in
both arms; it does not apply GCC's default `gcc.dg` flags (`-ansi
-pedantic-errors` for a test without `dg-options`), options under a target
selector, `dg-require-effective-target`, or `dg-additional-sources`.

| | Sources | A0 pass | B0 pass | Pass in both |
| --- | ---: | ---: | ---: | ---: |
| `gcc.dg` | 1,104 | 937 | 934 | 933 |
| `gcc.dg/torture` | 1,013 | 931 | 932 | 931 |
| Total | 2,117 | 1,868 | 1,866 | 1,864 |

By class, `gcc.dg` has in A0 / B0 74 / 74 wrong results, 52 / 52 front-end
errors, 22 / 25 link errors, 16 / 16 lowering refusals and 3 / 3 internal
errors (B18); `gcc.dg/torture` has 30 / 29 wrong results, 27 / 27 front-end
errors, 14 / 14 link errors and 11 / 11 lowering refusals. The two arms
differ on six tests: B13's four, `atomic-store-6` (B0 only: the native
driver links libatomic for `__atomic_store_16` and the LLVM driver does not;
GCC inlines it under the test's `-mcx16`, which the runner does not apply)
and `torture/bfloat16-builtin-issignaling-1` (B0 only, under
`-fsignaling-nans`, which neither arm implements).

The 253 tests that fail in an arm, by cause, each counted once. "gcc -O0" and
"clang -O0" mean the test built with host GCC 13.3 and the pinned Clang at
`-O0` with the options the runner applied, and run.

| Tests | Cause | Kind |
| ---: | --- | --- |
| 39 | Other options bcc does not implement: `-fexceptions` with `unwind.h` (7 `cleanup-*`), `-fsplit-stack` (7), `-foptimize-sibling-calls` (7: they check that calls are tail calls), `-fstack-protector` (3), `-mgeneral-regs-only` (5, interrupt handlers), `-flto` (2), and one each of `-mms-bitfields`, `-fprofile-arcs`, `-fshort-wchar`, `-fno-signed-zeros`, `-Ofast`, `--specs`, `-fipa-pta`, `-fexec-charset` (each test counted once; some state two) | options |
| 35 | C23 and C2y features: B14 (7), C23 tag compatibility and composite types (11 front-end errors; 3 more, `gnu23-tag-alias-2`, `-5`, `-7`, abort on type-based aliasing assumptions, as in the 2026-11-01 record), C2y `if` declarations (6) and named loops (1), refused by lowering; `c23-tag-alias-3` (a fixed-underlying enumeration in lowering), B15, B17, `int x = {};` (an empty scalar initializer, refused by lowering), `typeof` redeclarations (`c23-typeof-1`), C2y `~` on a complex operand and the `1ill` imaginary suffix | gaps; C23 is not bcc's default |
| 33 | GCC's object-size analysis precision, `counted_by` and `-fstrict-flex-arrays` (`builtin-(dynamic-)object-size-*`, `flex-array-counted-by-*`, `pr101836*`, `strict-flex-array-3`); the precision part was triaged on 2026-11-01 ([GCC run tests that abort](gcc-run-test-aborts-2026-11-01.md)) | GCC's optimizer and options |
| 24 | Multi-file tests (`dg-additional-sources`), which a single-file runner cannot build | runner |
| 16 | Need a GCC optimization at `-O2` that A0 and B0 do not run (`link_error` calls left in, or an unreferenced `extern` kept) | GCC's optimizer |
| 12 | `_Float128x` tests, which require an effective target x86-64 does not have (GCC skips them; the runner applies no `dg-require-effective-target`) | runner |
| 12 | GCC 14's `hardbool` attribute, ignored as unknown (gcc 13 lacks it too) | gap |
| 11 | An ordered comparison of a NaN raises no `FE_INVALID` (`torture/inf-compare-*`, `pr52451`, `pr91323`, `pr93133`); `clang -O0` fails them too, `gcc -O0` passes | as Clang |
| 11 | Other GCC extensions bcc lacks: `__builtin_tgmath` (3), `__builtin_call_with_static_chain`, `__builtin_counted_by_ref`, `__builtin_va_arg_pack_len`, aliases of assembler labels, named loops under `-std=gnu99`, a designator into a flexible array member, `-fplan9-extensions`, an SSE builtin (`torture/pr50444`) | gaps |
| 10 | Static initializers of `_FloatN` and `_FloatNx` values (`torture/float*-builtin`, 6: "this static initializer"), decimal default initializers (3: "this initializer"), complex `__bf16` through a `mode` attribute | gaps |
| 10 | Options bcc does not implement whose effect the test observes: `-fsignaling-nans` (7), `-frounding-math` (3) | options |
| 10 | GCC's GIMPLE front end (`__GIMPLE`, `-fgimple`) | GCC internal |
| 8 | Fail with `gcc -O0` and `clang -O0` too: the test needs its optimization or a GCC 14+ behaviour (`alias-14`, `bitfld-9`, `attr-ms_struct-1`, `-2`, `field-merge-6`, `pr119151`, `pr82274-1`, `signbit-6`) | GCC's optimizer |
| 4 | B13, native `ifunc` | gap |
| 4 | The runner applies no option under a target selector and none of GCC's defaults (`atomic-store-6`, `strlenopt-64`, `pragma-align`), or cannot expand `${srcdir}` (`pr33919`) | runner |
| 3 | B18, internal errors | gap |
| 3 | Variably modified parameter types with side effects (`typename-vla-3`, `-4`; `vla-stexp-2` rejects `[*]` in a parameter's compound literal) | gaps; Clang rejects all three |
| 8 | Remaining single causes: B16, `__builtin_prefetch` with a read/write argument other than 0 or 1 (an error, as in Clang; GCC warns), `typeof` redeclarations before C23 (`c11-typeof-2`, `gnu11-typeof-3`), `fwrapv-2` (`clang -O0` aborts too), `loop-2` (an undefined `extern` GCC's `-O2` removes), `pr87054` (an `__int128` operand for the `x` constraint, which gcc and clang accept at `-O0`) and `torture/pr71598-2` (its `-fshort-enums` is not applied) | mixed |

## What was checked and how

- The counts come from each run's `results.jsonl` (the same as its
  `summary.md`); the December counts were recomputed from the December runs'
  `results.jsonl` in `build/scratch.r49tBb` (`execute-top5`,
  `execute-top5-gcc`, `execute-rec5`) by the same script and agree with the
  December record. The signature changes and the regression check are
  `tools/compare.py`; the per-source lists in the triage come from
  `tools/triage-*.txt` built from the new runs.
- Every source in the GCC-identity non-pass list was matched to its December
  triage entry by its signature and the interpreter's or compiler's message;
  the B3 sources still open were read for the fold they demand; the B2
  remainder, B13-B17 and B18's first reproducer were run on the survey's
  binary, and B14-B17 with host `gcc` 13.3 and the pinned Clang.
- B18's internal errors were reproduced with December's binary
  (`bcc-rust-a4b9758cc`), so they are not regressions.
- For the `gcc.dg` run, every test failing in an arm was built and run with
  `gcc -O0` and `clang -O0` (`tools/dg_ref.py`, `ref/results.txt`), and the
  cause table was produced by `tools/dg_classify.py` with a hand-assigned
  list (`tools/dg_manual.txt`) for the tests no rule placed; the counts of its
  mixed rows are approximate in their attribution, not in their total.
- Not checked: `builtins/` under its real multi-file harness, DejaGnu target
  selectors, effective-target requirements and default flags, and any
  target other than `x86_64-unknown-linux-gnu`.

The survey outputs, the scripts named above and the extracted `gcc.dg` tree
are in `build/scratch.M0ECQg`.
