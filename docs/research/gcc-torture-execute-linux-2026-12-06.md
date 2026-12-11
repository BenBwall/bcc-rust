Superseded by the [2026-12-11 rerun](gcc-torture-execute-linux-2026-12-11.md), which keeps this record's options and marks each B item's status.

Research date: 2026-12-06.

GCC 15.2.0 `gcc.c-torture/execute` was surveyed through bcc code generation on
an x86-64 Linux host, for `--target=x86_64-unknown-linux-gnu`, in all six arms
of `scripts/run_gcc_torture_execute.py`. The previous record,
[gcc-torture-execute-results.md](gcc-torture-execute-results.md), is from
2026-10-11 to 2026-10-13, on Windows, for `x86_64-w64-windows-gnu`, with four
arms; it is unchanged.

The compiler is the **dev-profile** (unoptimized, `cargo build`) binary of
`main` at `a4b9758cc`. This host does not build the release profile, so the
elapsed times below are not comparable with the October release-build times;
the class counts are. Host: Linux 6.8.0 x86-64, glibc 2.39, 8 CPUs; host
`gcc` 13.3.0 and the pinned `target/llvm/bin/clang` 23.1.5 are the reference
compilers in the triage.

No arm crashes the compiler in any of the runs, and no failure of a native
arm was traced to wrong code generated for a conforming program: every
non-pass is triaged below. That is a statement about the failures only. A
test passes when its program exits with status 0, which does not establish
that the program was compiled correctly.

The counts and signatures are from a rerun on 2026-12-07 with the same
compiler binary, after review changed which options the runner passes (see
"The runner" below); the runs they replace are kept beside them.

## Commands

```sh
cargo build                                   # dev profile
d=$(mktemp -d build/scratch.XXXXXX)           # corpus and all output
python3 -c 'import sys; sys.path.insert(0, "scripts")
from pathlib import Path; from run_gcc_torture import prepare_corpus
print(prepare_corpus(Path(sys.argv[1]) / "corpus"))' "$d"   # download, SHA-512 check, extract

run() { name=$1; shift; python3 scripts/run_gcc_torture_execute.py \
    --source "$d/corpus/gcc-15.2.0" --bcc "$d/bin/bcc-rust" \
    --output "$d/execute-$name" --output-anywhere \
    --target x86_64-unknown-linux-gnu --jobs 4 --timeout 60 "$@"; }
run top5                                              # top level, default (Clang) identity
run top5-gcc --bcc-option=--compiler-identity=gcc     # top level, GCC identity
run rec5 --recursive                                  # with ieee/ and builtins/
```

`prepare_corpus` extracts `gcc.c-torture` only. Five execute sources include a
file from `gcc.dg` (`pr105777.c`, `pr109938.c`, `pr109986.c`, `pr30314.c`,
`pr98304-2.c`); those five `gcc.dg` files were extracted from the same verified
archive by hand, and all five sources then pass in every arm.

Each run was wrapped in `systemd-run --user --scope -p MemoryMax=6G`. The
runner's deadline is 60 seconds per compiler or program process (the dev-profile
interpreter is slow); no process reached it. Each generated program runs in its
own process group under a 1 GiB address-space limit with core files off. Every
survey command exits 1, because wrong results and arm disagreements remain in
the raw output even where the triage explains them.

The reruns used four workers while other builds ran on the host. A bcc binary
finds its linker at `target/llvm/bin/clang` of the checkout it was built in,
so that path has to exist for the compiled arms; without it every one of them
is a link error.

### The runner

The runner changed with this survey: `--target`, `--memory-limit-mb`,
`--bcc-option` and `--output-anywhere` are new, and it now passes on the
`dg-options` that state a code-generation contract bcc implements: both
polarities of `-fwrapv`, `-fstrict-overflow`, `-ftrapv`, `-ftrapping-math`,
`-ffast-math`, `-fcommon`, `-finline`, `-fbuiltin`, `-fomit-frame-pointer` and
`-fpermissive`, and `-fno-builtin-name`. Each is passed as the source writes
it and in the source's order, so bcc resolves `-fwrapv -fno-wrapv` as GCC
does, and the runner adds no option of its own. It reads an option list
quoted with braces as well as with quotation marks; 930529-1 states `-fwrapv`
that way.

