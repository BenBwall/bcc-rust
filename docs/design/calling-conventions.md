# Calling conventions in function types

The calling convention is part of bcc's function types, as in Clang 23 and
GCC 14, so that the constraints of C99 §6.2.7 and §6.5.16.1 apply to it.
Before, bcc recorded a convention only as an attribute occurrence
(`ConventionFacts`, a lowering refusal), and `-fsyntax-only` accepted units
both reference compilers reject. Code generation was and is refused for
every unit with a convention bcc does not implement, so this note is about
diagnostics and type identity, not about code. "Implementation" below
records what landed; the measurements before it are those the design was
made from, corrected where the generated matrix showed more.

## Evidence

Measured on 2026-12-25 with the pinned Clang 23 (`target/llvm/bin/clang`)
and GCC 14.2 (x86-64 Linux only), on `x86_64-unknown-linux-gnu`,
`x86_64-pc-windows-msvc` and `wasm32-unknown-unknown` (spot checks on the
musl, MinGW and WASI targets agree with their siblings), under `-std=c99`,
`gnu17` and `c23`, which change nothing below. Each behaviour was probed
with `-fsyntax-only` for the diagnostics and `-S -emit-llvm` for the values
of `_Generic` and `__builtin_types_compatible_p`, writing each convention
in turn on a small program. The probes are in `calling-conventions/`
beside this note, `CONV` (and `CONV2`) standing for the convention
(`-DCONV=vectorcall`), and their shapes are quoted with each result.

## Measured behaviour

### Which conventions make a distinct type

`calling-conventions/dist.c`: `int __attribute__((C)) conv(int);` then
`_Generic(conv, int (*)(int): 1, default: 2)`. 2 means distinct.

| Convention | x86-64 Linux | x86-64 Windows | wasm32 |
| --- | --- | --- | --- |
| `vectorcall`, `regcall`, `intel_ocl_bicc`, `preserve_most`, `preserve_all`, `preserve_none`, `swiftcall`, `swiftasynccall` | distinct | distinct | same (`swiftcall` distinct; `swiftasynccall` is an error) |
| `ms_abi` | distinct | same | same |
| `sysv_abi` | same | distinct | same |
| `device_kernel` | distinct | distinct | **distinct** |
| `cdecl`, `stdcall`, `fastcall`, `thiscall`, `pascal`, `m68k_rtd`, `pcs("aapcs")`, `aarch64_*`, `riscv_*` | same | same | same |

This is exactly the set `catalog::applied_convention` reports for the
GNU spelling under Clang's identity (the table is kept per spelling since
this note was written), plus `device_kernel` on wasm32, which Clang keeps in the type
although it emits no different code there. A convention Clang ignores
("not supported for this target") or that is the target's own (`cdecl`,
`sysv_abi` on Linux, `ms_abi` on Windows) is the plain type: two `_Generic`
associations differing only by it are Clang's "type 'int (*)(int)' in
generic association compatible with previously specified type 'cfn *' (aka
'int (*)(int)')".

GCC 14 (Linux): `ms_abi` and `no_callee_saved_registers` are distinct;
`sysv_abi`, `stdcall`, `vectorcall` (unknown to GCC) are not. Again exactly
`applied_convention` under GCC's identity. Clang does not know
`no_callee_saved_registers`, so under Clang's identity it is the plain type
(bcc still refuses it for lowering).

The matrix of `scripts/convention_types.py` ("Implementation") settles the
rest per spelling and target: Clang 23 keeps `regparm(N)` in the type on
x86-64 although it changes no code there, and `device_kernel` makes a
distinct type only among a declaration's specifiers (below).

### Conversion and initialization (C99 §6.5.16.1p1)

`calling-conventions/assign.c`, every distinct convention, both directions, both
targets, all three standards — an error by default:

```
error: incompatible function pointer types initializing 'int (*)(int)' with an expression of type 'int (int) __attribute__((vectorcall))' [-Wincompatible-function-pointer-types]
error: incompatible function pointer types initializing 'int (*)(int) __attribute__((vectorcall))' with an expression of type 'int (int)' [-Wincompatible-function-pointer-types]
error: incompatible function pointer types assigning to 'int (*)(int)' from 'int (int) __attribute__((vectorcall))' [-Wincompatible-function-pointer-types]
```

