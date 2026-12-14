Research date: 2026-12-14.

The second round of generated differential testing, after
[the first](gcc-identity-optimizer-sweep-2026-12-13.md) (which ran about
20,000 programs weighted to the GCC identity and the optimizer, and found
one front-end bug). This round covers the blind spots that record lists,
and gives the default (Clang) identity at least as much weight as GCC's.

The compiler is the **dev-profile** binary of `main` at `702b2c72f`
(after #512, #513, #514, #516 and #517), frozen as `bcc-main` in the
scratch directory. Host: Linux 6.8.0 x86-64, glibc 2.43, 8 CPUs shared
with other agents' builds and sweeps; the references are the host `gcc`
13.3.0, GCC 14.2's `cc1` (assembled and linked by the host `gcc`) and the
pinned Clang 23.1.5 (`toolchains/llvm-23.1.5`, the version bcc's default
identity imitates; the host's own Clang is 18.1), each at `-O0` and
`-O2`, and Node 26's WASI for the WebAssembly back end.

**One miscompile found and fixed** (constant folding of a comparison,
division or remainder whose operands' common type is a `_BitInt` narrower
than `int`, under both identities and on every arm), **two WebAssembly
back-end gaps fixed** (complex `*` and `/` did not link; a
compare-exchange of a small atomic structure was refused), one diagnostic
wording issue and two differences from GCC recorded, and **no panic,
internal error, verifier failure or LLVM abort, and no disagreement
between bcc's own arms** in 31,600 generated programs of the new shapes
and 5,000 of the first round's. The other differences are GCC's (a
`va_arg` crash at `-O2`, a signaling `!=` under `-fsignaling-nans`, and
the first round's GCC 14 miscompile) or the generator's own.

## The generator

`scripts/gcc_identity_differential.py --shapes r2` (unit tests in
`scripts/test_gcc_identity_differential.py`, `RoundTwoTests`) writes one
deterministic program per seed, of two to four sections. As in the first
round each program folds what it computes into a checksum, prints it and
returns it modulo 97, and is free of undefined behaviour: every integer
and vector expression is generated together with its value (the inputs
are volatile objects whose values the generator chose), so an operation
whose result its signed type cannot hold is rewritten into the unsigned
type, a zero divisor `d` into `d | 1`, and a shift count is always in
range; floating and complex values are small dyadic rationals that each
step keeps exact. Floating results are mixed in as their bits (`memcpy`
to integers; the 80-bit `long double` without its padding), never through
`printf`. 400 seeds, and 120 of the memory and loop shapes, also ran clean
under Clang's `-fsanitize=undefined,float-cast-overflow`, and the unit test repeats
that for 24 seeds when a host Clang exists.

| Section | What it exercises |
| --- | --- |
| aggregate | structures of 1-6 members of every scalar class (`char` to `long long`, `float`, `double`, `long double`, `__int128`, the three `_Complex` types, pointers), arrays and nested structures, plain, packed, `aligned (16)` and `aligned (32)`: passed and returned by value through `noinline` functions, assigned within arrays of structures, and read back by a variadic function (one `va_arg` of each kind: structures, `int`, `long long`, `double`, `__int128`, `long double`, `double _Complex`, `float _Complex`) that the caller forwards with a `va_list`, after a `va_copy` half the time |
| union | a 16-byte union written through `char`/`short`/`int`/`long long` members and read through others and as `float`/`double` only through `memcpy`; nested anonymous structures with arrays, arrays of structures assigned and swapped; a flexible array member in `malloc`ed storage and a copy of its header |
| bitfield | 2-9 bit-fields of every width of `signed char` to `unsigned long long`, `_Bool`, two enumerations (one with negative constants), unnamed zero-width separators, packed half the time: assignments that truncate, compound assignments and `++`/`--` where defined, reads through a cast to the declared type, and the whole object's bytes and size |
| initializer | GNU range designators `[a ... b]` that overlap one another and positional elements after them, structure designators that override earlier ones (braced lists first: C leaves an element's reset by a later list to interpretation), compound literals as lvalue arrays and in loops, packed and `_Alignas (8 to 64)` layouts with their `sizeof`, `_Alignof`, `offsetof` and the address's alignment |
| complex | `float`, `double` and `long double` `_Complex`: `+ - * /` by real, imaginary and complex divisors, `__builtin_conj`, `__real__`/`__imag__` as lvalues, comparisons, conversion to `_Bool`, `float _Complex` and the GNU `int _Complex`, through a `noinline` function and a structure; every step whose result, or any partial product or sum a formula forms, would round is dropped, and signed zeros are folded (the sign of a zero quotient depends on the formula) |
| wideint | `_BitInt(N)` signed (N 2-128) and unsigned (N 1-128), `__int128` and the standard integer types mixed in expressions three deep, with C23's promotion and conversion rules (a `_BitInt` is not promoted; a standard type outranks a `_BitInt` of its width), `wb`/`uwb` constants, casts, `?:`, compound assignment, and `_BitInt` bit-fields |
| decimal | `_Decimal32`, `_Decimal64`, `_Decimal128`: sums, differences and products the format holds exactly, quotients by 2-25 that terminate, comparisons, conversions to and from integers and between the formats, and each result's encoding bytes (GCC only) |
| vector | `vector_size` 8, 16 and 32 of every integer type, `float` and `double`: lane arithmetic, shifts by vectors, comparisons into mask vectors, scalar operands, lane reads and writes, `__builtin_shufflevector` (Clang identity) or `__builtin_shuffle` (GCC identity), `__builtin_convertvector`, and vectors through a `noinline` function |
| atomic | `_Atomic` `char`, `short`, `int`, `unsigned`, `long long`, `double`, `_Bool` and an 8-byte structure: compound assignment, `++`/`--`, `<stdatomic.h>` fetch operations, exchange, strong and weak compare-exchange (the weak one in a retry loop), loads and stores with explicit orders, `atomic_flag`, `__atomic_add_fetch` |
| setjmp | `setjmp` as a `switch` controlling expression and in `== 0`, `longjmp` from one to three calls deep with values including 0, `volatile` locals changed between the two and a non-volatile one that is not |
| goto_switch | a bytecode loop dispatched by computed `goto` through a static table of `&&label`, a table of `&&label - &&base` offsets or a local table; and a `switch` on `int`, `unsigned char`, `short`, `unsigned` or `long long` with dense, sparse (including `INT_MAX`, `-1000000`) and GNU range cases, fallthrough and a `default` anywhere or absent |
| recursion | non-tail recursion 100 to 20,000 deep, mutual tail recursion 10 to 100,000 deep marked `musttail` under `__clang__`, Ackermann's function, and a nested function that updates its parent's locals under GCC's identity (a static function given their addresses under Clang's) |
| misc | `_Generic` over 28 expressions (promotions, usual arithmetic conversions, array and function decay, qualifiers, large constants), statement expressions, VLAs of one and two dimensions in loops, `alloca` in loops, VLA parameters and `typedef`s |
| conversion | floating to integer with the integral part in range (including `-0.75` to unsigned and the edges of every width up to `unsigned __int128` and `_BitInt(128)`), integer to floating (exact and rounded), and floating to floating (narrowing to subnormals and widening) between `float`, `double`, `long double` and `__float128`; each from a volatile and from a constant |
| memory | structures taken apart and put together: member copies, `?:` of whole structures, arrays of structures updated in loops, members through pointers, `memcpy` and `memmove` within and between members, a structure inside another copied whole and in part (sections added for run C on) |
| loops | nested loops with invariants, early `break`/`continue`, strided and data-dependent bounds, `do`/`while`, a wrapping `unsigned char` counter and a downward counter (run C on) |

Each program also takes one option set, which every arm and reference
compiler gets: none (half the programs), `-fstack-protector-strong`,
`-fPIC`, `-fpie`, `-fno-optimize-sibling-calls`, `-fwrapv`, `-g`,
`-fwrapv -g` or `-g -fPIC`; and `-std=gnu23` when it uses `_BitInt`
(`-std=gnu2x` for GCC). bcc does not accept `-fno-strict-aliasing`
(`unexpected argument`), so that option is not in the set.

**Oracle.** The reference is bcc's interpreter without the optimizer,
under each identity that accepts the program (both, except that only the
GCC identity has decimal floating types); where it refuses a program by
name ("unsupported by the interpreter") or stops it as undefined, LLVM at
O0 (A0) becomes the reference and the refusal is counted. Against it, as
in the first round, arms I1, A0, A1, A2, A3, B0 and B1 must print the same
and exit with the same status; every tenth program adds `--llvm-opt=O1`,
`O3`, `Os`, `Oz` and `Og`, each with and without `--opt=bcc`; under the
Clang identity the WebAssembly back end (W0: `--target=wasm32-wasip1`, W1:
with `--opt=bcc`) runs under Node for programs without `setjmp`, decimal
types, `__float128`, deep recursion (Node's stack) or complex arithmetic
(below), compared with the reference unless the program reads a value
whose bits differ on wasm32 (`long`, the 80-bit `long double`), when the
two wasm arms compare with each other. The two identities' references
must agree with each other (the shapes are identity-neutral by
construction: shuffles, `musttail` and nested functions are behind
`#ifdef __clang__`), Clang 23 at `-O0` and `-O2` must agree with the Clang
identity, and GCC 13.3 (without `_BitInt`) and GCC 14.2 at `-O0` and
`-O2` with the GCC identity. Where every reference compiler that ran
agrees on an answer the interpreter does not give, that is a finding of
its own (`ref-vs-externals`).

## Findings

### Fixed: narrow `_BitInt` constants compared and divided as `int`

The integer constant arithmetic promotes an operand narrower than `int`
to `int`, and a bit-precise type is not promoted (C23 §6.3.1.1p2). That
was harmless for `+`, `-` and `*`, whose results are converted to the
type afterwards, but a comparison, division or remainder whose operands'
common type is a bit-precise type narrower than `int` folded on the
unconverted values:

```c
/* bcc (both identities, every arm): "1 0 156 0"; Clang 23 and GCC 14:
   "0 1 0 1", and bcc's own code for the same comparison on variables
   gives 0. -1 converts to 2^31 - 1 or 255 first. */
int printf (const char *, ...);
int main (void)
{
  printf ("%d %d %d %d\n", (unsigned _BitInt(31)) 5 >= (_BitInt(31)) -1,
          (unsigned _BitInt(8)) 5 < (_BitInt(8)) -1,
          (unsigned _BitInt(8)) 200 / (_BitInt(8)) -2,
          (unsigned _BitInt(8)) -1 == (_BitInt(8)) -1);
  return 0;
}
```

Seed 120377 (run L) found it: under the GCC identity only (the program
used decimal floating types), GCC 14 at `-O0` and `-O2` agreed with each
other and not with bcc, in `x2 ^= (x2 ^ (x0 ? x3 : ((unsigned
_BitInt(31)) 1026693086uwb >= (_BitInt(31)) (-15wb - 1))))`. Every bcc
arm printed the folded value, so only the reference compilers could see
it. The fold dates from `_BitInt` support (`a5d2f2d61`, 2026-10-28;
identified from history, not by building it). Fixed in `32badf731`:
where both operands are bit-precise and their common type is narrower
than `int`, expression typing and the integer constant evaluator convert
them to it and hold them at 32 bits with its signedness before folding.
Tests:
`semantic_analysis::tests::bit_int_types::narrow_operands_convert_to_their_common_type`
(static assertions under both identities on x86-64, Win64 and wasm32)
and a `fold` block in `tests/fixtures/programs/bit_int_objects.c`, which
`bit_int_object_bytes_match_each_compiler` compares with Clang and GCC on
every arm, in a static initializer and in code. With the fixed binary
seed 120377 matches GCC 14, and 600 further programs of the wideint and
conversion shapes (run X) agree with Clang 23, GCC 14 and GCC 13 on every
arm.

### Fixed: complex multiplication and division did not link for wasm32

Lowering calls compiler-rt's `__mulsc3`, `__muldc3`, `__multc3`,
`__divsc3`, `__divdc3` and `__divtc3` for complex `*` and `/`, as Clang
does, but the bundled WebAssembly runtime defined none of them, so every
such program failed to link:

```c
/* bcc --target=wasm32-wasip1 -o x.wasm: "error: undefined symbol:
   __muldc3"; x86-64 and the interpreter print 8.75 5. */
int printf (const char *, ...);
static volatile double x = 1.5, y = -2.0;
int main (void)
{
  double _Complex a = __builtin_complex (x, y), b = __builtin_complex (0.5, 4.0);
  double _Complex p = a * b;
  printf ("%g %g\n", __real__ p, __imag__ p);
  return 0;
}
```

The pilot runs hit it in every program with complex arithmetic and a wasm
arm (seeds 18, 21, 46 and 60 of the first pilot), and GCC's torture test
`complex-5.c` hit `__divsc3`. The runtime has lacked these since the back
end was added (`4e64d40da`, 2026-10-28; identified from history, not by
building it). Fixed in `13cff009e`: `compiler_rt.c` defines the six
routines as compiler-rt does (the textbook formulas, division scaled by a
power of two first, and the recovery of infinite and zero results when
both parts are NaN, C99 §G.5.1p4), using only arithmetic and the parts'
bits. Test: `backend::wasm::tests::runtime::complex_multiplication_and_division_follow_compiler_rt`,
which compiles exact, scaled and Annex G cases for all three types at
`-O0` and `-O2`, runs them under Node and compares with glibc and libgcc's
output. GCC 15.2's c-torture `execute` tests through the wasm back end
(`scripts/wasm/survey_torture.py`, 1,677 tests), `main` against the
binary with both wasm fixes: 1,479 to 1,480 passing under the Clang
identity and 1,546 to 1,547 under GCC's, the difference being
`complex-5.c` in both, and no other test changes its result. Because the sweep's binary is `main`'s, the
generator keeps complex arithmetic out of the wasm arms; a confirmation
run with the fixed binary put it back (below).

### Fixed: compare-exchange of a small atomic structure refused for wasm32

Lowering turns every compare-exchange of an atomic structure into
`compare_exchange_bytes`, and the WebAssembly back end refused that by
name, as "an object without a lock-free size", even for the 1-, 2-, 4- and
8-byte structures whose exchanges Clang inlines on wasm32 (it rounds an
`_Atomic` type up to those sizes and aligns it to its size, as bcc does):

```c
/* bcc --target=wasm32-wasip1: "error: the WebAssembly back end does not
   support an atomic compare-exchange of an object without a lock-free
   size"; Clang 23 emits `cmpxchg i64`, x86-64 and the interpreter print 1 5. */
#include <stdatomic.h>
int printf (const char *, ...);
struct AP { int a; short b; char c, d; };
int main (void)
{
  struct AP e = { 1, 2, 3, 4 }, n = { 5, 6, 7, 8 };
  _Atomic struct AP s = e;
  int r = atomic_compare_exchange_strong (&s, &e, n);
  printf ("%d %d\n", r, atomic_load (&s).a);
  return 0;
}
```

The sweep counted it as a refusal by name (513 programs of the atomic
shape with a wasm arm); comparing with Clang's code for the
same structure showed that Clang does not refuse it. It dates from the
back end (`4e64d40da`). Fixed in `faf42d72d`: on one thread, as for the
other atomic operations, the back end compares the object and the
expected buffer as an integer of that size and stores either the desired
bytes or the object's; other sizes, which Clang leaves to libatomic, stay
refused. Test:
`backend::wasm::tests::execution::atomic_structures_of_lock_free_sizes_compare_and_exchange`
(1-, 2-, 4- and 8-byte structures, strong and weak, success and failure,
the generic `__atomic_compare_exchange`, at both levels, and the 12-byte
refusal).

### Fixed later: the note on an over-wide bit-precise constant

On wasm32, where `BITINT_MAXWIDTH` is 128 as in Clang, a constant that
needs a wider `_BitInt` was refused, as Clang refuses it, but the note
named the wrong limit:

```text
$ printf 'int x = sizeof (170141183460469231731687303715884105728wb);\n' > w.c
$ bcc-rust --target=wasm32-wasip1 -std=c23 w.c --emit=ir
error: integer constant is too large
  ... does not fit in `unsigned long long`
  = note: the largest integer type, `unsigned long long`, has 64 bits
```

The relevant limit is `_BitInt(128)` (Clang: "integer literal is too
large to be represented in any signed integer type"). The same note came
with GCC's 65535-bit limit on x86-64. Fixed on `agent/small-fixes-7`: a
bit-precise constant over the limit has its own error kind,
`BitIntLiteralOverflow`, which names the widest `_BitInt` as GCC 14 does
("integer constant is too large for `_BitInt(128)`", with
`unsigned _BitInt` for `uwb`). Test:
`bit_int::tests::over_wide_bit_precise_constants_name_the_widest_bit_int`.
The generator's own `-(2^127)wb` met it (seed 13251), and now writes
`-(2^127 - 1)wb - 1`.

### Noted, not changed

- bcc did not accept `-fno-strict-aliasing` (`error: unexpected argument
  '-f' found`, from the argument parser), which GCC and Clang accept.
  Since accepted with no effect: bcc has no type-based alias analysis and
  writes no TBAA metadata (`middle-end.md`, "Command line").
- Under the GCC identity bcc refuses a braced initializer for an
  `_Atomic` structure (`_Atomic struct S s = { 1, 2 };`), which GCC 14
  accepts even with `-std=c11 -pedantic` and Clang refuses; it follows
  Clang under both identities, as `language-standards.md` documents for
  `_Atomic` vectors. The generator initializes from a structure value.

### GCC's, not bcc's

- **GCC 13.3 and 14.2 at `-O2` crash on `va_arg` of a 16-byte-aligned
  structure passed in general registers**: they load it with `movdqa`
  from the register save area, which is only 8-byte aligned (nine programs:
  seeds 22094, 40180, 81256, 81492, 100268, 100396, 100766, 122136 and
  102067, the last past run J's cut). bcc's arms, Clang and GCC at `-O0` agree.

  ```c
  /* gcc -O2: SIGSEGV in reader; gcc -O0, clang -O2, bcc: "1 2 5". */
  int printf (const char *, ...);
  struct __attribute__ ((aligned (16))) S1 { float m0; short m1[3]; int m2; };
  __attribute__ ((noinline)) static void reader (int n, __builtin_va_list ap)
  {
    struct S1 v = __builtin_va_arg (ap, struct S1);
    printf ("%d %d %d\n", n, v.m1[0], v.m2);
  }
  __attribute__ ((noinline)) static void var (int n, ...)
  {
    __builtin_va_list ap;
    __builtin_va_start (ap, n);
    reader (n, ap);
    __builtin_va_end (ap);
  }
  int main (void)
  {
    struct S1 s = { 1.5f, { 2, 3, 4 }, 5 };
    var (1, s);
    return 0;
  }
  ```

- **GCC 13.3 and 14.2 raise invalid for `x != x` on a quiet NaN under
  `-fsignaling-nans`**: they emit `ucomiss` and then a signaling
  `comiss` (and at `-O0` also for `x == x`), so `gcc -O0` raised invalid
  where bcc's B0 did not (round-1 shapes, seed 1983 of the regression
  run). IEEE 754 makes `==` and `!=` quiet; bcc emits `ucomiss` only, and
  the first round's binary did the same, so this is not a change in bcc.
- **GCC 14.2 at `-O2` miscompiles floating comparisons** in 11 of the
  5,000 round-1 programs re-run (seeds 403, 914, 1058, 1561, 1800, 1863,
  3249, 3860, 4343, 4461, 4996), the class the first round reduced; in
  each, GCC 14 at `-O0`, GCC 13 (where it ran) and every bcc arm agree.
- The sign of a zero part of a complex quotient differs between GCC's
  inline division at `-O2` (+0) and libgcc's `__divdc3` (-0) for
  `(-0 - 0i) / (-1 + 1i)` (seed 10356). C leaves the formula open, so
  this is no one's bug; the generator now folds signed zeros of complex
  results before mixing them.

### The generator's own

UBSan found left shifts of negative values in three places (a packed
member's fill, an `__int128` member's fill and a variadic `__int128`
argument); bcc's interpreter, which stops a program on undefined
behaviour, found a floating-to-integer conversion out of range (a
fraction of 7/4 added to the largest value) and a division by zero that
a compound assignment kept after the generator had rewritten its
divisor; a precedence slip (`i < m & 31`) made loops run to the step
limit; Clang refuses a braced initializer for an `_Atomic` structure; and
bcc refuses `-fno-strict-aliasing`. Each was fixed in the generator
before or during the runs, which is why the runs use several versions.
The confirmation run W put complex arithmetic back on the wasm arms with
the fixed binary: 400 programs, 363 of them on wasm, with no finding and
no refusal.

## Counts

| Run | Seeds (completed) | Generator | Programs |
| --- | --- | --- | --- |
| A | 1-3,000 | `64a1d44d0` (v1) | 3,000 |
| B | 10,001-13,300 | `e0975fa4d` (v3: memory and loop shapes) | 3,300 |
| C, D | 20,001-22,650, 30,001-32,700 | `482d194cd` (v4: signed zeros folded) | 5,350 |
| E-M | nine chunks from 40,001 to 132,200 | `4457ced7a` (v5: `_BitInt` constants within 128 bits) | 19,950 |
| round 1 | 1-5,000 of the first round's shapes | the first round's last version, unchanged | 5,000 |
| pilots | 1-30, 1-60, 100-399, 1,000-1,249, and 1-40 twice (memory and loops) | the versions before v1 and v3 | 720 |
| W | 90,001-90,400, complex, atomic and aggregate shapes | v5 with complex arithmetic on wasm, the fixed binary | 400 |
| X | 140,001-140,600, wideint and conversion shapes | v5, the fixed binary | 600 |

Several chunks stopped at their time limit; each counts only the seeds
before its last progress line (every 50 programs), all of which finished.
Version 1 still had three left shifts of negative values (below), which
every compiler here evaluates the same way.

Programs run per arm, runs A to M (31,600 programs):

| Arm | Clang identity (default) | GCC identity |
| --- | --- | --- |
| reference (`--interpret`) | 29,613 | 31,600 |
| I1, A0, A1, A2, A3, B0, B1 | 29,613 each | 31,600 each |
| `--llvm-opt=O1`, `O3`, `Os`, `Oz`, `Og`, each with and without `--opt=bcc` | 2,965 each | 3,160 each |
| W0, W1 (wasm32 under Node) | 13,656 each (8,473 compared with the reference, 5,183 with each other) | - |
| Clang 23.1.5 `-O0`, `-O2` | 29,613 each | - |
| GCC 13.3 `-O0`, `-O2` | - | 24,131 each |
| GCC 14.2 `-O0`, `-O2` | - | 31,600 each |

The Clang identity ran every program except the 1,987 with decimal
floating types, which Clang does not have; the two identities' references
were compared on those 29,613. GCC 13 lacks `_BitInt`, which 7,469
programs use. Programs per section (a program draws two to four):
aggregate 7,456, union 5,743, bitfield 5,687, initializer 5,702, complex
5,802, wideint 7,553, decimal 1,987, vector 5,690, atomic 4,067, setjmp
3,842, goto and switch 5,733, recursion 3,951, misc 5,746, conversion
5,584, memory 6,541, loops 6,572. Options: none 15,704, `-g` 4,767,
`-fwrapv` 4,735, `-fstack-protector-strong` 3,257, `-fPIC` 3,108, `-fpie`
1,588, `-fno-optimize-sibling-calls` 1,583.

The first round's shapes re-run on `main` (seeds 1-5,000 of its last
generator, all arms, GCC 13 and 14 and `--emit=ir --opt=bcc`): 5,000
programs under the GCC identity and 2,790 under the Clang identity in each
of the reference, I1, A0-A3, B0 and B1; GCC 13 2,755 and GCC 14 3,569 at
each level. Every bcc arm agreed with the reference, and no compiler
crashed. The differences were GCC 14's `-O2` miscompile (11 programs),
GCC's signaling `!=` (one, below) and one of the harness's (it compared
GCC's answers with the Clang identity's reference, which differs, as
Clang does, for `_Float16` excess precision; fixed in `482d194cd`).

### Refusals by kind

- The interpreter refused no program: no "unsupported by the
  interpreter" in any run.
- The WebAssembly back end refused one kind: "an atomic compare-exchange
  of an object without a lock-free size", in 513 programs (W0 and W1
  each), always the 8-byte atomic structure of the atomic shape; fixed
  (above). A program with `-fstack-protector-strong` is not run on wasm,
  where bcc refuses the option by name ("bcc guards stack frames only on
  Linux targets").

## What the generator still does not cover

- Threads: the atomics are single-threaded, so no memory-order or
  lock-free behaviour is observed.
- `setjmp` and nested functions do not reach the WebAssembly arms, which
  refuse them, nor do deep recursion (Node's stack) and decimal types.
- Values legitimately free to differ stay out: printed floating values,
  inexact complex results and signed zeros of complex parts, the
  `long double` and `long` of wasm32 against x86-64, out-of-range
  floating-to-integer conversions, exception flags, and the sign of a NaN.
- Bit-field reads go through a cast to the declared type, since GCC types
  a wide bit-field by its width; arithmetic on a wide signed bit-field
  itself is not exercised.
- `_BitInt` widths stop at 128, and decimal values stay exact (no
  rounding of inexact results, no quantum-changing operations beyond
  sums, products and terminating quotients).
- Designated initializers do not reset an element with a later braced
  list (an interpretation point between compilers), and compound literals
  are not taken at file scope.
- Win64, `-mavx`, `--opt-bisect-limit` and `--passes` lists (the first
  round's run P) are not part of this round; `-fno-strict-aliasing` is not
  accepted by bcc.
- The interpreter refused nothing, so its refusals were not exercised as
  a fallback beyond the pilots.

All scratch results are in `build/scratch.sweep2/` (`run-*/results.jsonl`
holds every program with a finding, skip or refusal, `run-*/s*/p.c` their
sources, `gen-v*.py` the generator versions, `tally.py` the counts and
`wasm-torture-*.json` the WebAssembly torture surveys).