bcc honours `-fpermissive` under the GCC identity only, as Clang ignores it.
The 32 sources that state it therefore fail in the front end under the default
identity, on the implicit `int` and implicit function declarations Clang
rejects too (the pinned `clang -fpermissive` rejects all 32), and pass under
the GCC identity.

Earlier runs are kept for comparison. `execute-top` applied none of these
options: it has the same 79 front-end errors, five more for the `gcc.dg`
includes, which were not yet extracted, and five more A1 wrong results (the
`-fwrapv` sources). `execute-top3`, `execute-top3-gcc` and `execute-rec3` are
the runs this record first reported: there the runner also turned
`-fpermissive` into Clang's `-Wno-error=implicit-int` and the other GCC 14
permerror groups, which let those 32 sources pass under the default identity,
dropped the negative form of each option, and did not read 930529-1's
directive.

## Counts per arm

Top-level `execute/*.c`, 1,677 sources, default identity (`execute-top5`,
193 s):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1537 | 1533 | 1588 | 1575 | 1587 | 1575 |
| frontend-error | 79 | 79 | 79 | 79 | 79 | 79 |
| lowering-unsupported | 1 | 1 | 1 | 1 | 1 | 1 |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 1 | 1 |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 50 | 46 | 0 | 0 | 0 | 0 |
| wrong-result | 10 | 18 | 9 | 18 | 9 | 17 |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 0 | 4 | 0 | 4 |

1,525 sources pass in all six arms and 1,574 in all four native arms; 64
sources have an arm disagreement. 32 of the 79 front-end errors are the
sources that state `-fpermissive`.

The same sources with `--compiler-identity=gcc` (`execute-top5-gcc`, 171 s),
which is the fairer reading of a GCC test suite: under its default Clang
identity bcc rejects, as Clang does, the GNU C that only GCC accepts.

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1610 | 1606 | 1664 | 1651 | 1663 | 1651 |
| frontend-error | 8 | 8 | 8 | 8 | 8 | 8 |
| lowering-unsupported | 3 | 3 | 3 | 3 | 3 | 3 |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 1 | 1 |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 52 | 48 | 0 | 0 | 0 | 0 |
| wrong-result | 4 | 12 | 2 | 11 | 2 | 10 |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 0 | 4 | 0 | 4 |

1,598 sources pass in all six arms and 1,650 in all four native arms.

For comparison, the last October table (2026-10-13, Windows, release build,
default identity, ten-second deadline) had, for interpret / interpret-bcc / A0 /
A1: 1277 / 1283 / 1340 / 1330 passes, 137 front-end refusals, 176 lowering
refusals, 4 ABI refusals, 68 / 61 traps, 15 / 16 / 15 / 25 wrong results, one
native timeout and 4 link errors. The B arms did not exist. The lowering
refusals (176 to 1), ABI refusals (4 to 0) and front-end refusals (137 to 79)
account for nearly all of the 248 additional A0 passes.

Recursive run, 1,890 sources (`execute-rec5`, 193 s):

| Class | interpret | interpret-bcc | A0 | A1 | B0 | B1 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1602 | 1598 | 1656 | 1640 | 1655 | 1640 |
| frontend-error | 79 | 81 | 79 | 81 | 79 | 81 |
| lowering-unsupported | 6 | 6 | 6 | 6 | 6 | 6 |
| abi-unsupported | 0 | 0 | 0 | 0 | 0 | 0 |
| native-unsupported | 0 | 0 | 0 | 0 | 1 | 1 |
| compiler-crash | 0 | 0 | 0 | 0 | 0 | 0 |
| interpreter-trap | 193 | 187 | 0 | 0 | 0 | 0 |
| wrong-result | 10 | 18 | 9 | 18 | 9 | 17 |
| timeout | 0 | 0 | 0 | 0 | 0 | 0 |
| link-error | 0 | 0 | 140 | 145 | 140 | 145 |