`-Wno-error=incompatible-function-pointer-types` makes them warnings,
`-Wno-incompatible-function-pointer-types` silences them: the existing
`IncompatibleFunctionPointerTypes` permerror group. One level further down
(`int (**)(int)` from `cfn **`) is the object-pointer error
"incompatible pointer types assigning to 'int (**)(int)' from 'cfn **' (aka
'int (**)(int) __attribute__((vectorcall))') [-Wincompatible-pointer-types]".
`void *vp = conv;` is accepted.

GCC 14: "initialization of ‘int (*)(int)’ from incompatible pointer type
‘int (__attribute__((ms_abi)) *)(int)’ [-Wincompatible-pointer-types]", an
error (GCC 14's default), a warning under `-fpermissive`.

`device_kernel` written on a pointer declarator
(`int (__attribute__((device_kernel)) *p)(int)`) is Clang's "'device_kernel'
attribute only applies to functions" on every target; it never reaches a
pointer type.

### Conditional operator and equality (C99 §6.5.15p3,6, §6.5.9p2)

`c ? conv : plain` and `&conv == &plain` (`calling-conventions/rel.c`):

```
warning: pointer type mismatch ('int (*)(int) __attribute__((vectorcall))' and 'int (*)(int)') [-Wpointer-type-mismatch]
error: called object type 'void *' is not a function or function pointer
warning: comparison of distinct pointer types ('int (*)(int) __attribute__((vectorcall))' and 'int (*)(int)') [-Wcompare-distinct-pointer-types]
```

The conditional's type is `void *`, as for any two incompatible pointers.
GCC: "pointer type mismatch in conditional expression
[-Wincompatible-pointer-types]" with notes "first expression has type
‘int (__attribute__((ms_abi)) *)(int)’" and "second expression has type
‘int (*)(int)’"; "comparison of distinct pointer types lacks a cast".

### `_Generic` and `__builtin_types_compatible_p`

`_Generic(conv, int (*)(int): 1, default: 2)` is 2, with `cfn *` 1;
`__builtin_types_compatible_p(__typeof__(conv), int (int))` is 0 and with
the typedef `cfn` 1; same for the pointers. Same in GCC for `ms_abi`. Both
follow compatibility; no special rule.

### Casts

Casts are allowed both ways (C99 §6.3.2.3p8). Clang warns only when a
function designator (with or without `&`) of a function with the default
convention is cast to a pointer with a non-default one:

```
cast.c:10:12: warning: cast between incompatible calling conventions 'cdecl' and 'vectorcall'; calls through this pointer may abort at runtime [-Wcast-calling-convention]
cast.c:3:5: note: consider defining 'plain' with the 'vectorcall' calling convention
```

No warning casting a pointer variable, casting from `regcall` to
`vectorcall`, or casting away a convention. GCC warns of none.

### Redeclaration (C99 §6.2.7p2, §6.7p4)

`calling-conventions/redecl.c`, `calling-conventions/redecl2.c`. Clang compares conventions before
types and inherits a convention a redeclaration does not write:

```
int f(int);  int __attribute__((vectorcall)) f(int);
redecl.c:2:27: error: function declared 'vectorcall' here was previously declared without calling convention
redecl.c:1:5: note: previous declaration is here
int __attribute__((vectorcall)) h(int);  int __attribute__((regcall)) h(int);
redecl.c:7:28: error: function declared 'regcall' here was previously declared 'vectorcall'
int __attribute__((vectorcall)) g(int);  int g(int);  int g(int) { ... }   -- accepted, g stays vectorcall
extern int (*fp)(int);  extern int (__attribute__((vectorcall)) *fp)(int);
redecl.c:11:36: error: redeclaration of 'fp' with a different type: 'int (*)(int) __attribute__((vectorcall))' vs 'int (*)(int)'
```

The error sits on the new declaration's name. A written convention that
does not change the type still counts as written: on Linux,
`int __attribute__((ms_abi)) w(int); int __attribute__((stdcall)) w(int);`
is "function declared 'cdecl' here was previously declared 'ms_abi'", and so
is `sysv_abi` after `ms_abi` (Clang names the target's own convention
`cdecl`). A written default after a plain declaration is accepted
(`int f(int); int __attribute__((sysv_abi)) f(int);` on Linux).
On Windows `sysv_abi` after a plain `f` is the "without calling convention"
error, while `ms_abi`, then plain, then `stdcall` is accepted.

GCC differs: there is no inheritance. Every one of the five pairs above,
including `ms_abi` then plain, is "conflicting types for ‘g’; have
‘int(int)’" with "previous declaration of ‘g’ with type ‘int(int)’" — GCC
prints the function types without the attribute.

### Placement

`calling-conventions/place2.c`: a convention among the declaration specifiers or after
the declarator applies to the declared function (`int __attribute__((vectorcall))
(*f(void))(int)` is a vectorcall `f` returning a plain pointer); one inside
the parentheses before `*` applies to the function nearest it.
`int __attribute__((CONV)) (*cp)(int)` (`calling-conventions/mt.c`) makes `cp` a pointer
to a CONV function, since the nearest function declarator is the pointee.

Every place a declaration takes a convention is measured by
`scripts/convention_landing.py` (`tests/fixtures/semantic/convention-landing.list`,
9,158 cases of Clang 23 on x86-64 Linux and Windows and GCC 14 on x86-64
Linux): the declaration is followed by `_Static_assert`s that its type is
not the plain type and not that type with the convention on each of its
function types (built from typedefs, the convention among a function
typedef's specifiers), so the failing assertion names where the convention
landed, with nothing read from the warnings. The places are before the
declaration, before and after the type specifier, inside parentheses
before a `*`, after the `*` of each pointer level, before and after the
name, after a parameter list and after the whole declarator; the
specifiers `int`, typedef names of `int`, of a function, of a pointer to a
function and of a pointer to a `preserve_most` function, a structure and
`typeof` of a function; the declarators a function, a function returning
one or two pointers, a pointer to a function, a function returning one,
an array of them, a pointer, a pointer to a pointer, an object. What they
show, which `Analyzer::convention_landing` implements in one place:

| Written | Clang 23 | GCC 14 |
|---|---|---|
| After a `*` or before it in parentheses, the type so far reaching a function | that function, through pointers and arrays | that function, the type or one pointer to it |
| There, reaching none (`int *__vectorcall f(int)`) | the nearest function declarator nearer the name; else "only applies to function types; type here is 'int *'" | the declaration's own where a function declarator follows directly (`f`); else "attribute only applies to function types" |
| A standard list after a `*` | that pointer's type alone | the same |
| A standard list after a parameter list | that function | the same |
| A list after the name | as among the specifiers | the declaration's own |
| A convention the compiler does not keep in the type | resets the function to the default convention (C4: `t0 [[gnu::stdcall]] (*t1)(void)` drops `t0`'s `preserve_most`) | nothing |
| `device_kernel` through a typedef name or `typeof` | nothing (C2) | (unknown) |

Neither compiler takes a GNU list after the name or a suffix inside
parentheses (`int (*f(void) __attribute__((ms_abi)))(int)`: "expected
')'"). The keyword after a `*` is that pointer level's in bcc's syntax tree,
as Clang reads it with the pointer's qualifiers.

Clang's `device_kernel` differs. Among a declaration's specifiers it is
the declared function's, and the function a returned pointer points to
gets it too (`int __attribute__((device_kernel)) (*f(void))(int)` prints
as `int (*(void) __attribute__((device_kernel)))(int)
__attribute__((device_kernel))`). Inside a declarator or a type name it is
a declaration attribute alone, and the type stays plain. A function
declared with `()` (no prototype) and `vectorcall`, `regcall`,
`swiftcall`, `swiftasynccall` or `device_kernel` is Clang's "function with
no prototype cannot use the X calling convention" at its name; a
definition with `()` or a pointer to such a function is not.

### `musttail`

`calling-conventions/mt.c`, `calling-conventions/mt2.c`; Clang checks prototype, then variadic, then
convention, then signature:

```
mt.c:3:59: error: cannot perform a tail call to function 'plain' because it uses an incompatible calling convention
mt.c:2:1: note: target function has calling convention cdecl (expected vectorcall)
mt.c:3:41: note: tail call required by 'clang::musttail' attribute here
```

The first note is where the callee's declaration specifiers begin (`2:1`,
also for a pointer variable `cp`, at `6:1`; past a leading `[[...]]` list,
which Clang leaves out of the declaration's range); the default convention is named
`cdecl` on every x86-64 target. Conventions are compared by identity, so a
vectorcall function tail-calling a vectorcall function is fine. On wasm32
`[[clang::musttail]]` is an unknown attribute. GCC 14 has no `musttail`.

### Printing

Clang prints a convention after the function's whole declarator,
`int (int) __attribute__((vectorcall))`, `int (*)(int) __attribute__((vectorcall))`,
`int (**)(int) __attribute__((vectorcall))`, with these exceptions:

- `preserve_most`, `preserve_all`, `preserve_none` print as a prefix:
  `__attribute__((preserve_most)) int (int)`, and for a pointer with **two**
  spaces, `__attribute__((preserve_most))  int (*)(int)`.
- `intel_ocl_bicc` prints as `inteloclbicc`.
- MS keywords print as GNU attributes: `__vectorcall` is
  `__attribute__((vectorcall))`.
- A convention that does not change the type still prints where it was
  written (Clang's attributed-type sugar): `int (int) __attribute__((stdcall))`
  on Linux, `__attribute__((cdecl))` for `__cdecl` on Windows; the `aka`
  form drops it (`'cfn *' (aka 'int (*)(int)')`).

GCC prints the GNU spelling inside the innermost pointer declarator,
`int (__attribute__((ms_abi)) *)(int)`, `int (__attribute__((ms_abi)) **)(int)`,
and a bare function type without it (`int(int)`). The `[[gnu::ms_abi]]`
spelling it prints after the parameters, on a bare function type too:
`int(int) [[gnu::ms_abi]]`.

## Implementation

- `FunctionAbi` (`semantic_analysis/types.rs`), two bytes in
  `TypeKind::Function { abi }`, packs the convention (`Convention`, four
  bits), GNU `regparm` (three bits: none, or the count 0 to 6 plus one, as
  Clang takes on x86-64), whether GCC's `[[gnu::]]` spelling wrote the
  convention, which only printing reads (`FunctionAbi::identity` leaves it
  out), and Clang's `no_caller_saved_registers`, which its function types
  keep beside the convention (`FunctionType::ExtInfo`). It fits the padding
  after the variant's two flags: `TypeKind` keeps its 40 bytes (`semantic_analysis/tests/conventions.rs` pins it;
  `parsing/tests/node_sizes.rs` pins the syntax nodes, which are unchanged).
  Hash-consing gives each convention its own `TypeId`.
- Which written convention changes the type is measured, per name,
  spelling (GNU, `[[gnu::]]`, `[[clang::]]`, Microsoft keyword), target and
  compiler, from `_Generic` verdicts: `scripts/convention_types.py --write`
  writes the table between the `convention-types` markers of
  `attributes/catalog/conventions.rs` (`catalog::convention_in_type`) and
  the fixture `tests/fixtures/semantic/convention-types.list`, and
  `--check` compares both. A convention the compiler ignores, or the
  target's own, leaves the plain type. The Microsoft keywords are measured,
  and bcc's cases run, with `-fms-extensions`: bcc reads them with
  Microsoft's extensions only (or on the MSVC target), as before, where
  Clang reads them in every mode.
- `semantic_analysis/conventions.rs` applies the conventions while
  declarators are typed: among the specifiers or after the declarator at the
  declaration's end (`declared_convention`, for definitions too), inside a
  declarator at the function nearest it (`pointee_conventions`,
  `Analyzer::direct`). It holds Clang's redeclaration merge (inheritance,
  `err_cconv_change`, the `regparm` and `no_caller_saved_registers`
  mismatches), GCC's "conflicting types" wording with both types, the
  variadic and no-prototype errors, and `-Wcast-calling-convention` (a new
  Clang-only group). A convention keyword takes part in #569's "X and Y
  attributes are not compatible" check as an attribute does, in source order
  with the attributes.
- Where a convention among the specifiers lands, as measured: on the
  declared function, else on the function its pointers or arrays lead to
  (Clang), or only through one pointer (GCC, which otherwise ignores it).
  One after a `*` is the pointed-to function's in both. Clang's
  `device_kernel` among a function's specifiers is also its returned
  pointee's where the declarator writes that function, never through a
  typedef name, and is used up by the first function a declaration
  declares. A declarator with no function type for the convention, among
  the specifiers or after the declarator's name or array suffix, gets each
  compiler's "only applies to function types" warning (Clang: "...; type
  here is 'int'") in place of what the compiler says of the convention
  otherwise; GCC says nothing of `cdecl` and the other x86-32 conventions
  once `ms_abi` has made the function MS ABI.
- A standard list after a type specifier appertains to that specifier's
  type (C23 §6.7.1p9), as PR #562 reads type attributes there
  (`Analyzer::specifier_type_convention`): `int [[clang::preserve_all]]
  f(int);` leaves `f` plain with one "only applies to function types"
  warning, while `F [[gnu::ms_abi]] g;` with `F` a function typedef (or a
  pointer to one) gives `g` the convention. Under GCC's identity a
  standard list after a `*` is the pointer type's and never the declared
  entity's.
- A convention keyword after a declarator's name or suffix is Clang's
  syntax error (`int f __cdecl (int);`), as the keyword ends the
  declarator.
- Under GCC's identity a definition with an identifier list whose type has
  no convention takes the earlier declaration's (GCC 14 accepts
  `__attribute__((ms_abi)) int f(); int f(a) int a; {}`), and one with a
  convention the earlier declaration lacks conflicts; a prototyped
  definition takes nothing.
- `regparm`'s argument: Clang refuses a missing one and a count outside 0
  to 6 ("'regparm' parameter must be between 0 and 6 inclusive"), GCC warns
  of one above 6 ("argument to 'regparm' attribute larger than 6"); either
  leaves the type alone. Clang prints `regparm(0)` as nothing ('int (int)',
  "previously declared without the regparm attribute").
- Compatibility and composite compare `abi.identity()`; every other rule
  (assignment, arguments, `?:`, equality, `_Generic`,
  `__builtin_types_compatible_p`, `typeof`) follows with no code of its own.
  `musttail` compares the caller's and callee's conventions.
- `type_spelling` prints Clang's suffix (and `preserve_*` prefix) forms and
  GCC's pointer-group and `[[gnu::]]` forms.
- Code generation is unchanged: the refusals by name stay, and a
  convention bcc does not implement still stops lowering. Under GCC's
  identity the conventions only Clang knows are GCC's unknown attributes
  on x86-64 Linux, where GCC 14 was measured, and stay refused by name
  elsewhere. A convention keyword under Clang's identity is refused where
  Clang's code applies it, measured in the keyword spelling with the
  attributes (`scripts/calling_convention_effects.py`): `__regcall` and
  `__vectorcall` on x86-64, not on WebAssembly.
  `tests/integration/convention_codegen.rs` pins what code generation does
  with every convention (the keywords, `regparm` at 0, 1, 2, 3 and 6, and
  `no_caller_saved_registers` among them), spelling, target and identity,
  in two programs (the placements included) and three outputs (bcc's IR,
  LLVM's and the native back end's assembly), to what main did
  (`tests/fixtures/semantic/convention-codegen.list`), and checks that each
  compiled cell is byte-identical to the program without the convention.
- The default-convention options change no type, as before: the MSVC
  driver accepts `/Gd`, `/Gr` and `/Gz`, which select x86-32 conventions
  that are the default on x86-64, and refuses `/Gv` ("bcc's default calling
  convention is the x64 one, not __vectorcall"); `-mrtd` and `-mabi=` are
  unknown options to bcc's own command line and to the GCC identity
  ("unrecognized command-line option"). An unwritten convention is
  `Default`, which Clang names `cdecl`.

`tests/integration/convention_types.rs` compiles all 40,728 cases of the
fixture (24 conventions and `no_caller_saved_registers`, four spellings,
55 contexts, Clang on six targets and GCC 14 on x86-64 Linux and musl), one
bcc run per identity and target.
Every verdict at `-fsyntax-only` is the reference compiler's, and every
case's diagnostics are, except the cases listed in
`tests/fixtures/semantic/convention-types.gaps`.

## Remaining differences

The `.gaps` list names, per case, the general wording bcc does not model,
whatever the convention:

- `negative-array`: the fixture's probes are `typedef char same[(...) ? 1 :
  -1]`, and Clang's "'same' declared as an array with a negative size" and
  GCC's "size of array 'same' is negative" are bcc's own array-bound error;
- `generic-duplicate`: Clang's and GCC's words for two compatible `_Generic`
  associations;
- `typedef-name`: bcc prints the type a typedef name stands for, where
  Clang prints the name and its `aka`;
- `typo`: Clang's "did you mean 'no_caller_saved_registers'?" for the
  unknown `no_callee_saved_registers`;
- `called-object`: the call through `?:` of two incompatible function
  pointers (`void *`);
- `gcc-syntax`: GCC 14 knows no Microsoft keyword on Linux, and its syntax
  errors and recovery are its own;
- `gcc-note`: GCC's "expected 'T' but argument is of type 'U'" and "(near
  initialization for 'p')" notes;
- `gcc-conditional`: GCC places "pointer type mismatch in conditional
  expression" at the `:` and notes each arm's type, which bcc does for no
  pointers;
- `order`: Clang reports `device_kernel`'s unsupported-target warning
  before the no-prototype error, bcc after;
- `per-declarator`: both compilers repeat a warning about an attribute
  among the specifiers for each declarator of a declaration, any attribute
  (`[[clang::bogus]] int a, b;` is two warnings), where bcc gives it once;
- `gcc-sorry`: GCC words its "sorry, unimplemented:" without "error:" and
  names the function before it;
- `sugar`: Clang prints a `preserve_*` prefix with one space where the
  attribute was written after the `*` and two where it was written before,
  and in the canonical type of an `aka` the suffix form, `intel_ocl_bicc`
  for its sugar's `inteloclbicc`, and no space before `swiftasynccall`;
  bcc, which keeps no attributed-type sugar, prints one form;
- `gcc-ignored-attribute`: GCC prints a `[[gnu::]]` attribute it ignores
  in a type (`int(int) [[gnu::regparm(2)]]`, an unknown one as a space).

Each excuse is exact: the classifier in `convention_types.rs` replaces
only Clang's `'name' (aka 'T')` by `'T'`, drops only the "did you mean"
suffix, takes a GCC keyword case only where GCC gives its own "expected"
error and bcc rejects too, and counts a repeated line as `per-declarator`
only where bcc gives that line.

Attributed-type sugar (a written but non-distinct convention, `int (int)
__attribute__((stdcall))` on Linux) is still not printed.

Follow-ups, recorded from the fourth review and not fixed here:

- **E3.** One use of a convention at each level of a deep typedef'd chain
  (`pK __attribute__((preserve_all)) aK;` for every `K`) misses the cache
  of rebuilt types, since each use names another type: 8,000 levels take
  3.64 s against Clang's 1.13 s. Both compilers are quadratic in time
  there; bcc's memory is linear.
- A function typedef with a convention and another written on a
  declaration of that type (`typedef int __attribute__((A)) F(int); F
  __attribute__((B)) g;`) is Clang's "B and A attributes are not
  compatible" error; bcc, like main, accepts it with B (158 of the
  reviewer's pair cases). Lowering refuses either convention, so no code
  results.
- GCC's ignored-attribute warning for a declaration a macro writes is at
  the declarator's first token (`8:4`) where GCC 14 says `8:1`, the macro's
  invocation; the end-of-file error has bcc's own words.
- The landing table covers x86-64 Linux and Windows; it has no WebAssembly
  rows. `Analyzer::convention_landing` restates the table as a two-row
  rule, which the integration test checks against every row; it does not
  read the table.

Outside the cases, one wording of Clang's is not modelled: a redeclared
object whose earlier declaration's type was written with `typeof` is
"redefinition of 'wide' with a different type: 'long' vs 'typeof
(next())' (aka '_Atomic(long)')" in Clang 23, which keeps the `typeof`
sugar and says redefinition for a tentative definition, where bcc says
"redeclaration of 'wide' with a different type: 'long' vs '_Atomic(long)'"
(`gcc_dg_atomic_rvalues.c` of the conformance corpus); the verdicts agree.
Clang's "only applies to function types" names a type written with
`typeof` as `'typeof (a)' (aka 'int **')`, where bcc prints the type alone.

## Out of scope

Lowering any convention; attributed-type sugar for printing written but
non-distinct conventions; GCC on Windows.
