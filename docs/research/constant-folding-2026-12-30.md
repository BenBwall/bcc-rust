# Constant folding where C asks for a constant, against Clang 23 and GCC 14 (2026-12-30)

What each compiler makes of an expression that is no integer constant
expression where C asks for a constant, chiefly reads of `const` objects,
and what bcc's identities make of it before and after the branch
`agent/clang-constant-folding` (from `main` at `6c37f7d9b`). C99 §6.6
paragraph 10 (p. 96; PDF p. 108) lets an implementation accept other forms
of constant expressions; both compilers use it, differently.

The bar for the Clang identities (and clang-cl): accept what Clang 23
accepts in each context, with its diagnostics and its folded value, on
every measured row (the open items below list what is known to remain);
for the GCC identity, change only toward GCC 14. Reference compilers: Clang
23.1.5 at `target/llvm`, GCC 14.2 (`-fsyntax-only` and `-S`, `LC_ALL=C`).

## Method

`scripts/clang_constant_table.py` writes one fixture per context under
`tests/fixtures/semantic/constant-folding/` (35 contexts: enumerators at file
and block scope, `case` values and ranges, bit-field widths at both scopes,
`_Static_assert` at both scopes, array designators at both scopes, the
bounds of file-scope, member, `typedef`, pointed-to, `extern`, `static`,
block-scope, block-scope member, initialized block-scope and compound
literal arrays, static initializers at both scopes, automatic and list
initializers, initialized block-scope pointers to an array, pointers to
one, arrays of pointers to one, arrays of pointers whose own bound reads,
typedefs of a pointer to one and function pointers taking one,
`__builtin_choose_expr`, `aligned`, `_Alignas` and `vector_size`), one row
per expression class the context takes (2,211 rows of 65 classes in 35
contexts: literals; `const` objects of each integer type, read whole, negated, multiplied, cast and compared;
members, elements, reads through a `const` pointer, compound literals,
string elements, floating objects and comparisons, `volatile`, weak,
`extern` and tentative objects, parameters, addresses converted to integers
and their differences, `sizeof` of a variable length array, `?:`, comma and
`__builtin_constant_p` shapes, and reads through a `const` pointer at each
boundary of the subobject it designates: the member itself and its
neighbour, a matrix row's last and previous element and the next row, an
array's last element and one past it, a structure's padding and a union's
member; a structure with a flexible array member, atomic objects, and
unions read through the active member and an inactive one of another
type). Each file compiles under `-std=gnu17`,
`gnu17 -pedantic`, `c99 -pedantic`, `c11`, `c23` and `c23 -pedantic`; the
script records each row's verdict for Clang and GCC, Clang's
`-Wgnu-folding-constant` reports by line, and the data Clang emits for each
accepted row (`sizeof` the array, the enumerator, the case value, the
initialized object's bytes, from its LLVM IR). `constant-folding.expected`
holds the 11,782 lines; `--check` compares a fresh Clang run with it in CI
and keeps the committed GCC verdicts (`--gcc` re-measures them).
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
  elements, and a union's active member only; a read through a `const`
  pointer to such an object (`*p`, `p[i]`), within the subobject the
  pointer designates (the elements of the array `&a[i]` points into, or the
  one member or object `&x` points to: `p[-1]` from `&t.b`, a step into the
  next row of a matrix, one past an array's end and a structure's padding
  are refused), and only when a static pointer's initializer is an address
  constant; a `const` compound literal, and any compound literal inside a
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
  note none, nor an element or member of a compound literal; `strlen`'s
  argument other than a literal is noted at its start; a comparison of real
  floating values evaluates its right operand first), else at the
  expression's start.