`ieee/` has 69 sources: 65 / 65 / 68 / 65 / 68 / 65 pass. `builtins/` has 144
sources (116 tests, `lib/` and the `-lib.c` companions) and none passes: GCC's
`builtins.exp` links every test with its `-lib.c` file and `lib/main.c`, which
a single-file survey does not do. For want of that harness 139 sources fail in
the unoptimized arms (the interpreter finds no `main`, and the compiled arms
do not link) and 137 in the optimized arms. The other two, `lib/bfill.c` and
`lib/bzero.c`, are front-end errors in the optimized arms: under
`__OPTIMIZE__` they call `abort` without declaring it, which the default
identity rejects. Five sources stop in lowering in every arm (cause B2
below).

## Triage

I0/I1 are the interpreter arms; a signature such as `T/T/P/P/P/P` lists
I0/I1/A0/A1/B0/B1 with P pass, F front-end error, U lowering refusal, N native
refusal, T interpreter trap, W wrong result, L link error. "GCC id" is the
result under `--compiler-identity=gcc` where it differs.

### (a) The test assumes something bcc legitimately differs on

| Cause | Sources | Default | GCC id |
| --- | --- | --- | --- |
| Nested functions; Clang has none, and bcc accepts them under the GCC identity only | 20000822-1, 20010209-1, 20010605-1, 20030501-1, 20040520-1, 20090219-1, 920428-2, 920501-7, 920612-2, 921017-1, 921215-1, 931002-1, comp-goto-2, nest-align-1, nest-stdar-1, nestfunc-1, nestfunc-2, nestfunc-5, nestfunc-7, pr103405, pr22061-3, pr22061-4, pr24135, pr71494 | F | pass |
| Same, and the nested function then meets another cause | 20061220-1 (inline assembly in the interpreter), nestfunc-3 (signed overflow: `sum` doubles 1,000 times), nestfunc-6 (`longjmp` out of a `qsort` comparison in the interpreter), 920415-1 and 920721-4 (B5), pr51447 (B6) | F | T, T, T, U, U, F |
| The source states `-fpermissive` for its implicit `int` or implicit function declarations. Clang ignores the option and rejects them, as bcc does under its identity | 20000412-3, 20010605-2, 20020314-1, 20020819-1, 20031211-2, 20040223-1, 20041019-1, 20120427-1, 20120427-2, 920908-2, 921110-1, 930111-1, 930208-1, 930702-1, 930818-1, 931017-1, 931018-1, 931208-1, 941101-1, 941110-1, 950322-1, 950426-1, 950512-1, 950621-1, 960218-1, 960402-1, cmpsf-1, cmpsi-1, cmpsi-2, divmod-1, pr22061-1, pr55875 | F | pass |
| Variably modified structure members (GCC only) | 20020412-1, 20040308-1, 20040423-1, 20041218-2, 20070919-1, align-nest, pr41935, pr82210 | F | pass |
| `__builtin_shuffle` (GCC only) | pr85331, pr94591 | F | pass |
| Address of a vector element (GCC only) | pr108292 | F | pass |
| A pointer argument that does not match an old-style definition, or `&array` for `__builtin_setjmp`'s buffer: an error in Clang 23, accepted by GCC | 920302-1, pr60003 | F | pass |
| `return;` in a function returning a value under `-std=gnu89`: an error in Clang in every mode | 920728-1 | F | pass |
| A bit-field wider than `int` keeps its declared width in GCC and promotes to its declared type in Clang (C99 §6.7.2.1p4 leaves other bit-field types implementation-defined) | bitfld-3, bitfld-5, pr32244-1, pr34971 | W in all arms; Clang aborts too | pass |
| Out-of-range floating conversion (`(int)2147483648.0f`, C99 §6.3.1.4p1); GCC folds it to `INT_MAX` | 20031003-1 | T/T/W/W/W/W; Clang aborts too | pass |
| C23 `va_start (ap)` and `f (...)`: GCC 15 defaults to `gnu23`, bcc to `gnu17`; the source passes in every arm with `-std=gnu23` | pr117432 | F | F |
| The test defines `llabs` to abort and expects the call to be expanded inline (C99 §7.1.3: redefining a library function is undefined) | 20021127-1 | W in all arms | same |
| `-finstrument-functions` is not implemented, so the profiling hooks are never called | eeprof-1 | W in all arms; fails with gcc and clang without the option too | same |
| Requires an optimization GCC performs when `__OPTIMIZE__` is defined, which `--opt=bcc` defines: see B3 | 20020720-1, 20041114-1, compare-3, shiftopt-1, ieee/compare-fp-3, ieee/fp-cmp-6, ieee/fp-cmp-9 (link errors); 20030125-1, 990208-1, bcp-1, builtin-constant, fprintf-chk-1, printf-chk-1, vfprintf-chk-1, vprintf-chk-1 (aborts) | P/P/P/L/P/L and P/W/P/W/P/W | same |
| Calls `link_error` unless the compiler optimizes; fails to link with `gcc -O0` and `clang -O0` too | ieee/fp-cmp-7 | P/P/L/L/L/L | same |
| `__builtin_return_address (1)` walks the frame-pointer chain, and LLVM's `-O2` code omits frame pointers. The A1 code keeps every call to the test's `noinline` functions; the program aborts as built, and exits 0 when `-fno-omit-frame-pointer` is added to the A1 options. `clang -O2` aborts too, with or without that option; `gcc -O2` does not. The interpreter refuses a return address above level 0 | 20010122-1 | T/T/P/W/P/P | same |
| Undefined behaviour the interpreter reports and compiled code tolerates: signed overflow (920730-1, loop-3b, arith-rand, arith-rand-ll), pointers outside their object (920922-1, 991014-1, loop-2e, pr103255, pr34176, ptr-arith-1, 20011121-1, pr79286, return-addr), uninitialized reads (20030404-1, 20090527-1, 20100430-1, pr101188), a call that does not match the old-style definition (20001101, 20051012-1, 920501-1, 921202-1, 921208-2, pr67037), `memcpy (p, p, n)` (string-opt-18) | 24 sources | T/T/P/P/P/P or T/P/P/P/P/P | same |
| Inline assembly, which the interpreter cannot run | 20020107-1, 20030222-1, 20071220-1, 20071220-2, 990130-1, pr103376, pr110252-2, pr38533, pr40657, pr41239, pr43385, pr43560, pr45695, pr49279, pr49390, pr52286, pr65053-2, pr65956, pr84524, pr85156, stkalign | T/T/P/P/P/P | same |
| `main (int)` with a GNU alias; the interpreter enters `main` with no or two arguments | alias-4 | T/T/P/P/P/P | same |
| Compares the stack pointer after `__builtin_longjmp` with `alloca (0)` results; interpreter objects are distinct allocations | pr64242 | W/W/P/P/P/P | same |
| `scalar_storage_order("big-endian")`: ignored with a warning under the Clang identity, as Clang does, refused under GCC's (B7) | 20230630-2, 20230630-4 (W in all arms), pr86659-1, pr87623 (pass: they only compare two layouts) | W or pass | F |

