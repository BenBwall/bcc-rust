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
identity imitates), each at `-O0` and `-O2`, and Node 26's WASI for the
WebAssembly back end.

RESULTS_SUMMARY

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
`printf`. 400 seeds of the final generator also ran clean under Clang's
`-fsanitize=undefined,float-cast-overflow`, and the unit test repeats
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
output. The wasm torture survey of the fixed binary passes `complex-5.c`
and changes nothing else. Because the sweep's binary is `main`'s, the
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

The sweep counted it as a refusal by name (REFUSALS_ATOMIC programs of
the atomic shape with a wasm arm); comparing with Clang's code for the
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

### Left: the note on an over-wide bit-precise constant

On wasm32, where `BITINT_MAXWIDTH` is 128 as in Clang, a constant that
needs a wider `_BitInt` is refused, as Clang refuses it, but the note
names the wrong limit:

```text
$ printf 'int x = sizeof (170141183460469231731687303715884105728wb);\n' > w.c
$ bcc-rust --target=wasm32-wasip1 -std=c23 w.c --emit=ir
error: integer constant is too large
  ... does not fit in `unsigned long long`
  = note: the largest integer type, `unsigned long long`, has 64 bits
```

The relevant limit is `_BitInt(128)` (Clang: "integer literal is too
large to be represented in any signed integer type").
`token_conversion.rs` falls back to `IntegerLiteralOverflow` when
`wide_bit_int` declines; a separate message for bit-precise constants
would need its own error kind. Diagnostic wording only; left. The
generator's own `-(2^127)wb` met it (seed 13251), and now writes
`-(2^127 - 1)wb - 1`.

### Noted, not changed

- bcc does not accept `-fno-strict-aliasing` (`error: unexpected argument
  '-f' found`, from the argument parser), which GCC and Clang accept;
  the option set leaves it out. Whether bcc should accept it, ignore it or
  turn off an aliasing analysis is a design question, not a sweep result.
- Under the GCC identity bcc refuses a braced initializer for an
  `_Atomic` structure (`_Atomic struct S s = { 1, 2 };`), which GCC 14
  accepts even with `-std=c11 -pedantic` and Clang refuses; it follows
  Clang under both identities, as `language-standards.md` documents for
  `_Atomic` vectors. The generator initializes from a structure value.

### GCC's, not bcc's

- **GCC 13.3 and 14.2 at `-O2` crash on `va_arg` of a 16-byte-aligned
  structure passed in general registers**: they load it with `movdqa`
  from the register save area, which is only 8-byte aligned (seeds 22094
  and 40180; GCC_VAARG_MORE). bcc's arms, Clang and GCC at `-O0` agree.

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

RESULTS_DETAIL
