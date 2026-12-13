Research date: 2026-12-13.

A generated differential sweep of bcc's optimizer and optimized code
generation under `--compiler-identity=gcc`, weighted towards the features
merged in the two days before: signaling floating comparisons (#507, #509,
#511), `hardbool` (#504), C23 fixed-underlying enums (#505), `_FloatN`
builtin folding (#506), sibling calls (#513), object sizes with subobject
hints (#512), stack protectors (#511) and C2y selection headers and named
loops (#502, #506). The surveys before it ran fixed corpora; this one
generates programs that mix those features with the optimizer on.

The compiler is the **dev-profile** binary of `main` at `1b84b93fc` with
PR #514's `gvn.rs` change applied locally (see "Known panic"), and later
the same with this branch's fix. Host: Linux 6.8.0 x86-64, glibc 2.43, 4
CPUs shared with other agents' builds; host `gcc` 13.3.0 and GCC 14.2's
`cc1` (assembled and linked by the host `gcc`) are the cross-compiler
references.

**One bcc bug found and fixed** (comparison macros on `_Float16` under the
GCC identity, a lowering and constant-folding bug, not an optimizer one),
**one known optimizer panic** seen again (#514), and **no disagreement
between bcc's arms** in any of the programs below. The remaining
differences are GCC's.

## The generator

`scripts/gcc_identity_differential.py` (unit test
`scripts/test_gcc_identity_differential.py`) writes one deterministic C
program per seed, free of undefined behaviour, that folds what it computes
into a checksum, prints it and returns it modulo 97. Each program takes two
to five sections, weighted:

| Section | What it exercises |
| --- | --- |
| floating comparisons | all six relations, their negations and commuted forms, `isless` and its siblings, `x OP x`, two or three comparisons of one operand pair joined by `&&`/`\|\|`, the same comparison in two statements and then negated, inlined `lt`/`ge`/`ne` helpers, `?:` minimum and maximum selects, results kept in `_Bool` variables, nested branches with dominated comparisons of the same operands, loop conditions, comparisons inside a loop that may not run, and `switch` on a sum of comparisons; operands are parameters, constants (zero, negative zero, the largest finite value, the smallest subnormal, infinities, NaNs), converted integers and one level of `+`, `-`, `*`; in `float`, `double`, `long double`, `_Float16` and `__float128` |
| `_Bool`, `hardbool`, fixed enums | `hardbool (0x5a, 0xa5)` and `enum : unsigned char` / `enum : int` values through arithmetic, bit-fields (`_Bool : 1`, `unsigned : 5`, `int : 7`, `enum E : 8`), `switch`, comparisons, out-of-range conversions to the fixed enum, and `hardbool` reads and writes through pointers |
| `_FloatN` | `_Float32`, `_Float64`, `_Float32x`, `_Float64x` constants, `fabs`, `copysign`, `inf`, `nan`, `huge_val`, `signbit`, `isnan`/`isinf`/`isfinite`/`isnormal`, `isgreater`, and the correctly rounded `fmax`, `fmin`, `fdim`, `sqrt`, `floor`, `ceil`, `trunc`, `round` with constant and variable arguments (folded or called from libm) |
| tail calls | chains of two to four callers that each `return` the next call, with 1 to 8 parameters of `long`, `int`, `double`, `float`, a 16-byte and a 40-byte structure by value, return types of every integer width and `_Bool` (so the extensions differ), calls through a volatile function pointer, after an escaping local, after a variable length array, as an argument of a variadic call, on one branch only, and tail-recursive and variadic leaves |
| object sizes | `__builtin_object_size` and `__builtin_dynamic_object_size` of types 0-3, directly and through `always_inline` wrappers, of a local array, structure members (`a[10]`, a non-trailing `c[6]`), the whole structure, `malloc (n)`, a global, and a `?:` of two pointers, beside writes and reads through the pointer |
| C2y | `if (int k = ..., v[k]; ...)` and `switch (int q = ..., w[q + 1]; q)` with variable length arrays in the header, `if` declarations, and named `break`/`continue` out of nested `for` and `while` loops |
| integers | overflow-free unsigned arithmetic, masked shifts, rotates, `popcount`/`clz`/`ctz`/`bswap`, nibble masks, clamps, signed division by powers of two and by `(x & 0xff) \| 1`, range checks, short loops with data-dependent bounds and `switch` with fallthrough |

Each program also picks a floating mode (default; `-fno-trapping-math`;
`-ffinite-math-only`, where it uses no NaN or infinity and scales operands
so nothing overflows; `#pragma STDC FENV_ACCESS ON`; `-ftrapping-math`;
`-fsignaling-nans`), and independently `-fstack-protector-strong` or
`-all`, `-foptimize-sibling-calls` or `-fno-optimize-sibling-calls`, and
`-fPIC`. `--print SEED` prints a program.

**Oracle.** bcc's interpreter without the optimizer is the reference. For
each identity that accepts the program (GCC's always; Clang's unless it
uses `hardbool` or `_FloatN`), arms I1 (`--interpret --opt=bcc`), A0, A1,
A2, A3, B0 and B1 (`middle-end.md`, "Command line") must print the same and
exit with the same status. Under the GCC identity, `gcc -O0` and `-O2` (13.3
for programs without `hardbool` or C2y, 14.2 for those without C2y) must
agree on the checksum. Any panic, internal error, verifier failure or LLVM
abort is a finding, and `--emit-ir` checks that `--emit=ir --opt=bcc`
succeeds. Three results are compared only where the contract fixes them:

- object sizes: the checksum takes only whether each type 0 or 1 answer
  is at least the bytes left (or unknown). The exact answers go to an
  `objsize` line that only bcc's arms compare, with a count of type 2 and
  3 answers above the bytes left, which must be zero for bcc. GCC's are not
  checked (below);
- raised exceptions: in a module whose floating environment is observable
  (`FENV_ACCESS`, `-ftrapping-math`, `-fsignaling-nans`), each compiled arm
  reads MXCSR and the x87 status word under `-DSWEEP_FLAGS` and prints
  whether invalid was raised; all compiled bcc arms of an identity must
  agree, and the GCC identity's B0 must agree with `gcc -O0` where no NaN
  constant lets GCC fold a condition (below). The interpreter keeps no
  flags;
- `--passes=LIST` adds an interpreter arm with an explicit pass list.

## Counts

| Run | Seeds | Generator | Arms | Programs |
| --- | --- | --- | --- | --- |
| A | 1-10,000 | first version (`1749d69c0`) | all, both identities, GCC 13 and 14, `--emit-ir` | 10,000 |
| B | 100,001-102,472 | `839511924` | the same | 2,472 |
| C | 200,001-203,042 | `839511924` | the same | 3,042 |
| D | 400,001-403,000 | last version (`c4f86ba61`) | the same, and raised flags | 3,000 |
| pilots | 1-400 and 50,001-90,300 (six runs) | each version in turn | all; GCC 13 and 14 but in one | 1,900 |
| P | 40,001-44,000 | first version | I1 and 11 pass lists, both identities | 4,000 |
| IR | 30,001-31,000, 310,001-310,500 | first and last version | `--emit=ir --opt=bcc`, saved | 1,500 |
| `main` | 1-1,000 | last version | I1 on unpatched `main` (see "Known panic") | 1,000 |

Runs B and C were stopped early for lack of time; every seed below the
first unfinished one completed.

Programs run per arm, A to D and the pilots: **20,414** under the GCC
identity in each of the reference, I1, A0, A1, A2, A3, B0 and B1 (and
`--emit=ir --opt=bcc` in A to D); **11,216** under the Clang identity in
each; **11,291** through GCC 13.3 at `-O0` and at `-O2`; **14,447**
through GCC 14.2 at `-O0` and at `-O2`. Of the programs of run D and the
two pilots that check raised flags, 895 have an observable floating
environment (475 of them under both identities), and about 190 of those
also compare with GCC 13 `-O0`. Run P adds 4,000 programs in 12
interpreter arms under the GCC identity and 2,221 under the Clang identity.

The pass lists of run P were `gvn`, `combine`, `simplify-cfg`, `licm`,
`known-bits`, `sccp,dce`, `inline,combine,gvn`,
`inline,simplify-cfg,known-bits`, `combine,simplify-cfg`, `gvn,licm` and
`sroa,promote,gvn,combine`.

**Every bcc arm agreed with the reference in every program**, under both
identities, with no panic, internal error, verifier failure or LLVM abort,
no failed `--emit=ir --opt=bcc`, no unsound object size, no disagreement on
an exact object size and no disagreement on a raised flag. Findings
against GCC are below.

The saved IR of 2,286 programs (both identities) was parsed back, verified
and printed by a local test over `ir::parser::parse_module` and the
pre-ABI verifier; each parsed, verified clean and printed back to the same
text. The repository has no command-line route into the IR parser, so the
test is not part of this change.

## Findings

### Fixed: GCC's comparison macros on `_Float16` excess (seed 50106)

Under the GCC identity bcc evaluates a `_Float16` or `__bf16` operation in
`float` and keeps the excess until a cast, assignment or call rounds it,
as GCC does, and `<` compares the excess. `__builtin_isless` and its
siblings rounded their operands first, at run time (the builtin's operands
were settled in `lowering/builtins.rs`) and when folding constants
(`semantic_analysis/builtins/floating.rs`):

```c
/* --compiler-identity=gcc --interpret: "0 1 0 0"; gcc 13.3 and 14.2 at
   -O0 and -O2: "0 0 1 0" (z <= x and islessequal (z, x) agree). */
int printf (const char *, ...);
static volatile _Float16 va = 0x1p-24f16;
int main (void)
{
  _Float16 a = va, z = -0.0f16;
  printf ("%d %d %d %d\n", z <= a * -0x1p-17f16, __builtin_islessequal (z, a * -0x1p-17f16),
          __builtin_isless (a * -0x1p-17f16, z), __builtin_isunordered (a * 0x1p-17f16, z));
  return 0;
}
```

All of bcc's arms agreed, so only the comparison with GCC showed it. The
macros date from `cad187d10` (2026-10-30), after the `_Float16` excess
(`5ce017cde`, 2026-10-27); identified from history, not by building the
commits. Fixed in `181c0cce2`: the macros keep their operands' excess under
GCC's rule and compare as the relational operators do, and the constant
fold reads `half_operand` as `<` does. The Clang identity, which compares
rounded values as Clang 23 does, is unchanged. Tests:
`lowering::tests::half::comparison_macros_read_the_excess_for_gcc` and a
`macros` line in `tests/fixtures/programs/half_precision.c`, which the
integration test compares with GCC and the bundled Clang.

### Known: `gvn` panics on a folded signaling `fcmp` (#514)

The first generated program already panicked in `gvn` under the GCC
identity with `--opt=bcc` ("only a binary instruction has flags a pass may
change", `Draft::set_flags` from `gvn::number_block`), the panic PR #514
fixes. That PR is not on `main`, so nothing was cherry-picked into this
branch; the sweep binaries apply its `gvn.rs` change locally so that the
panic does not hide other results. On `main` itself, 44 of the first 1,000
programs (GCC identity, arm I1) hit exactly this signature and no other.

### GCC's, not bcc's

- **GCC 14.2 `-O2` miscompiles** `long double` comparisons with a NaN in
  a `switch` (and similar shapes); 29 programs, in each of which GCC 14
  `-O0`, GCC 13.3 `-O0` and `-O2` and every bcc arm agree. Reduced:

  ```c
  /* gcc-14 -O2: wrong checksum; gcc 13.3 -O2, gcc-14 -O0, bcc: right.
     fp1 (-2.25, NaN, -inf) is 20 and fp1 (inf, 1.5, -2.25) 97. */
  static inline unsigned fp1 (long double a, long double b, long double c, int n)
  {
    unsigned r = 0;
    for (int i = 0; i < n; i++) {
    }
    if (((!(c <= b) || (b < c)) && (c != b))) r += 20; else r ^= 97;
    switch ((((__builtin_islessequal (c, b)) || (c >= b)) || (c != b))
            + 2 * (((c != b) && !(c >= b)) && !(__builtin_islessequal (c, b)))) {
    case 0: r += 34; break;
    }
    return r;
  }
  ```

- **GCC's fewest-bytes object sizes are not lower bounds.** GCC 13.3 and
  14.2 at `-O2` answer `__builtin_dynamic_object_size (p, 3)` with 22 for
  `p = i & 1 ? s.c : s.a + 2` (8 bytes left in `s.a`, and its own type 1
  answer is 8), and type 3 of `&s.c[i % 6]` with the bytes left in the
  whole structure. bcc's answers were within bounds in every program, and
  its arms agreed on every exact answer; GCC's type 2 and 3 answers are
  therefore not compared. GCC's answer for a trailing member can also
  include the structure's tail padding, so the generated structure ends
  in a `short`.
- **GCC `-O0` folds a condition a NaN constant decides** and drops its
  signaling comparison even under `-ftrapping-math`:
  `((__builtin_nanl ("") >= b) || 0) && !(__builtin_nanl ("") != b)` is 0
  without an `fcomip`, so nothing is raised; bcc keeps the comparison in a
  module whose floating environment is observable, as `middle-end.md`
  ("The floating environment") says it does. Programs with NaN constants
  in function bodies are excluded from the raised-flags comparison with
  GCC. With NaNs from volatile objects only, B0 under the GCC identity
  raised invalid exactly when `gcc -O0` did.

Two early differences were the generator's own and are fixed in it: under
`-ffinite-math-only` a scaled product still overflowed to infinity (`c *
(c) * 0x1p-600` associates to the left), a program the option makes
undefined, whose result only arm A1 changed; and GCC's answer for a
trailing array member can include the structure's tail padding.

### Left

- bcc's Clang identity leaves `__FLT_EVAL_METHOD__` unexpanded (an error,
  "identifier has no visible declaration"); Clang 23 expands it to 0,
  though `clang -dM -E` does not list it, and the GCC identity defines it.
  Seen while reducing; a preprocessor matter outside this sweep.
  Since fixed: the Clang identities define it as Clang's built-in, 0.

## What the generator does not cover

- Exception flags outside an observable floating environment, where they
  legitimately differ between optimization levels; and the interpreter,
  which keeps none.
- Values that differ legitimately between compilers: printed floating
  values (NaN signs, x87 against SSE), floating-to-integer conversions,
  GCC's object-size answers beyond soundness, results under
  `-ffast-math`.
- Aggregates beyond two fixed structures: no unions, no flexible array
  members, no nested records, no `sroa` stress with partial copies; no
  atomics, `volatile` beyond the inputs, `setjmp`, computed `goto`,
  nested functions, vectors, complex values, `_BitInt` or decimal floats.
- `musttail` (Clang identity only), Win64 and the WebAssembly back end,
  `-O1`/`-O3`/`-Os` pipelines, and `--opt-bisect-limit`.
- Recursion is limited to one tail-recursive helper of depth at most 15;
  loops run at most a few dozen iterations, so `licm` sees few nested
  loops.
- C2y `_Countof`, `case` ranges and `_Generic` on types; hardbool
  bit-fields; `enum` bit-fields wider than eight bits.

All scratch results are in `build/scratch.sweep/` (`run-*/results.jsonl`
holds every program with a finding, and `red/` the reduced cases).