### (b) bcc bugs and missing features

No cause in this group is wrong native code or a compiler crash.

| | Cause | Sources | Status |
| --- | --- | --- | --- |
| B1 | Interpreter: `__builtin_return_address (0)` is a different value in each activation, so two calls from one call site disagree | pr17377 (W/W/P/P/P/P) | Fixed in #476 |
| B2 | Lowering refuses library builtins it has no descriptor for: `__builtin_imaxabs`, `__builtin_uabs`, `__builtin_fprintf`, `__builtin_fputs`, `__builtin_printf_unlocked` | builtins/abs-3, uabs-3, fprintf, fputs, printf | Open; small to medium. Probing the family shows more of it: bcc also refuses `__builtin_vprintf`, `__builtin_vfprintf`, `__builtin_vsprintf` and `__builtin_vsnprintf`, which GCC and Clang both have, and GCC's `__builtin_fputc`, `__builtin_fwrite`, `__builtin_putc` and the `_unlocked` forms. Each needs a library descriptor; a descriptor also makes the ordinary name an implicitly declared library function, so the `FILE *` ones change what an undeclared `fprintf` means and need that settled first |
| B3 | `--opt=bcc` defines `__OPTIMIZE__` but does not perform folds GCC's tests then demand | 15 sources, above | Open; each fold is small, the set is open-ended |
| B4 | Native back end: inline assembly with x87 stack operands (`t`, `u`, `f` constraints) | 990413-2 (N in B0/B1) | Open; medium. Note 2026-12-10: implemented on `agent/native-x87-asm` (GCC's register-stack rules in the native selector, per-register x87 clobbers in the IR); 990413-2 then passes in B0 and B1. The counts above are as recorded on 2026-12-06 |
| B5 | The address of an enclosing function's label taken in a nested function (`&&lab` across functions, with a non-local `goto *`) | 920415-1, 920721-4 (GCC id) | Fixed on 2026-12-10: both sources pass in all six arms under the GCC identity (they were U in each). Neither needs a non-local `goto *`, which GCC does not have: the nested function returns the address and the label's own function jumps (`middle-end.md`, "GNU nested functions") |
| B6 | Global register variables (`register void *p asm ("rbx");`) | pr51447 (GCC id) | Fixed for the interpreter and the native back end (2026-12-10): the variable is a fixed register of the module, and a non-local goto carries it over the `longjmp` that performs the jump. `pr51447` went from F/F/F/F/F/F to P/P/L/L/P/P: the LLVM arms (A0, A1) still refuse it, now by name when they build the executable, which the survey counts as a link error: LLVM 23 can reserve `%r8`-`%r15` on x86-64 but not `%rbx`, so the test passes there only with another register (`middle-end.md`, "GNU global register variables") |
| B7 | `scalar_storage_order` | 20230630-2, 20230630-4, pr86659-1, pr87623 | Open; large. Note 2026-12-10: implemented on `agent/scalar-storage-order` under the GCC identity (attribute, pragma and `-fsso-struct`; `language-standards.md`, "Scalar storage order"); the four sources then pass in all six arms under that identity (they were F in each), and the Clang identity is unchanged. The counts above are as recorded on 2026-12-06 |
| B8 | `__builtin_apply`, `__builtin_apply_args`, `__builtin_return` | pr47237 | Fixed 2026-12-10: implemented for the GCC identity on the Linux targets (middle-end.md, "GCC's untyped calls"); pr47237 goes from lowering-unsupported on all six arms (U/U/U/U/U/U) to pass on all six |
| B9 | Decimal floating point (`0.DD`, `_Decimal64`) | pr80692 | Fixed under the GCC identity on 2026-12-11: `_Decimal32`, `_Decimal64` and `_Decimal128` as GCC's BID types, folded by a software model of libgcc's routines and lowered to calls of them (language-standards.md, "Decimal floating types"); pr80692 goes from frontend-error in all six arms to pass in all six with `--compiler-identity=gcc`. Under the default Clang identity it stays a frontend error, as Clang refuses the types on x86-64 |
| B10 | A static initializer for a flexible array member of a structure that is itself a union member (`union B { struct A a; char b[...]; } b = { { 1, "..." } };`); GCC accepts it, Clang and bcc reject it under both identities | pr28865 | Open; small to medium |
| B11 | Interpreter host: no `signal` | 20101011-1, ieee/fp-cmp-1, ieee/fp-cmp-2, ieee/fp-cmp-3 | Open; medium (needs asynchronous delivery of `SIGFPE` and `SIGILL`) |
| B12 | Interpreter host: no f80 or f128 library functions | ieee/cdivchkld | Open; medium |

Reduced reproducers:

```c
/* B1: prints 0 under --interpret, 1 when compiled. */
int printf (const char *, ...);
__attribute__ ((noinline)) void *f (void) { return __builtin_return_address (0); }
__attribute__ ((noinline)) void *y (void) { return f (); }
int main (void) { void *v = y (), *w = y (); printf ("%d\n", v == w); return 0; }
```

```c
/* B2: "not yet supported by lowering: a builtin this compiler does not know". */
int main (void) { return __builtin_imaxabs (-1) != 1; }
```

```c
/* B3, --opt=bcc: each leaves a call that GCC and clang -O2 remove. */
void link_error (void);
void f1 (double x) { if (__builtin_fabs (x) < 0.0) link_error (); }            /* 20020720-1 */
void f2 (int x, int y) { if (x < y && x > y) link_error (); }                  /* compare-3 */
void f3 (unsigned x) { if (0 << x != 0) link_error (); }                       /* shiftopt-1 */
void f4 (int v) { if (!(v <= 0 || (unsigned long) (unsigned) (v - 1) < 4294967295u)) link_error (); } /* 20041114-1 */
int f5 (void) { int size = sizeof (int); return __builtin_constant_p (size); } /* builtin-constant: expects 1 */
int main (void) { return 0; }
```

```c
/* B4, --backend=native: "inline assembly with x87 stack operands". */
double f (double x) { double r; __asm__ ("fsqrt" : "=t" (r) : "0" (x)); return r; }
int main (void) { return f (4.0) != 2.0; }
```

```c
/* B5, --compiler-identity=gcc: "not yet supported by lowering: label addresses"
   in the survey's binary; it exits 0 since 2026-12-10. */
int main (void) {
  __label__ out;
  void *target (void) { return &&out; }
  goto *target ();
  return 1;
 out:
  return 0;
}
```

```c
/* B6: "auto and register are not permitted at file scope". */
register void *p __asm__ ("rbx");
int main (void) { return 0; }
```

```c
/* B10: "initialization of flexible array member is not allowed". */
struct A { int a; char b[]; };
union B { struct A a; char b[sizeof (struct A) + 31]; };
union B b = { { 1, "123456789012345678901234567890" } };
int main (void) { return b.a.b[0] != '1'; }
```

```c
/* B11, --interpret: "call to @signal, which has no definition". */
#include <signal.h>
int main (void) { signal (SIGINT, SIG_IGN); return 0; }
```

## What was checked and how

- The six-arm counts come from each run's `summary.md` and `results.json`;
  the per-source signatures above were generated from `results.json` of
  `execute-top5`, `execute-top5-gcc` and `execute-rec5`, the reruns of
  2026-12-07 with the binary of the first runs (same SHA-512 in each
  manifest). Between the runs, the 32 `-fpermissive` sources changed under
  the default identity and 930529-1 under both; `-ffast-math` (pr39501) and
  `-fomit-frame-pointer` (pr84521) are now passed on and both sources still
  pass in every arm. No other source changed class in any arm.
- Every source that fails in every arm, or fails in a compiled arm, was built
  with host `gcc` and the pinned `clang` at `-O0` and `-O2` and run under the
  same 1 GiB limit; where the table says Clang or GCC fails too, that run is the
  evidence. The undefined-behaviour group was read source by source against the
  interpreter's trap text, and the sources that are new since October
  (20100430-1, pr101188, pr79286, string-opt-18, ptr-arith-1, return-addr,
  loop-3b, pr67037, nestfunc-3) were read in full.
- Not checked: `builtins/` under its real multi-file harness, DejaGnu target
  selectors (12 `dg-options` with a selector are recorded and not applied), and
  any target other than `x86_64-unknown-linux-gnu`.
