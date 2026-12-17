Research date: 2026-12-16.

Third broad third-party conformance campaign for bcc, the first since
[14 October](conformance-testing-2026-10-14.md) (round 1:
[13 October](conformance-testing-2026-10-13.md)), about 250 pull requests
later, and the first since then for the **default (Clang) identity**: the
December sweeps ([13](gcc-identity-optimizer-sweep-2026-12-13.md),
[14](differential-sweep-2026-12-14.md), [15](differential-sweep-2026-12-15.md))
used bcc's own generators and GCC's testsuite, mostly under the GCC
identity. This one runs Csmith, YARPGen, the LLVM test-suite's
`SingleSource` programs, c-testsuite, a new random ABI-exchange generator
and the host's glibc headers through every arm. Reproducers are under
[`conformance-reproducers-2026-12-16/`](conformance-reproducers-2026-12-16/).

## Summary

- **Six bcc bugs found and fixed**, one commit each, each with a unit test at
  its layer and an end-to-end fixture (below, "Findings"):
  - **F1, wrong code (ABI), Clang identity.** A record with an `_Atomic`
    member, and an `_Atomic(_Complex T)` value, travel in memory under Clang;
    bcc passed them in registers. A Clang caller of a bcc function returning
    `struct { _Atomic(int) v; }` crashed.
  - **F2, refusal of valid code, both identities.** Under `-std=c89`, bcc
    rejected its own bundled `<tgmath.h>`, `<cpuid.h>` and `<x86intrin.h>`
    (Clang's, commented with `//`) and any `-isystem` header written so.
    **F2b:** under the GCC identity, C89 then split the hexadecimal floating
    constants in bcc's own additions to `<xmmintrin.h>`.
  - **F3, wrong code (layout), both identities.** `aligned(N)` after a
    vector member's declarator lowered the vector's alignment: `V v
    __attribute__((aligned(8)))`, `V` 32 bytes, sat at offset 8 of a 40-byte
    record; GCC and Clang put it at 32 in 64 bytes.
  - **F4, wrong code (ABI), GCC identity.** Records with a flexible array
    member were MEMORY, Clang's rule; GCC since 4.4 classifies their other
    members.
  - **F5, wrong code (ABI), native back end, Clang identity, `-mavx`.** A
    variadic function's named 32-byte vector (or a record that would travel
    whole) went in YMM0; LLVM, so Clang and bcc's own LLVM back end, keep
    every vector of a variadic function on the stack.
- **A review round** (below, "Review round") completed F1, F3 and F5, gave
  the GCC identity GCC's `//*` rule in system headers, and found three more
  ABI bugs with an extended exchange generator (F6-F8), all fixed, and two
  atomic layout differences, left (L2, L3).
- **One finding left, with analysis (L1):** `#pragma ms_struct on` is
  accepted and ignored under the Clang identity; Clang gives the following
  records Microsoft bit-field layout on every target.
- **What held up.** Every native arm (LLVM at O0, O2, with and without
  `--opt=bcc`; the native back end in assembly and direct-object form, with
  and without `--opt=bcc`) agrees with Clang on every Csmith and YARPGen
  program it was given (2,988 Csmith and 2,339 YARPGen programs compared), and so
  do the seventeen option-variant arms run on every tenth program, apart
  from one slow program's deadline. All 220 c-testsuite programs pass on every
  native arm. No LLVM test-suite program is miscompiled; its non-passes are
  undefined behaviour in the test, timing-dependent output, deadlines, or
  refusals by name. No compiler panic, internal error, verifier failure or
  LLVM abort occurred in any run.