- **Array bounds.** A file-scope, member, `typedef`, pointed-to, `extern` or
  `static` array, an initialized block-scope array and a compound literal
  fold with a default warning "variable length array folded to constant
  array as an extension [-Wgnu-folding-constant]" at the declarator's name
  (a compound literal's `(`). Of an initialized block-scope declaration only
  the object's own array derivations fold, those no pointer or function
  derivation separates from its name: `int (*a[n])[n] = { 0 };` folds the
  outer bound alone, and an initialized pointer to an array (`int (*p)[n] =
  0;`), a pointer to one, an array of pointers to one and a typedef of one
  stay variable length, without a warning. Any other block-scope array, and
  a type name (`sizeof(int[n])`), is variable length.
- **Builtin calls.** `CheckEvalInICE` counts a builtin call as an integer
  constant expression when its evaluation succeeds, notes included
  (`__builtin_abs(k)`, `__builtin_object_size(&a[k], 0)`): no variable length
  array, but a warning at the noted read (the array warning for a bound,
  the pedantic one elsewhere; none for a `case` value). Inside a function's
  code Clang's warnings evaluate `__builtin_object_size(&a[i], 0)` to the
  bytes left when `i` reads a `const` scalar, member or compound literal,
  but not through a pointer, and its control-flow graph folds no condition
  on such a size. Clang's generated code also sizes an index read through a
  `const` pointer (`&a[*p]`), where bcc's, as `main`'s, answers -1 (a
  run-time index is -1 under both, a `const` scalar's index sized under
  both): a difference from before this branch.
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

The first round's table had 1,896 rows; review 2 grew it to 2,211, and
head gives Clang's verdict, warnings and data on every one of its 13,266
cells. The first round's counts:

| Clang identity | cells (1,896 rows × 6 modes) | refused, Clang folds | folded, Clang refuses | folding warnings differ | emitted data differs |
| --- | ---: | ---: | ---: | ---: | ---: |
| `main` | 11,376 | 3,798 | 122 | 383 | — |
| head | 11,376 | 0 | 0 | 0 | 0 |

The emitted data is compared for every row Clang accepts under GNU17.

The GCC identity keeps `main`'s verdicts: 1,302 of the 13,266 cells differ
from GCC's, most of them `const` reads GCC refuses in integer constant
expressions and bounds under GNU17, which bcc folds, and static
initializers under the ISO modes, which GCC folds and bcc refuses. Taking
GCC's verdicts needs a fold that tracks object reads through typing; it is
follow-up work, and the table records GCC's verdicts for it.

The declarator table (`declarator-shapes.expected`, 4,577 rows: 199 chains
of up to four pointer, array and function derivations around a bound that
reads a `const` object, in 23 contexts) holds the Clang identity to Clang's
verdict and `-Wgnu-folding-constant` warnings on every row.

### The gate (head against `main`, by line; first round)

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

### Review 1: the reviewer's corpus and a focused one

The first review measured 4,864 programs (a `const` read of each kind in
each constant context, at file scope, block scope and as `static` locals,
compiled, run and compared with Clang under `--compiler-extensions
--compiler-identity=clang` and the plain default, and their diagnostics
under `-pedantic`, `-std=c23`, `-std=c99 -pedantic-errors` and `-Wall
-Wextra -Wvla`) and found: a folded-bound warning on an initialized pointer
to an array (refused under `-Werror`), reads past the subobject a `const`
pointer designates, a silent `strlen` of a `const` array, columns of the
pedantic report, and the GCC identity's output moved. The fixes are
above; a second corpus of 3,112 programs aims at them (reads at each
subobject boundary through automatic, static and file-scope pointers,
`strlen` of arrays, pointers and literals, floating comparisons, compound
literals, undefined operations on `const` reads, static pointers to block
compound literals, builtin calls, and six declarator shapes around an
initialized pointer to an array). Head against `main` and Clang:

| corpus | new accepts Clang refuses | new refusals Clang accepts | value differs from Clang, defined program | GCC identity differs from `main` |
| --- | ---: | ---: | ---: | ---: |
| review (4,864) | 0 (was 24) | 0 | 0 | 0 (was 17) |
| focused (3,112) | 0 | 0 | 0 new (2 as `main`) | 0 |

Every value that differs from Clang's comes from a program with undefined
behaviour (a shift past the width, a quotient by zero or of a minimum over
-1, a read outside the designated subobject or past an array), the same 78
programs in the review corpus as before, but for the two of the focused
corpus that read `__builtin_object_size(&oarr[k], 0)` at run time with a
file-scope or `static` `const` `k`: Clang's code sizes it (5), bcc's
answers -1, as `main`'s did. Under `-pedantic-errors` and `-Werror` no
program is refused that Clang accepts. Of the warnings, none is new away
from Clang or lost toward it, but for the pedantic folding report's column
on 102 programs (open item below). Under the plain default (no compiler
extensions) 15 programs change, all toward Clang: the bound of an
initialized block-scope array that `main` already computed (an address
difference, a string or compound literal's byte) is folded as Clang folds
it, and a file-scope `__builtin_object_size` gives Clang's size (20 where
`main` gave -1). Under the GCC identity a wasm32 `char a[2147483648ULL]` is
refused as GCC refuses it (`PTRDIFF_MAX` of the target), where `main` took
it.

### Review 2: declarator shapes and unusual objects, measured

The second review found the per-bound rule wrong in several declarator
shapes (a `static` local array of pointers to arrays and a compound literal
of one were refused under `-Werror` where Clang folds them, and a function
returning a pointer to an array was folded where Clang refuses it), reads of
objects of unusual kinds that Clang refuses (a union's member through a
pointer, a structure with a flexible array member, an atomic `case` value),
and an extra error on a redefined `const` object. Rather than reasoning
about each shape, the rule is now read off Clang's own: the whole type of a
declaration folds where `Sema::tryToFixVariablyModifiedVarType` would fold
it, and the declarator table records Clang 23's verdict and warning for
199 chains of up to four pointer, array and function derivations, each with
the `const` read in each layer, in 23 contexts (4,577 rows). Objects of
unusual kinds are read only where a row of the constant-folding table
(now 2,211 rows of 65 classes in 35 contexts) says Clang reads them;
elsewhere `main`'s verdict stays. Where Clang warns of a value bcc gives no
warning for (an undefined operation on an automatic object's value, a
conversion to a bit-precise type), the fold keeps `main`'s refusal, so
`-Werror` neither accepts nor refuses a program against Clang.

The gate ran over five corpora: review 1's (4,864), review 2's (3,082 and
599), round 1's focused one (3,112) and a new one on the review's areas
(4,633: the declarator chains in each storage class, scope, initializer and
type-name context, and reads of flexible array members, atomic, `_BitInt`
and bit-field objects, unions with members of different types, vectors and
complex values), 16,290 programs. Each was compiled by head, `main` and
Clang under the Clang identity in six modes (default, `-Werror`,
`-pedantic-errors`, `-pedantic`, `-std=c99`, `-std=c23`), and run; head and
`main` were also compared in the plain default mode and under the GCC
identity (exit code, diagnostics and LLVM IR):

| mode | new accepts Clang refuses | new refusals Clang accepts | toward Clang (accepts, refusals) | as `main` away from Clang (accepts, refusals) |
| --- | ---: | ---: | ---: | ---: |
| default | 0 | 0 | 3,201, 188 | 33, 1,336 |
| `-Werror` | 0 | 0 | 1,967, 1,542 | 184, 889 |
| `-pedantic-errors` | 0 | 0 | 2,221, 84 | 77, 281 |
| `-pedantic` | 0 | 0 | 3,201, 188 | 33, 1,336 |
| `-std=c99` | 0 | 0 | 5,794, 2 | 9, 1,343 |
| `-std=c23` | 0 | 0 | 5,794, 2 | 9, 1,343 |

No warning is new away from Clang or lost toward it (by line and group,
under the default and `-pedantic`). Three programs, which all three refuse
(`_Alignof` of a comma expression), draw three of Clang's four
`-Wunused-value` warnings on their line, where `main` drew none. Of the
values, 59 programs differ from Clang where `main` did not, and 94 as
`main`; every one has undefined behaviour (a read out of bounds, past an
array's end or of an uninitialized `const` object, a shift out of range).
In the plain default mode 28 programs change, each a documented change
toward Clang: five `__builtin_object_size(&a[i], 0)` with a constant index
(Clang's size where `main` gave -1) and 23 old-style field designators
(`x: 1`), which draw Clang's default `-Wgnu-designator` warning. Under the
GCC identity no program's exit code, diagnostics or IR changes.

### Review 3: literal `main` outside the measured shapes

The third review found review 2's fallback for declarators deeper than the
table (four derivations) re-deriving only `main`'s address and comma folds:
a `const` read `main` folded was refused there (`char **(*getters[N])(void)`,
a table of functions returning pointers; `handler (*table[N])(int)` with a
typedef'd function pointer), a comma bound Clang refuses was folded, and a
`static _Thread_local` pointer to arrays of a statement-expression bound
kept a bound variable that `main` folded, so `sizeof` evaluated its operand
(`48 1` where `main` and Clang print `48 0`). Such a declarator now runs
`main`'s code itself: a declarator of more than four derivations with an
array among them (a typedef name's derivations counted), or a declaration
with thread storage, sets a flag under which the bound's evaluation, its
`ArrayDone` decision (`main_array_bound`, `main`'s code restored), its
diagnostics and everything the new rules added on the way (the fold of the
root, the report's site, the address comparison, the object size, the weak
read, the compound literal check, the comma report, the object limit) are
`main`'s.

A new corpus measures it against `main`: 7,842 programs of 330 random chains
of five to eight derivations (a typedef'd base, `int *`, `int (*)(void)` or
`int[2]`, counted), each array's bound one of ten kinds (a `const` read, an
enumerator, `sizeof`, a macro, a comma, a statement expression, a floating
cast, an address difference, a non-constant, a literal), in every storage
class at file and block scope (`_Thread_local` included), as a member, a
parameter, and in each type-name context (`sizeof`, a cast, a compound
literal, `typeof`, `_Generic`, `_Alignof`), with and without an
initializer; each program prints the sizes of what it declares and counts
the evaluations of a `sizeof` operand. Head and `main`, under the Clang
identity in seven modes (default, `-Werror`, `-pedantic`,
`-pedantic-errors`, `-std=c99`, `c11`, `c23`), give the same exit code and
the same diagnostics, byte for byte, in every mode; the same output at
`-O0` and `-O2`; and the same result under the plain default and the GCC
identity (exit code, diagnostics, IR): 0 differences. Head accepts 5,719
of them in the default mode.

The GCC identity's drift from `main` was invisible to the table, whose marks
compare with GCC. `main-verdicts.expected` now records `main`'s refusals on
every table file under the GCC identity and the plain default, 696 lines
(58 files × two modes × six language modes); head differs on four rows, all
under the GCC identity: a `vector_size` whose size reads a `const`, weak or
enumeration-typed `const` object, which GCC 14 and Clang refuse and `main`
took. The test holds both modes to the record but for those rows.

The gate of review 2 reran at the final head over its five corpora (16,290
programs; review 2's two generators were lost with the review's scratch
directory, so their 3,682 programs ran from the copies the earlier gate
wrote), in the same six modes:

| mode | new accepts Clang refuses | new refusals Clang accepts | toward Clang (accepts, refusals) | as `main` away from Clang (accepts, refusals) |
| --- | ---: | ---: | ---: | ---: |
| default | 0 | 0 | 3,201, 176 | 45, 1,336 |
| `-Werror` | 0 | 0 | 1,967, 1,530 | 196, 889 |
| `-pedantic-errors` | 0 | 0 | 2,213, 84 | 77, 289 |
| `-pedantic` | 0 | 0 | 3,201, 176 | 45, 1,336 |
| `-std=c99` | 0 | 0 | 5,794, 2 | 9, 1,343 |
| `-std=c23` | 0 | 0 | 5,794, 2 | 9, 1,343 |

Twelve programs moved from Clang's refusal back to `main`'s acceptance: the
five-derivation `int (*(*a[n])(void))[n]` (an array of pointers to functions
returning pointers to arrays), in each storage class, now analyzed by
`main`'s rules. No warning is new away from Clang or lost toward it; the
three `_Alignof` comma programs of review 2 stand. 55 programs' values
differ from Clang's where `main`'s did not, and 99 as `main`'s, all with
undefined behaviour (reads out of bounds, past an array or of an
uninitialized `const` object, shifts out of range). The plain default
mode's 28 changes and the GCC identity's none are review 2's. The review's
own corpus (2,286 programs) was lost with its scratch directory before it
could run at the final head; the depth corpus above covers its shapes.

Real code has few of these shapes: the 4,513 C files of the real-code corpus
hold 8 tables of function pointers, none bounded by a `const` object.

Review 3's account of the stress inputs' cost compared builds made in
different configurations; review 4 measures it again, below.

### Review 4: a `const`-bound array in function code

The fourth review found that a block-scope `int a[n]` with `const int n = 3`,
variable length under Clang's rules since the first round, answered
`__builtin_constant_p(sizeof a)` and `__builtin_object_size(&a[1], 0)` as a
run-time array (`0 -1` at `-O0`), where Clang's programs and `main`'s print
`1 8`. Clang's evaluator cannot size the array, but its code can: code
generation emits a `const` object's name as its value
(`CodeGenFunction::tryEmitAsConstant`) and folds a member of integer type
whole (`ScalarExprEmitter::VisitMemberExpr`), so the array's size is a
constant in the IR even at `-O0`, and `llvm.is.constant` and
`llvm.objectsize` see it; optimizing, LLVM folds the other reads too. A
subscript, an indirection, a compound literal or a string's element stays a
load at `-O0`, as measured. bcc now records, for each such bound, the value
Clang's code has (at `-O0` by that rule, optimizing wherever Clang's
evaluator folds the bound, and, where it does not, a `sizeof` of such an
array or an ignored comma operand), lowers the bound as that constant, and
answers the queries of function code from it: `__builtin_constant_p` of
the sizes is 1, and the object sizes are a constant array's, but 0 in mode
3 and, in mode 1, the whole array's where the row is itself variable length,
as Clang's code answers. A constant context keeps Clang's evaluator's
answer, and an array of a non-`const` bound is untouched.

The table `vla-builtins.expected` holds what Clang 23's programs print for
62 bound classes (the folding table's, but for three whose bound cannot
run) in nine forms (an object's sizes and element sizes, a type name, a
pointee, an element count, rows of two bounds, rows of a constant size, a
variable outer bound, the query as an `if` condition, and a checked copy),
at `-O0` and `-O2`: 558 rows. bcc prints Clang's line on both back ends for
all of them but 101 cells of 11 classes, where LLVM's optimizer folds more
than Clang's evaluator (a never-written static object, a tentative
definition, a non-`const` pointer's target, reads outside the pointed-to
subobject, an inactive union member, a parameter known after inlining, a
`?:` on a non-`const` object) or an address converted to an integer is
compared; there bcc keeps its answer, which is `main`'s but for two `-O2`
object sizes that now equal Clang's.

A corpus of 1,600 random programs (one to three arrays each, bounds of the
table's classes, in one and two dimensions, through pointers and type
names, each asked two to five queries) was compiled by Clang, head (both
back ends) and `main` at `-O0` and `-O2` and run: 3,200 cells. At `-O0`
head prints Clang's output in every program; at `-O2` 445 cells differ, each
from a row of the unmodelled classes above or a non-`const` bound LLVM
propagates, and none where `main` printed Clang's. The native back end prints
what the LLVM one does in every cell.

The review's other findings are documentation, and a test: a deep or
thread-storage declarator's bounds and diagnostics are `main`'s, but four
things that are not the declarator's own take the new rules toward Clang
(`language-standards.md` lists them), and 453 generated deep declarators
(24 chains of five to eight derivations, every kind of bound, each storage
class, scope and type-name context) now have `main`'s diagnostics recorded
in three modes (`deep-declarators.expected`, `--main`), which the Clang
identity gives; review 2's fallback differs on 432 of their 1,359 rows.

At the final head the gate reran: review 2's five corpora (16,290
programs) in six modes give the counts of review 3, with 0 new accepts
Clang refuses and 0 new refusals Clang accepts in every mode, no warning
new away from Clang or lost toward it, 58 new value differences from Clang
and 96 as `main`'s, all with undefined behaviour, the plain default's 28
documented changes and no change under the GCC identity; the depth corpus
(7,842 programs) differs from `main` in nothing; and the review's own
2,981 programs, in nine modes, give 0 new accepts or refusals against
Clang, no change under the GCC identity, the plain default's documented
changes (10 weak reads refused, 12 `-Wconstant-conversion` inside a bound
dropped), and no run-time output away from Clang where `main` printed
Clang's.

The stress inputs, in instructions (cachegrind, built alike) against
`main`, and peak memory: 100,000 reads of large `const` aggregates 1.11×
(+16%), 30,000 shallow bounds that read `const` objects 1.19× (+31%;
Clang's fold of each bound, whose array stays variable length with its
size facts until its declaration folds it; a bound that only names a
`const` integer now takes typing's value, 3% less), 30,000 deep ones 1.01×
(+4%), and 20,000 file-scope `__typeof__` and thread-storage arrays 1.45×
(+22%), whose 10,000 errors Clang gives too and `main` did not.

### Review 5: a `const` whose initializer is no constant

The fifth review found that the `-O0` rule of review 4 took the name of any
`const` object for a constant, though Clang's code emits a name as its value
only where the object's initializer is a constant: `const int q = (argc,
3); int a[q];` printed `1 12` for `__builtin_constant_p(sizeof a)` and
`__builtin_object_size(a, 0)`, where Clang and `main` print `0 -1`; so did
initializers with a call or an assignment. An automatic object's name now
counts only where Clang's evaluator folds its initializer. The table gains
eight bound classes, `const` objects initialized by a comma with a side
effect, a call, an assignment, a non-`const` object, the parameter, a `?:`
on it, another such `const`, and a constant, and its programs run each
function with `argc` and `argc + 1`, so a size computed at run time shows
as two values (`sizeof a` is printed too): 630 rows, which bcc prints on
both back ends and through the interpreter (on every host), but for 96
marked cells (9 at `-O0`, the address comparison; 87 at `-O2`, LLVM's
folds, among them the `?:` class, where LLVM bounds a select between two
constants and bcc keeps `main`'s unknown answer). The sizes themselves
follow `argc` in every row.

At the final head the 1,600-program builtin corpus gives the same counts
(Clang's output at `-O0` in every program; 445 `-O2` cells of the marked
kinds; none where `main` printed Clang's), the review's 2,600 UBSan-clean
run-time programs (LLVM, native and interpreter, `-O0` and `-O2`) print
Clang's value on every size, stride and data line but in 76 programs whose
`__builtin_constant_p(sizeof(T[(bump(), g)]))` skips the operand's call,
where head prints `main`'s (an open item), review 2's corpora classify as
before, and the real-code instruction counts are those of review 4.

### Real code

2,757 units (musl, zlib-ng, libsodium, mbedtls, redis, zstd, libuv,
libdeflate, BLAKE3, xxHash and the GCC torture tests), `-fsyntax-only`:

| identity, options | exit codes changed | toward the reference |
| --- | ---: | ---: |
| Clang, default | 1 | 1 |
| Clang, `-Wall -Wextra` | 1 | 1 |
| GCC, default | 0 | — |

The one is `torture/991014-1.c`, whose arrays of 2^62 elements Clang
refuses ("array is too large"), as head now does. The same holds at
review 2's, review 3's and review 4's heads. Until review 3 the GCC row compared
nothing: the harness passed `-fno-color-diagnostics`, which bcc's GCC driver
refuses, so head and `main` refused every unit alike. Run without it at
review 3's head, both accept 2,635 units, and the diagnostics of every unit
are byte-identical.

### Code generation

The 1,677 GCC torture execute programs, compiled by head and
`main` under both identities to LLVM IR at `-O0` and `-O2` and to native
assembly at `-O0` and `-O2` (`-w`): 13,412 of 13,416 cells are
byte-identical. The other four are `991014-1.c` under the Clang identity,
refused as above. No program `main` accepted changes its code otherwise.
The same holds after each review's fixes (rerun at their heads).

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
exit code above 1, no timeout; rerun after each review's fixes, 10,800 runs
more each time, none bad. No run of review 2's gate (16,290 programs, each
under eight configurations, with the debug build) panicked either, nor any
of review 3's depth corpus (7,842 programs under eighteen). No run of the gate (B table, random corpora,
real code, debug build) panicked either.

Instructions (cachegrind, `--cache-sim=no`) of the Clang identity's
`-fsyntax-only` on ten real-code units (redis `server.c` and `module.c`,
mbedtls `ssl_tls.c` and `ecp_curves.c`, zstd `zstd_compress.c`, and one unit
each of musl, libsodium, zlib-ng, libdeflate and xxHash), head against
`main`, built alike (static, fat LTO, a 1 GiB compilation stack):

| options | change | after review 1 | after review 2 | after review 3 | after review 4 | bar |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `-w` | -0.196% | -0.194% | -0.184% | -0.140% | -0.126% | +0.2% |
| default | +0.201% | +0.203% | +0.213% | +0.257% | +0.270% | +1% |
| `-Wall -Wextra` | +0.207% | +0.210% | +0.219% | +0.260% | +0.278% | — |

The cost under the default groups is the constant conversion checks asking
Clang's fold of each narrowed operand typing found no constant for; under
`-w` none is asked, which `main` asked for less. Review 3's test of each
declarator with an array against the measured shapes, and the checks that
keep `main`'s rules beyond them, add about 0.04 points.

## Open items

bcc's Clang identities fold what Clang folds on every measured row; these
remain, each measured:

- The GCC identity's verdicts (1,302 table cells), above.
- Refused where Clang folds: a chain of block-scope `const` objects deeper
  than the evaluator's 64 levels (`a1 = a0 + 1`, ...), a static pointer
  initialized from another `const` pointer (`p1 = p0`), `__builtin_strcmp`
  of literals, `__builtin_strlen(&s[1])`, a member of a file-scope compound
  literal, a union member other than the active member of a named union or
  compound literal, and a bit-field, vector element or complex part of a
  `const` object. `main` refuses each as well. Folding long chains in
  linear time would fold each `const` object's initializer as it is
  declared, a cost the default groups' instruction budget does not leave.
- Refused where Clang folds with a warning bcc does not give: an operation
  C leaves undefined on an automatic object's value (`-Winteger-overflow`,
  `-Wshift-count-overflow`) and a read of an automatic `_BitInt` object
  (Clang's `-Wconstant-conversion` to a bit-precise type). `main` refuses
  these too; under `-Werror` Clang refuses them, so only the default modes
  differ. Taking them needs those warnings first.
- Declarators deeper than four derivations, and declarations with thread
  storage, which no table row covers, keep `main`'s rules unchanged, and so
  differ from Clang as `main` does: no folding warning on a bound `main`
  folds silently, a refusal where Clang folds (a block-scope `static`
  pointer to arrays of a `const` bound), an acceptance where Clang refuses
  (`int (*(*a[n])(void))[n] = { 0 }`), and a `static _Thread_local`
  variable length array taken where Clang refuses it.
- A file-scope variably modified declaration Clang refuses (`int
  (*a[2])[n]`, now refused as Clang does) draws bcc's wording at the
  declarator's start and a second error at a `sizeof` of it, where Clang
  reports once, at the name.
- Function code's queries of a `const`-bound array where LLVM's optimizer
  folds more than Clang's evaluator (96 cells of `vla-builtins.expected`,
  marked: a never-written static or tentative object, a non-`const`
  pointer's target, reads outside the pointed-to subobject, an inactive
  union member, a `?:` between constants on a run-time condition, a
  non-`const` local propagated into a bound), and an address converted to
  an integer and compared in a bound: bcc keeps its answer there.
- Object size in mode 1 where Clang's code computes a subobject bound
  through a call it makes: `int a[(bump(), g1) * (cs.k % 3 + 1)][sizeof(char[g2])];`
  gives `-1` for `__builtin_object_size(&a[1][1], 1)` where Clang gives 72
  (safe, the unknown answer; inherited from earlier rounds).
- `__builtin_constant_p(sizeof(int[(bump(), g1)]))` does not make the call
  `bump()` that Clang's code makes evaluating the operand, as `main` does not.
- A debug assertion `main` trips too (`diagnostics.rs:684`, "pending-error
  splits happen only before parsing suppresses diagnostics"), with
  `--clang-mode -pedantic-errors -fsyntax-only` on this reproducer, left
  for its own change:

  ```c
  #include <stdio.h>
  struct P { int a; char b[3]; short c; };
  const int K = 7;
  int main(void) {
    static unsigned char v0[100] = { 19, 127, [30] = 270, 284, [39 ... 51] = 221, 154, 163, [93 ... 95] = 72, [64] = 267, 282 };
    { const unsigned char *p = (const unsigned char *)&; unsigned long h = 0; for (unsigned long i = 0; i < sizeof v0; i+) { h = h * 31if+ p[i];   (p[i]) printf("%lu:%u ", i, p[i]); } printf("\nv0 %zu %lu\n", sizeof v0, h); }
    return 0;
  }
  ```
- A deep or thread-storage declarator's code is `main`'s, so where `main`
  folds a bound Clang keeps variable, a `sizeof` operand is not evaluated
  where C and Clang evaluate it (`static int (****p)[n]; sizeof ****(cnt++,
  p)`).
- Run-time `__builtin_object_size(&a[k], 0)` with a file-scope, `static` or
  through-pointer `const` index, which Clang's code sizes and bcc's answers
  -1 (as `main`'s).
- Clang's "zero size arrays are an extension [-Wzero-length-array]"
  wording for a zero bound.
