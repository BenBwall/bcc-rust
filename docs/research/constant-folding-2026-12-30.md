# Constant folding where C asks for a constant, against Clang 23 and GCC 14 (2026-12-30)

What each compiler makes of an expression that is no integer constant
expression where C asks for a constant, chiefly reads of `const` objects,
and what bcc's identities make of it before and after the branch
`agent/clang-constant-folding` (from `main` at `6c37f7d9b`). C99 §6.6
paragraph 10 (p. 96; PDF p. 108) lets an implementation accept other forms
of constant expressions; both compilers use it, differently.

The bar for the Clang identities (and clang-cl): accept exactly what Clang
23 accepts in each context, with its diagnostics and its folded value; for
the GCC identity, change only toward GCC 14. Reference compilers: Clang
23.1.5 at `target/llvm`, GCC 14.2 (`-fsyntax-only` and `-S`, `LC_ALL=C`).

## Method

`scripts/clang_constant_table.py` writes one fixture per context under
`tests/fixtures/semantic/constant-folding/` (29 contexts: enumerators at file
and block scope, `case` values and ranges, bit-field widths at both scopes,
`_Static_assert` at both scopes, array designators at both scopes, the
bounds of file-scope, member, `typedef`, pointed-to, `extern`, `static`,
block-scope, block-scope member, initialized block-scope and compound
literal arrays, static initializers at both scopes, automatic and list
initializers, `__builtin_choose_expr`, `aligned`, `_Alignas` and
`vector_size`), one row per expression class the context takes (1,270 rows of
46 classes: literals; `const` objects
of each integer type, read whole, negated, multiplied, cast and compared;
members, elements, reads through a `const` pointer, compound literals,
string elements, floating objects and comparisons, `volatile`, weak,
`extern` and tentative objects, parameters, addresses converted to integers
and their differences, `sizeof` of a variable length array, `?:`, comma and
`__builtin_constant_p` shapes). Each file compiles under `-std=gnu17`,
`gnu17 -pedantic`, `c99 -pedantic`, `c11`, `c23` and `c23 -pedantic`; the
script records each row's verdict for Clang and GCC, Clang's
`-Wgnu-folding-constant` reports by line, and the data Clang emits for each
accepted row (`sizeof` the array, the enumerator, the case value, the
initialized object's bytes, from its LLVM IR). `constant-folding.expected`
holds the 7,971 lines; `--check` compares a fresh Clang run with it in CI.
The integration test `constant_folding_matrix` holds the Clang identity to
every row (verdict, warning lines, emitted data) and the GCC identity to
the rows not marked `gcc-differs`.

Beyond the table, a gate compared head, `main` and Clang on:

- the B table: one file per builtin form and argument kind (`const` scalar,
  member, element, pointer read, compound literal, literal, enumerator...),
  each value placed in constant and non-constant contexts, 1,311 files and
  113,833 lines under GNU17 and C23, for x86-64 Linux (default, `-Wall
  -Wextra`, `-pedantic`) and wasm32 (default, `-Wall -Wextra`);
- the random constant-evaluation corpora of the earlier reviews and three
  new seeds (18 corpora, 336,928 lines, x86-64, Windows and wasm32, three
  option sets: 558 compilations per compiler);

by line: an error verdict new or gone, a warning new or lost against
`main`, keyed by (line, group, column).

## Clang 23's rules, as measured

- **What its evaluator reads.** A non-`volatile` `const` object with a
  constant initializer, of any type and storage duration, its members and
  elements; a read through a `const` pointer to such an object (`*p`,
  `p[i]`); a `const` compound literal, and any compound literal inside a
  function; string literal elements; floating arithmetic and comparisons; a
  conversion of a floating `const` to an integer. It reads no weak object,
  no `extern` or tentative definition without an initializer, no parameter,
  no address converted to an integer (`(long)&g != 0` is refused), and no
  `sizeof` of a variable length array.
- **Undefined operations.** The evaluator notes an overflow, a shift count
  out of range or a minimum over -1 and goes on with the wrapped value (a
  clamped count, the minimum, 0) (`HandleOverflow`). An enumerator, a `case`
  value or a static initializer then folds; an array bound refuses the fold
  and stays variable length. A negative fold also leaves a bound variable
  length (`int a[k]`, `k` reading -1, is an error at file scope, not a
  negative size).
- **Integer constant contexts** (enumerator, `case` value and range,
  bit-field width, `_Static_assert`, designator index) fold silently;
  `-pedantic` reports "expression is not an integer constant expression;
  folding it to a constant is a GNU extension [-Wgnu-folding-constant]" at
  the first read its evaluation notes (an object of a non-integer type, a
  member or an element; a cast, `&`, `sizeof` and `__builtin_constant_p`
  note none), else at the expression's start.
- **Array bounds.** A file-scope, member, `typedef`, pointed-to, `extern` or
  `static` array, an initialized block-scope array and a compound literal
  fold with a default warning "variable length array folded to constant
  array as an extension [-Wgnu-folding-constant]" at the declarator's name
  (a compound literal's `(`). Any other block-scope array, and a type name
  (`sizeof(int[n])`), is variable length.
- **Builtin calls.** `CheckEvalInICE` counts a builtin call as an integer
  constant expression when its evaluation succeeds, notes included
  (`__builtin_abs(k)`, `__builtin_object_size(&a[k], 0)`): no variable length
  array, but a warning at the noted read (the array warning for a bound,
  the pedantic one elsewhere; none for a `case` value). Inside a function's
  code Clang sizes `&a[i]` for `__builtin_object_size` when `i` reads a
  `const` scalar, member or compound literal, but not through a pointer, and
  its control-flow graph folds no condition on such a size.
- **Static initializers** fold silently, under `-pedantic` too.
- **Only integer constant expressions:** `__builtin_choose_expr`'s
  condition, `aligned`, `_Alignas`, `vector_size`.
- **Conversions.** `-Wconstant-conversion` and the bit-field truncation
  check ask the same evaluator (`EvaluateAsInt`) wherever code may run, so a
  `const` member or element converted to a narrower type warns, at the
  member's name or the subscript's array (`getExprLoc`); nothing warns in an
  array bound, an enumerator or a `case` label (`DiagRuntimeBehavior` in a
  `ConstantEvaluated` context). A `case` value's overflow check truncates to
  the controlling type and extends back by its signedness, comparing bits
  (`checkCaseValue`).
- **Object size.** An object whose size in bytes needs more bits than
  `size_t` has, at most 61, is "too large" (`getMaxSizeBits`).

## GCC 14, as measured

GCC folds no read of an object in an integer constant expression or an
array bound under any mode (a file-scope array is "variably modified", a
block-scope one variable length), with quirks: comparisons of `const`
objects (`n == 4`, `fl < 2.0`) and `__builtin_object_size` fold in
`_Static_assert` and designators. In static initializers it folds `const`
reads in every mode, but not through a pointer, a compound literal's array
or a comma; `(int){4}` draws "initializer element is not constant
[-Wpedantic]" under `-pedantic`. Its object limit is `PTRDIFF_MAX` bytes.

## Results

### The table

| Clang identity | cells (1,270 rows × 6 modes) | refused, Clang folds | folded, Clang refuses | folding warnings differ | emitted data differs |
| --- | ---: | ---: | ---: | ---: | ---: |
| `main` | 7,620 | 2,922 | 118 | 289 | — |
| head | 7,620 | 0 | 0 | 0 | 0 |

The emitted data is compared for every row Clang accepts under GNU17.

The GCC identity keeps `main`'s verdicts: of the 982 cells, 498 are `const`
reads GCC refuses in integer constant expressions and bounds under GNU17,
which bcc folds, and 424 are static initializers under the ISO modes, which
GCC folds and bcc refuses. Taking GCC's verdicts needs a fold that tracks
object reads through typing; it is follow-up work, and the table records
GCC's verdicts for it.

### The gate (head against `main`, by line)

| corpus | error verdicts new | error verdicts gone | errors fixed toward Clang | warnings new | warnings lost |
| --- | ---: | ---: | ---: | ---: | ---: |
| B table | 0 | 0 | 34,271 | 131 | 30 |
| random corpora | 0 | 0 | 705 | 0 | 0 |

The 131 new warnings are `-Wpedantic` "'zero-length array' is a GNU
extension" on bounds `main` refused that now fold to 0, where Clang says
"zero size arrays are an extension [-Wzero-length-array]" at the same
column: bcc's wording for that extension, which `main` gives for `int
a[1-1]` too. The 30 lost ones are `-Wgnu-folding-constant` reports `main`
gave, at a wrong column, on lines `__builtin_strcmp` of literals makes an
error under both: bcc evaluates no `strcmp`, which Clang counts an integer
constant expression (`enum { E = __builtin_strcmp("a", "b") }`), a gap from
before this branch.

### Real code

2,757 units (musl, zlib-ng, libsodium, mbedtls, redis, zstd, libuv,
libdeflate, BLAKE3, xxHash and the GCC torture tests), `-fsyntax-only`:

| identity, options | exit codes changed | toward the reference |
| --- | ---: | ---: |
| Clang, default | 1 | 1 |
| Clang, `-Wall -Wextra` | 1 | 1 |
| GCC, default | 0 | — |

The one is `torture/991014-1.c`, whose arrays of 2^62 elements Clang
refuses ("array is too large"), as head now does.

### Code generation

The 1,677 GCC torture execute programs, compiled by head and
`main` under both identities to LLVM IR at `-O0` and `-O2` and to native
assembly at `-O0` and `-O2` (`-w`): 13,412 of 13,416 cells are
byte-identical. The other four are `991014-1.c` under the Clang identity,
refused as above. No program `main` accepted changes its code otherwise.

By design, beyond that corpus: a block-scope array whose bound reads a
`const` object (`const int n = 4; int a[n];`) is variable length under the
Clang identities, as in Clang, where `main` folded it to a constant array;
its code allocates the array at run time, and a jump past it is refused.
A weak `const` object is no longer folded in a condition under the Clang
identities, since Clang's evaluator reads no weak object.

### Fuzzing and cost

`fuzz5.py` (the constant-evaluation fuzzer of the earlier reviews:
builtin folding with `const` objects, `__builtin_constant_p` chains, object
sizes, overflow builtins, deep nesting) over three new seeds, 300 files,
each under both identities, GNU17 and C23, three option sets and three
targets, with the debug build: 10,800 runs, no panic, no internal error, no
exit code above 1, no timeout. No run of the gate (B table, random corpora,
real code, debug build) panicked either.

Instructions (cachegrind, `--cache-sim=no`) of the Clang identity's
`-fsyntax-only` on ten real-code units (redis `server.c` and `module.c`,
mbedtls `ssl_tls.c` and `ecp_curves.c`, zstd `zstd_compress.c`, and one unit
each of musl, libsodium, zlib-ng, libdeflate and xxHash), head against
`main`, built alike (static, fat LTO, a 1 GiB compilation stack):

| options | change | bar |
| --- | ---: | ---: |
| `-w` | -0.196% | +0.2% |
| default | +0.201% | +1% |
| `-Wall -Wextra` | +0.207% | — |

The cost under the default groups is the constant conversion checks asking
Clang's fold of each narrowed operand typing found no constant for; under
`-w` none is asked, which `main` asked for less.

## Follow-ups

- The GCC identity's verdicts (982 table cells), above.
- `__builtin_strcmp` and its kin of literals as integer constant
  expressions under the Clang identities.
- Clang's "zero size arrays are an extension [-Wzero-length-array]"
  wording for a zero bound.