- **Refusals are by name.** No Csmith program is refused by the front end any more (in
  October 80% of default Csmith programs were, for pointer constraint
  violations, #46). The interpreter's traps are undefined behaviour in the
  program (Csmith's pointers to packed members, confirmed with UBSan), its
  step limit, or host functions it does not provide, each named.

## Tools and versions

| Item | Value |
| --- | --- |
| bcc | dev-profile builds of this branch; the random-program runs used `main` at `3654e1cc7` unchanged (`build/scratch.conf3/bcc`, SHA-256 prefix `a7d9af94f19e11ea`), since none of the fixes touches what Csmith or YARPGen generate; the ABI, suite and survey runs used the build after each fix, the final ones `ae72db3c8` |
| Reference | pinned Clang 23.1.5 (`toolchains/llvm-23.1.5`), `-O0`; a second build at `-O2` must print the same or the program is discarded |
| Second opinion | host GCC 13.3.0 (Ubuntu 24.04); the reference for the GCC identity and for decimal floating types |
| Csmith | 2.4.0, `csmith-project/csmith` commit `0cdc7103`, built here with g++ 13.3 |
| YARPGen | 2.0, `intel/yarpgen` commit `95bbeab6`, built here; `--std=c --max-array-dims=2 --emit-pragmas=none` as in October |
| LLVM test-suite | `llvm/llvm-test-suite` commit `991f4160` (2026-12-15), sparse checkout of `SingleSource/` |
| c-testsuite | `c-testsuite/c-testsuite` commit `5c727565` (2020-03-09), `tests/single-exec` |
| Host | Linux 6.8.0 x86-64 with AVX-512, glibc 2.43; shared with other agents' builds (load 10 to 40) |

Network access was available; the sources were fetched shallowly into the
scratch directory and nothing third-party was added to the repository. The
drivers were written for this host (`build/scratch.conf3/conf3.py`,
`suite.py`, `abi.py`, `abiiso.py`, `hosted.py`, not committed):
`scripts/random_program_conformance.py` and `conformance_common.py` are the
October Windows harnesses (MinGW, WSL for Linux) and do not run on a Linux
host. The new drivers keep their method: generate, build with Clang at
`-O0` and `-O2` and discard on disagreement, build and run every arm under
deadlines, and keep only failing inputs and logs. Every program's whole run
sits in its own `systemd-run --scope -p MemoryMax=2G`, and every test
program also under `RLIMIT_AS` of 1 GiB and a deadline (compile 180 s,
interpret 240 s, run 20 s; reference run 30 s).

Arms: `I0` `--interpret`, `I1` `--interpret --opt=bcc`, `A0`
`--llvm-opt=O0`, `A1` `--opt=bcc --llvm-opt=O2 --llvm-codegen-only`, `A2`
`--llvm-opt=O2`, `A3` `--opt=bcc --llvm-opt=O2`, `B0` `--backend=native`,
`B1` `--opt=bcc --backend=native`, `B2` `--backend=native --native-object`,
`B3` `--opt=bcc --backend=native --native-object`. Option variants on every
tenth program: `-fstack-protector-all` (A0, B1), `-fPIC` (A2, B0, B3),
`-fsplit-stack` (B0, B3), `-fexceptions` (A0, B1, I1), `-frounding-math`
(A3, B1), `-fno-optimize-sibling-calls` (A3, B1), `-fwrapv` (A2, B1, I1).

## Random programs

Each cell counts programs that pass; a parenthesis counts the others. The
variant column covers the seventeen option-variant arms, run on every tenth
program.

| Run | Programs | Compared | I0 | I1 | A0 | A1 | A2 | A3 | B0 | B1 | B2 | B3 | Variants |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Csmith default (seeds from 3,000,000) | 2,500 | 2,161 | 2,085 (76 refused) | 2,087 (74 refused) | 2,160 (1 timeout) | 2,161 | 2,161 | 2,161 | 2,160 (1 timeout) | 2,160 (1 timeout) | 2,160 (1 timeout) | 2,160 (1 timeout) | 211 programs: 3,573 pass, 14 refused (`I1+eh`, `I1+wrapv`) |
| Csmith `--no-pointers` (from 4,000,000 and 4,010,000) | 1,029 | 827 | 821 (6 refused) | 823 (4 refused) | 827 | 827 | 827 | 827 | 827 | 827 | 827 | 827 | 90 programs: all 1,530 pass |
| YARPGen default (from 3,000,000) | 1,500 | 1,500 | 1,441 (59 refused) | 1,481 (19 refused) | 1,500 | 1,500 | 1,500 | 1,500 | 1,500 | 1,500 | 1,500 | 1,500 | 150 programs: all 2,550 pass |
| YARPGen `--mutate=all --allow-dead-data=true --expl-loop-param=true` (from 3,100,000) | 839 | 839 | 804 (35 refused) | 825 (14 refused) | 839 | 839 | 839 | 839 | 839 | 839 | 839 | 839 | 84 programs: all 1,428 pass |

Totals: 3,529 Csmith programs (2,988 compared) and 2,339 YARPGen programs,
short of the 5,000 and 3,000 the campaign aimed for: the machine was shared
with another agent's sweep (load 10 to 40), and the runs were stopped after
about twelve hours.

Programs are "compared" when Clang `-O0` and `-O2` agree and finish in
30 s; the others are discarded. Every program refusal was the
interpreter's:

- `undefined behaviour: misaligned access`: Csmith takes pointers to
  members of `#pragma pack(1)` structures and stores through them, which is
  undefined (C11 §6.3.2.3p7); UBSan's `-fsanitize=alignment` reports the
  same store in the three programs checked (seeds 3000093 and two others).
  The `--no-pointers` configuration has none.
- `the program exceeded its step limit` (the default 10^8 instructions).

The one native non-pass, Csmith seed 3000764, exceeds the 20 s deadline
unoptimized (Clang `-O0` takes 22 s, bcc 26 to 28 s under that load) and
prints Clang's checksum when given time.

## Self-checking suites

`suite.py` builds each test with the flags its `CMakeLists.txt` chain gives
(`CFLAGS`, `CPPFLAGS`, `LDFLAGS`, `add_definitions`, `RUN_OPTIONS`; for
AVX-512 tests `-march=native`), runs Clang's build as the oracle (output and
exit status), and records whether the suite's own `reference_output` (or
c-testsuite's `.expected`) agrees with Clang's run. Excluded:
`Regression/C/gcc-c-torture` (the GCC torture tests, which the torture
survey covers), C++ tests, and directories for other architectures. Plain
bcc refuses `-ffp-contract=off` and `-msse2` (below), so they are dropped
from bcc's command lines only; bcc never contracts.

| Suite | Tests run | Outcome | I0 | I1 | A0 | A1 | A2 | A3 | B0 | B1 | B2 | B3 |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| c-testsuite | 220 | pass | 217 | 217 | 220 | 220 | 220 | 220 | 220 | 220 | 220 | 220 |
| c-testsuite | 220 | refused | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| LLVM SingleSource | 372 | pass | 156 | 161 | 297 | 295 | 297 | 295 | 297 | 295 | 296 | 295 |
| LLVM SingleSource | 372 | refused | 216 | 211 | 74 | 74 | 74 | 74 | 74 | 74 | 74 | 74 |
| LLVM SingleSource | 372 | wrong output | 0 | 0 | 1 | 3 | 1 | 3 | 1 | 3 | 1 | 3 |
| LLVM SingleSource | 372 | timeout | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 1 | 0 |

The 372 LLVM tests are 235 `UnitTests`, 100 `Benchmarks` (Polybench,
Shootout, Stanford, McGill, Misc, Dhrystone, CoyoteBench, BenchmarkGame)
and 37 `Regression/C`. c-testsuite's `.expected` agrees with Clang's run on
all 220; the LLVM suite's `reference_output` on 292 of 366 that have one
(the others hash their output, compare floating point with a tolerance, or
print timings), so Clang's run is the oracle there.

Triage of every non-pass of a native arm:

| Tests | Arms | Cause | Class |
| --- | --- | --- | --- |
| `UnitTests/2003-05-26-Shorts.c`, `2003-07-06-IntOverflow.c` | A1, A3, B1, B3 (`--opt=bcc`) | signed `int` overflow (UBSan: `-976897885 * -976897885`, `2097152 * 2097152`); the interpreter traps on the poison | test UB |
| `Benchmarks/Misc/flops.c` | all eight | prints timings times `1e-30`; only the sign of a near-zero time differs | timing-dependent output |
| `UnitTests/Vector/build2.c` | B2 once | correct output on every form, 120 to 165 s of unoptimized code under load against Clang's 19 s; past the 60 s deadline | deadline |
| 61 `Vector/AVX512*` tests | all | `unknown type name '__m512'`: bcc's headers have no AVX-512 types or intrinsics | unsupported feature |
| 8 `Vector/AVX512VL` gathers and scatters | all | `implicit declaration of function: '_mm_mmask_i32gather_epi32'` and kin | unsupported feature |
| 3 `Vector/AVX512F` tests | all | `expected an operator, found identifier` after an AVX-512 macro bcc lacks | unsupported feature |
| `Regression/C/SSE/packssdw-1.c` | all | `not yet supported by lowering: this builtin` | unsupported feature (named) |
| `UnitTests/ms_struct-bitfield-init-1.c` | all | its array bounds assert Microsoft layout under `#pragma ms_struct on` | L1 |

Interpreter-only refusals, each by name: its step limit; no host
function for `ffs`, `pthread_create`, `seed48`, `posix_memalign`,
`gettimeofday`, `time`; no way to pass program arguments (32 tests with
`RUN_OPTIONS`); `fopen` without `--interpret-allow-fs` (c-testsuite
`00187`); and undefined behaviour in the test (c-testsuite `00025` declares
`int strlen(char *)`, which the interpreter reports as a call through an
incompatible type).

Not run: 19 tests Clang 23 itself refuses (`UnitTests/Integer`'s obsolete
`__builtin_bit_select` family and implicit declarations, a Hexagon vector
test, an AArch64 benchmark).

The repository's own `benches/c` programs: all 17 pass on the eight native arms; the interpreter stops each at its step limit.

## ABI exchange

`abi.py` writes 20 random functions per program in two translation units:
the callee hashes every parameter by value (never padding: `long double` by
its ten bytes, bit-fields and `_BitInt` by value, unions by their first
member) and returns a value built from literals; the caller builds the
arguments and hashes the result. Types: integers of every width,
`__int128`, `_BitInt(N)` of 1 to 511 bits (≤64, 65-128 and wider), `float`,
`double`, x87 `long double`, `_Float16`, `__float128`, `_Complex` of each
real type, GNU vectors of 8, 16 and 32 bytes, records nesting all of these
with bit-fields, `_Atomic` members, arrays, packed and `aligned` members,
unions, empty structures and flexible array members; a quarter of the
functions are variadic and read each later argument with `va_arg`; results
in registers and in memory. Every fourth program is built with `-mavx` by
every compiler. Each program is linked in fifteen caller/callee mixes:
Clang with itself (the reference), Clang with each of A0, A3, B0, B2, B3
in both directions, and A0/B2, B2/A0, B0/B3, A3/B0, B0/B0. A decimal
variant (`_Decimal32/64/128` in place of `_BitInt`) runs against GCC 13.3
under bcc's GCC identity.

| Run | Programs (functions) | Mixes | Result |
| --- | --- | --- | --- |
| Clang reference, `main` with F1 fixed | 150 (3,000) | 2,250 | 180 wrong in 19 programs |
| the same programs after F3 | 150 | 2,250 | 55 wrong in 6 programs: the five `-mavx` programs on the native arms (F5) and seed 18 |
| Clang reference, final binary | 150 (3,000; 750 variadic; 38 programs with `-mavx`) | 2,250 | 2,240 pass; 10 wrong, all seed 18 `fn0`: the documented Clang deviation |
| GCC reference, decimal types, before F4 | 40 (800) | 600 | wrong where a record has a flexible array member (F4) |
| GCC reference, decimal types, final binary | 40 (800) | 600 | all pass |

Seed 18 `fn0` passes a `union { _Complex double; __float128 __attribute__
((aligned(8))); }`, for which Clang deviates from the psABI (`i64, double`
instead of `double, double`); `middle-end.md` records the shapes, and GCC
and bcc follow the psABI. Every caller/callee mix of bcc's own arms agreed
with each other throughout, which is why only the Clang mixes caught these.

## Hosted headers

`hosted.py headers` compiles each C17, C23 and POSIX header of
`scripts/libc_header_survey.py`'s lists alone in a unit, from this host's
glibc 2.43, with `-std=` each of `c89, c99, c11, c17, c23, gnu89, gnu99,
gnu11, gnu17, gnu23`, under each identity; the reference is Clang 23.1.5
for the Clang identity and GCC 13.3 (`c2x` for `c23`) for the GCC identity,
and a header the reference rejects is excluded. (The committed script
surveys pinned Debian and Alpine sysroots in two modes; the brief asked for
this host's headers in every mode.)

- Before F2: 2,104 of 2,106 compared rows accepted; `<tgmath.h>` failed in
  `c89` under both identities.
- After F2: all 2,106 accepted; the two excluded rows are `<stdckdint.h>`,
  which GCC 13 does not ship, in `c23` and `gnu23`. No row has a warning.
  The same on the final compiler of the review round (2,106 of 2,106).

No earlier survey of this host's headers exists to compare with; the
committed survey's README records method, not counts.

`hosted.py programs` runs eight programs of common APIs (stdio and stdlib
with `qsort`, `bsearch`, `strtol`, `printf` conversions, `sscanf`; math,
`<fenv.h>`, `<complex.h>`, `<tgmath.h>`; strings, `<ctype.h>`, wide
characters and locales; `setjmp`, `sigsetjmp`, signals, `atexit`; time,
errno, `<stdalign.h>`, `<iso646.h>`; POSIX file I/O, `mmap`, directories,
`fork`, pipes, `poll`, socket pairs; pthreads, C11 threads, atomics and
`_Thread_local`; regex, `fnmatch`, `getopt`, `tsearch`, `iconv`, byte
order) under each identity against Clang or GCC: A0, A2, B0, B1, B2 and B3
pass all sixteen. The interpreter runs `setjmp_signal.c` and refuses the
others by name, at the first host function it lacks (`csqrt`, `mkdtemp`,
`regcomp`, `div`, `iswalpha`, `pthread_create`, `timegm`).

## Review round

The review of the first version of this branch found three fixes
incomplete and two lexer gaps; the extended ABI exchange it asked for found
three more bugs. Each change below has a unit test at its layer and an
entry in a halves fixture linked against the claimed compiler.

| Item | Before | After | Commit |
| --- | --- | --- | --- |
| F1: a record holding an atomic AVX vector, `struct { _Atomic(__m256i) v; }`, `-mavx` | both bcc back ends pass it in YMM0; Clang on the stack and returns it through a hidden pointer; mixed links exit 11 or crash | memory under Clang's rules on every path: record completion records `contains_atomic` (any depth, arrays, unions) and every System V classification, ordinary or AVX-whole, asks it first | `3753b136c` |
| F5: a variadic function's named wrapper of a vector typedef'd `aligned(8)`, after seven `int` arguments, `-mavx` | bcc's slot at offset 8, Clang's at 32 (the LLVM vector type it passes is 32-aligned); the next variadic argument moved with it | classified as AVX would, then put on the stack aligned to the vector's size | `5074211f3` |
| F3: `int v __attribute__((vector_size(32), aligned(8)))` as a member, and `aligned` among a member's specifiers | 40 / 8 / 8 (size, alignment, offset) under both identities | 64 / 32 / 32 as GCC and Clang, for every order, placement and spelling (`[[gnu::...]]`) | `2164d5482` |
| F2, GCC identity: `12 //**/ +3` in a system header under `-std=c89` | 4 (Clang's rule) | 12, as GCC; Clang's identity and user code keep 4 | `33485ba11` |
| F2: `#pragma GCC system_header` or a flag-3 line marker, then `//`, `-std=c89` | rejected | still rejected: the file was lexed whole when it was opened. The sound fix is to re-lex the rest of the file where the pragma or marker takes effect and move the cursor onto the new entries; left, documented in `language-standards.md` and pinned by `line_comments_in_system_headers_survive_c89` | - |

The reviewer's layout matrix (336 records of vectors, arrays, records,
bit-fields and `long double` members with `aligned(1)` to `aligned(64)`
before, after or on both sides of the declarator, under `packed`, `#pragma
pack(2)` or neither, with and without `-mavx`): all 672 rows of the Clang
identity equal Clang 23.1.5; 640 of 672 GCC-identity rows equal GCC 13.3,
the other 32 differing only in GCC's documented `_Alignof` of 16 for a
record with a 32-byte vector without AVX (sizes and offsets agree).

### New findings with the extended generator

`abi.py` now also generates `_Atomic` members of every type it knows
(integers to `__int128`, `float`, `double`, `long double`, `_Float16`,
`_Complex` of each, pointers, vectors), records of one atomic or vector
member nested up to three deep and in unions, and vector typedefs with
`aligned(4)` to `aligned(64)`, in every argument position and as results.
Three shapes it produced are invalid or miscompiled by the references
themselves, and are left out: an atomic member of a packed record (a
misaligned atomic object; libatomic faults under GCC), an over-aligned
vector in a variadic argument (Clang's own `va_arg` disagrees with its
caller), and `_Atomic` of an over-aligned vector typedef (L2).

- **F6, `4e1e51fd2`.** Returning a 32-byte vector typedef'd `aligned(8)`
  without AVX failed ABI lowering's verifier (a panic in debug builds, an
  "invalid bcc IR" refusal otherwise): Clang returns it in XMM0 and XMM1,
  and the return area kept the 8-byte alignment. The area is now
  16-aligned. Present before this branch.
- **F7, part of `3753b136c`.** A vector member at an offset that is not a
  multiple of its size makes the record MEMORY for both compilers, which
  judge the offset by the vector type's own alignment; bcc used the
  typedef-lowered one (`struct { int a; v v; }`, `v` 8 bytes `aligned(4)`,
  went in registers). Present before this branch.
- **F8, `da4e99a55`.** A zero-sized `byval` argument (an empty union beside
  a flexible array member) takes one 8-byte stack slot in LLVM
  (`CCState::HandleByVal`); the native back end gave it none, shifting
  every later stack argument. Present before this branch.
- **L2, left.** Clang lays `_Atomic(T)` of a 16-byte or smaller T out with
  the alignment of its size, ignoring a vector typedef's `aligned(64)`; bcc
  keeps 64 under both identities (GCC keeps 64 too). The rule belongs to
  the shared type layout, which does not know the identity.
- **L3, left (GCC identity).** GCC keeps a typedef's over-alignment inside
  `_Atomic` (`_Atomic(i16)` for `int __attribute__((aligned(16)))`: 4
  bytes aligned to 16; bcc 4) and does not pad an atomic structure of
  three `char`s (3 bytes aligned to 1; bcc 4 and 4, Clang's layout).

### Exchanges on the final compiler

| Run | Programs (functions) | Mixes | Result |
| --- | --- | --- | --- |
| Clang reference, extended generator, half with `-mavx` | 160 (3,200) | 2,400 | all pass |
| GCC reference, decimal types | 40 (800) | 600 | all pass |
| `_Atomic(T)` sweep: 16 types x {sole member, beside an `int`, nested two deep, in a union, one-element array} x {without, with `-mavx`}; by value, as a result and through `va_arg`; A0, B0 and B2 against Clang in both directions | 160 | 960 | all pass |

### Compatibility

F1, F4, F5, F6, F7 and F8 change how bcc passes or returns the affected
records and vectors, and F3 changes the layout of records with an
under-aligned vector member (the reviewer's `layout_abi.c`: the member moves
from offset 8 to 32, and every later member and the record's size with
it). Objects built by an earlier bcc that exchange these types, or hold
such records in shared data, must be rebuilt; with this branch bcc's
objects match Clang's (and under the GCC identity GCC's) for them.

## Findings

### F1. Records with `_Atomic` members are MEMORY under Clang (fixed)

- Reproducer: [`atomic_member_record_return.c`](conformance-reproducers-2026-12-16/atomic_member_record_return.c).
- Cause: Clang's `X86_64ABIInfo::classify` has no case for an atomic type
  and leaves its eightbyte MEMORY, so any record with an atomic member, at
  any depth or in an array, and an `_Atomic(_Complex T)` parameter or
  result, are passed `byval` and returned `sret`; an atomic scalar or vector
  is classified as its value type (measured with `clang -S -emit-llvm`).
  GCC classifies the value types. `flattened_layout` looked through
  `TypeKind::Atomic`.
- Introduced with atomic lowering, `39990b8e7` (merged in #72).
- Fix: `762843354`, completed in the review round by `3753b136c` (the
  AVX-whole classification of a record looked through `_Atomic`).
  Lowering marks such layouts `memory` under Clang's rules. Tests: `abi::tests::conformance::atomic_members` (signatures under
  both identities, exchange with Clang on both back ends),
  `tests/fixtures/programs/atomic_member_abi.c` (halves with the claimed
  compiler).

### F2. `//` in system headers under `-std=c89` (fixed)

- Reproducer: [`c89_system_header_line_comment.c`](conformance-reproducers-2026-12-16/c89_system_header_line_comment.c).
- Cause: strict C89 lexes `//` as two slashes, and bcc did so in system
  headers too. GCC's `_cpp_lex_direct` skips its C90 check in a system
  header; Clang takes `//` for a comment it doesn't report there. bcc's
  bundled `<tgmath.h>` and the intrinsic headers are Clang's.
- Introduced when the bundled `<tgmath.h>` was embedded (`3c6aefae8`,
  #72); the C89 rule itself is `941c2c60d` (#302).
- Fix: `eaaa34fbd`, with `33485ba11` for the GCC identity. A file header
  search marks as a system header before it is lexed takes `//` as a
  comment in every mode; before `*` too under GCC's rules, not under
  Clang's. A file
  made a system header later, by `#pragma GCC system_header` or a line
  marker, keeps the mode's rule (`language-standards.md`). Tests:
  `preprocessing::tests::language_modes::line_comments_in_system_headers_survive_c89`,
  `tests/integration/target_resource_headers.rs` (`c89_resource_headers.c`,
  freestanding, both identities).
- F2b, `6189d84e4`: bcc's reciprocal helpers in `<xmmintrin.h>` compared
  with `0x1p-126f`, which the GCC identity's C89 pp-number grammar splits;
  they now use `__FLT_MIN__` and `__FLT_MAX__`. Introduced in `1069a22df`
  (#187).

### F3. `aligned` lowered a vector member's alignment (fixed)

- Reproducer: [`aligned_vector_member.c`](conformance-reproducers-2026-12-16/aligned_vector_member.c):
  Clang and GCC print `64 32`, bcc printed `40 8`.
- Cause: `vector_attribute` rebuilt a vector type with an `aligned`-only
  attribute's value wherever it met one, including after a member's
  declarator, where GCC and Clang read it as the member's storage alignment,
  which only rises. On a typedef or an object both compilers do lower a
  vector's alignment, and bcc still does.
- Introduced with GNU vector attributes, `4a6e3d26a` (#72).
- Fix: `ac6873273`, completed by `2164d5482` (`aligned` beside
  `vector_size` or among the member's specifiers). Tests:
  `semantic_analysis::tests::attributes::aligned_vector_members_keep_the_vector_alignment`,
  `tests/fixtures/programs/aligned_vector_members.c` (both identities). It
  accounts for every ABI-exchange disagreement on `main` but the five
  `-mavx` programs' native-arm ones (F5) and seed 18.
- Left, recorded before: GCC 13 reports `_Alignof` 16 for a record holding a
  32-byte vector without AVX (`language-standards.md`); the fixture prints
  alignments under Clang only.

### F4. Flexible-array records under the GCC identity (fixed)

- Reproducer: [`flexible_member_gcc_identity.c`](conformance-reproducers-2026-12-16/flexible_member_gcc_identity.c).
- Cause: the System V classifier put every record with a flexible array
  member in memory, Clang's choice. GCC since 4.4 skips the member ("the
  ABI of passing struct with a flexible array member has changed in GCC
  4.4"), so `struct { float f; double tail[]; }` is SSE.
- Introduced with System V aggregate lowering, `344144e22` (#72).
- Fix: `b313fd975`. Lowering marks the layout `memory` under Clang's rules
  only. Tests: `abi::tests::classify` (both forms),
  `tests/fixtures/programs/flexible_member_abi.c` (halves with each claimed
  compiler; the halves harness now lives in `identity_programs.rs`).

### F5. A variadic function's wide vectors on the native back end (fixed)

- Reproducer: the `named_va` case of `tests/fixtures/programs/avx_vector_abi.c`.
- Cause: with AVX a named 32-byte vector travels in YMM0 by the psABI, and
  GCC passes it so, but LLVM's `CC_X86_64_C` assigns YMM registers only
  under `CCIfNotVarArg`, so Clang and bcc's LLVM back end put every vector
  of a variadic function on the stack. bcc's signature still marked it
  wide, which only the native back end honoured. Under the GCC identity bcc
  already refused the shape by name.
- Introduced with AVX vector passing (`lowering/wide_vectors.rs`).
- Fix: `ae72db3c8`, corrected by `5074211f3`: under Clang's rules a
  variadic function's parameter AVX would pass whole goes on the stack in a
  slot aligned to the vector's size (laying the parameters out as without
  AVX had used the record's own, possibly lower, alignment); its result is
  unchanged. Tests:
  `lowering::tests::vectors::variadic_functions_keep_32_byte_vector_arguments_in_memory_under_clang`
  and `avx_vector_abi.c`'s `named_va` (`x86_intrinsics` halves test).

### L1. `#pragma ms_struct` is ignored (left)

- Reproducer: [`pragma_ms_struct_ignored.c`](conformance-reproducers-2026-12-16/pragma_ms_struct_ignored.c):
  Clang prints 4, bcc 3. From llvm-test-suite
  `UnitTests/ms_struct-bitfield-init-1.c`.
- Clang applies `#pragma ms_struct on` on every target (GCC only on Darwin).
  bcc counts the pragma as content for Clang's parser
  (`pragma_is_content`) but nothing applies it; the `ms_struct` attribute
  works. A fix needs the pragma's state carried to record completion as
  `#pragma pack`'s is; until then a warning would at least name it.

### Driver gaps seen, not changed

- Plain `bcc-rust` refuses `-ffp-contract=off` and `-msse2` with clap's
  "unexpected argument '-f' found", although bcc never contracts and SSE2
  is the x86-64 baseline; `-msse4.1`, `-mavx` and `-mavx2` are accepted. The
  GCC and Clang personalities treat both as they should. All 30 Polybench
  kernels and the SSE tests pass once the options are dropped.
- The interpreter takes no program arguments.

## Regression checks on the fixed compiler

Since F1, F4 and F5 change ABI lowering:

- `scripts/gcc_identity_differential.py` on the final binary, seeds 1 to
  1,000 of each of the default shapes, `--shapes r2` and `--shapes r3`
  (default arms, GCC and Clang identities, GCC 13.3 as an external
  reference), in 250-seed chunks: no finding of bcc's. The only findings
  are r3 seeds 581 and 696, where GCC 13.3 itself stops with an internal
  compiler error at `-O0` ("during RTL pass: expand"), as the
  [15 December record](differential-sweep-2026-12-15.md) found for that
  shape.
- GCC torture `execute` survey, compared per source and arm with the
  12-16 baseline (`build/scratch.survey1216`): top level under the GCC
  identity and recursive under the Clang identity identical; top level under
  the Clang identity identical but for `memcpy-a4` and `memcpy-a8` on B1,
  which reached the 60 s compile deadline under load (both binaries take 47
  to 66 s to compile them here) and pass when given time.

After the review round, on its final compiler: `gcc_identity_differential.py`
on round-1 seeds 1 to 1,000, no finding; the exchanges in "Review round",
all passing; the header survey above.

## Not covered

- Fewer random programs than planned (3,529 Csmith, 2,339 YARPGen; see
  above).
- The October harness `scripts/random_program_conformance.py` was not
  extended to a Linux host; the drivers used here stay in the scratch
  directory, and `scripts/reduce_conformance.py` was not
  used: each finding was reduced by hand, with `abiiso.py` isolating one
  function of an ABI program.
- The WebAssembly explorer's Node smoke test was not run: it needs a
  `--release` build, which this machine's rules forbid.
- The ABI exchange ran 3,000 functions against Clang and 800 against GCC;
  `_BitInt` widths above 511, 64-byte vectors and AVX-512 were not generated.
- No Windows or WebAssembly target: every run here is
  `x86_64-unknown-linux-gnu`.
- Clang's own test tree is not on this machine, and the pinned toolchain has
  only binaries.
- The interpreter arms of tests with program arguments, file access or
  missing host functions.
