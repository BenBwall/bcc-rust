# Calling conventions in function types

Make the calling convention part of bcc's function types, as Clang 23 and
GCC 14 do, so that the constraints of C99 §6.2.7 and §6.5.16.1 apply to
it. Today bcc records a convention only as an attribute occurrence
(`ConventionFacts`, a lowering refusal) and `-fsyntax-only` accepts units
both reference compilers reject
(`language-standards.md`, "A calling convention is no part of bcc's
function types"). Code generation is already refused for every such unit,
so this note is about diagnostics and type identity, not about code.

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

Two measurements of the type-name sweep that settled `device_kernel` in a
cast (Clang ignores it there, "'device_kernel' attribute ignored when
parsing type", and bcc follows) need settling with these probes before
the implementation: in a compound literal and a `_Generic` association
Clang 23 keeps `regparm(2)` in the type on x86-64 although it changes no
code, and GCC 14 compiles a compound literal of a `sysv_abi` or `regparm`
function pointer type to different code than the plain one.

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
the parentheses before `*` applies to the pointee function type.
`int __attribute__((CONV)) (*cp)(int)` (`calling-conventions/mt.c`) makes `cp` a pointer
to a CONV function, since the nearest function declarator is the pointee.

### `musttail`

`calling-conventions/mt.c`, `calling-conventions/mt2.c`; Clang checks prototype, then variadic, then
convention, then signature:

```
mt.c:3:59: error: cannot perform a tail call to function 'plain' because it uses an incompatible calling convention
mt.c:2:1: note: target function has calling convention cdecl (expected vectorcall)
mt.c:3:41: note: tail call required by 'clang::musttail' attribute here
```

The first note is at the start of the callee's declaration (`2:1`, also
for a pointer variable `cp`, at `6:1`); the default convention is named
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

GCC prints the attribute inside the innermost pointer declarator,
`int (__attribute__((ms_abi)) *)(int)`, `int (__attribute__((ms_abi)) **)(int)`,
and a bare function type without it (`int(int)`).

## Current bcc

- `TypeKind::Function { result, parameters, prototype, variadic }`
  (`src/translation_phases/semantic_analysis/types.rs:1001`). 214 mentions
  in 87 files; 202 in 78 non-test files.
- Nine production construction sites: declarator typing
  (`semantic_analysis.rs:1477`, prototype; `declarations.rs:736`,
  identifier list), composite (`types.rs:645`, `Work::Function`), the
  definition's type rebuilt from its prototype (`functions.rs:1927`), implicit
  declarations (`expressions/typing.rs:3316`, `:3369`), builtin descriptors
  (`builtins/registry.rs:46`, `:101`) and library prototypes
  (`builtins/library.rs:175`).
- About 50 patterns in about 30 files name every field without `..`
  (`types.rs` 5, `typing.rs` 4, `lowering/module_items.rs` 4,
  `lowering/debug_types.rs` 3, `main_function.rs` 3, …). Adding a field
  breaks them at compile time, which is the inventory.
- Compatibility and composite are one routine, `TypeInterner::composite`
  (`types.rs:91` → `composite_with_alignment`), `None` meaning incompatible.
  53 non-test callers: redeclaration (`declarations.rs`, `bind` around
  `:1685`, plus result and builtin checks at `:1323`, `:1338`, `:1781`,
  `:1806`), the conditional (`expressions/typing.rs::type_conditional`,
  `expressions/pointers.rs::conditional_pointers`), equality, assignment and
  argument conversion (`typing.rs:1441`, `:1656`, `:1693`,
  `pointers.rs:1635`-`:1760`), `_Generic` (`generic.rs::select_association`),
  and `__builtin_types_compatible_p`.
- `pointer_conversion_violation` (`expressions/pointers.rs:1354`) already
  returns `IncompatibleFunctionPointerTypes` for two function pointers once
  compatibility fails; the group is a permerror
  (`configuration/diagnostics.rs:1320`).
- `check_musttail_attribute` / `finish_musttail`
  (`statements/musttail.rs:108`, `:151`) check prototype, variadic and
  `signature_mismatch`; nothing about conventions.
- `type_spelling` (`compiler_wording.rs:780`) prints Clang's and GCC's type
  text; no convention.
- Conventions: `retain_convention` (`attributes.rs:618`) pushes
  `ConventionFacts` with the three-valued `CallingConvention`
  (`facts/symbols.rs:507`, dead outside tests); the convention rule in
  `attributes.rs:214`-`:283`, `check_ms_modifier` (`:592`), and
  `attributes/machine_entry.rs:61` push `UnsupportedAttribute::CallingConvention`
  refusals, which `lowering/extensions.rs:25` turns into "not yet supported
  by lowering: calling conventions". `catalog::applied_convention`
  (`attributes/catalog.rs:260`, table in `catalog/conventions.rs`) is the
  measured applied set; `catalog::unsupported_convention` the warning set.
- No `cast-calling-convention` group, no "variadic function cannot use
  vectorcall calling convention" or "function with no prototype cannot use
  the vectorcall calling convention" (both Clang errors, `calling-conventions/mt2.c`).

## Proposed representation

Add one field to the canonical node:

```rust
Function {
    result:     TypeId,
    parameters: &'tu [TypeId],
    prototype:  bool,
    variadic:   bool,
    /// The calling convention when it makes the type distinct for the
    /// identity's compiler on this target; `Convention::Default` otherwise.
    convention: Convention,
},
```

`Convention` is a `u8` enum in `types.rs`: `Default`, `Vectorcall`,
`Regcall`, `MsAbi`, `SysvAbi`, `IntelOclBicc`, `Swiftcall`,
`Swiftasynccall`, `PreserveMost`, `PreserveAll`, `PreserveNone`,
`DeviceKernel`, `NoCalleeSavedRegisters`. It fits in the padding beside the
two `bool`s, so `TypeKind` keeps its size, and hash-consing keeps working:
types with different conventions get different `TypeId`s, so every
`a == b` fast path stays correct.

Only the canonical (effective) convention lives in the type. A written
convention that changes nothing (`cdecl`, `stdcall` on x86-64, the target's
own ABI attribute, an ignored one) maps to `Default`, as in Clang's
canonical type. The mapping is one function beside `applied_convention`:
distinct iff `applied_convention` answers `Some(true)` for the written
spelling, or,
under Clang's identity, the name is `device_kernel`. This keeps one
measured table (`conventions.rs`) as the source of truth; it must not grow
a second list.

Where the convention gets attached: in declarator typing, beside the GNU
type attributes `vector_attribute` already applies
(`declarations.rs:766`). A convention among the declaration specifiers or
after the declarator goes on the function declarator nearest the
identifier; one in a pointer declarator's attribute list or an MS keyword
in a grouped declarator goes on the pointee function. Rebuild the derived
chain the way `vector_attribute` does. `ConventionFacts` and the refusals
stay as they are: the refusal is still what stops lowering, and an
attribute occurrence is still the right place to report it. Lowering then
needs no change; it may assert that a function type it lowers has
`Default` unless a refusal was recorded.

Written-but-default conventions are not in the type, so two things need a
small per-declaration record rather than the type:

1. Redeclaration needs to know whether the new declaration *wrote* a
   convention, and which (for Clang's "declared 'cdecl'"). Record on the
   function binding the written convention name (or none) from the same
   attribute pass; `retain_convention`'s caller has it.
2. Printing of sugar (`int (int) __attribute__((stdcall))` on Linux,
   `__cdecl` on Windows headers) is not reproduced. bcc prints types from
   canonical nodes today and already omits these; this note keeps that as
   a known difference rather than adding sugar to `TypeId`.

## Rules

**Compatibility and composite (C99 §6.2.7p1,3; §6.7.5.3p15).** In
`composite_with_alignment`'s `(Function, Function)` arm, different
`convention`s return `None` before comparing parameters; `Work::Function`
carries the convention into the rebuilt node. That alone gives Clang's
assignment and initialization errors (through the existing
`pointer_conversion_violation` → `IncompatibleFunctionPointerTypes`), the
deeper-pointer `-Wincompatible-pointer-types`, `-Wpointer-type-mismatch`
with a `void *` result in `?:`, `-Wcompare-distinct-pointer-types`,
`_Generic` selection and duplicate-association errors,
`__builtin_types_compatible_p`, and "redeclaration of 'fp' with a different
type" for objects, with no change at those 53 call sites. The GCC identity
gets GCC's texts from the same sites.

**Function redeclaration.** In `bind`, before the `composite` test, under
Clang's identity:

- new declaration writes no convention → take the previous one (rebuild
  the new type with the old `convention`, then the usual composite);
- writes one, previous declared none and the effective conventions differ
  → "function declared '{new}' here was previously declared without
  calling convention", note "previous declaration is here" at the previous
  name;
- writes one and the previous has a different effective convention →
  "function declared '{new}' here was previously declared '{old}'", where a
  convention that maps to `Default` is named `cdecl`.

The error is at the new declaration's name (column of the identifier).
Under GCC's identity there is no inheritance: different conventions fail
composite and give the existing "conflicting types" error; GCC prints both
types without the attribute (`int(int)`), so `type_spelling(.., gcc=true)`
must not print a convention on a bare function type.

**Casts.** Allowed. Under Clang's identity, add `-Wcast-calling-convention`
(on by default) for a cast whose operand, through parentheses and `&`,
names a function with `Default` convention and whose target is a pointer to
a function with a non-default one: "cast between incompatible calling
conventions 'cdecl' and '{to}'; calls through this pointer may abort at
runtime", note "consider defining '{name}' with the '{to}' calling
convention" at the function's name. Optional; it is the smallest piece and
can be a follow-up.

**musttail.** In `finish_musttail`, after the variadic check and before
`signature_mismatch`: if caller and callee conventions differ, "cannot
perform a tail call to function '{callee}' because it uses an incompatible
calling convention", note "target function has calling convention {callee}
(expected {caller})" at the start of the callee's declaration, note "tail
call required by 'clang::musttail' attribute here". `Default` prints as
`cdecl`. Through a pointer the callee's name is the pointer variable's.

**Printing (`type_spelling`).** Clang: append
` __attribute__((name))` after the function's complete declarator text;
for `preserve_*` prefix `__attribute__((name)) ` to the whole type, with
one extra space when the function is behind a pointer; `IntelOclBicc`
prints `inteloclbicc`. GCC: put `__attribute__((name)) ` before the
innermost `*` of a pointer to the function; nothing on a bare function
type. Musttail and redeclaration texts use the bare names (`vectorcall`,
`cdecl`), not the attribute form.

## Per-identity and per-target differences

| | Clang identity | GCC identity (x86-64 Linux) |
| --- | --- | --- |
| Distinct set | `applied_convention` under Clang's identity, and `device_kernel` everywhere | `applied_convention` under GCC's: `ms_abi`, `no_callee_saved_registers` |
| `no_callee_saved_registers` | plain type (unknown attribute) | distinct |
| Redeclaration without convention | inherits | conflicting types |
| Pointer conversion | `-Wincompatible-function-pointer-types` permerror | `-Wincompatible-pointer-types`, error (GCC 14) |
| Cast warning | `-Wcast-calling-convention` from a default-convention function | none |
| Type text | suffix (prefix for `preserve_*`) | inside the pointer declarator |

GCC on Windows is unmeasured (`applied_convention` returns `None`); treat
`None` as `Default`, which is today's behaviour, and record the gap.

## Test plan

- Goldens under `tests/fixtures/diagnostics/`, byte-identical to Clang 23
  (and GCC 14 for the GCC identity), one per behaviour above, each on
  `x86_64-unknown-linux-gnu` and `x86_64-pc-windows-msvc`, from the probe
  shapes above (assignment for `vectorcall`, `ms_abi`/`sysv_abi` swapped per
  target, `preserve_most` for the prefix printing, `intel_ocl_bicc` for its
  spelling; the conditional and equality; redeclaration; `musttail`; casts;
  placement). Include a "same type" golden:
  `stdcall`, `cdecl`, `sysv_abi` on Linux and `ms_abi` on Windows must stay
  silent, and `_Generic` with both associations must give the duplicate
  association error.
- The review's `dk-fnptr.c` (a `device_kernel` function assigned to a
  plain pointer and tail-called with `[[clang::musttail]]`) on Linux, Windows and `wasm32-unknown-unknown`: Clang exits 1 on all
  three (the initialization error everywhere; the musttail error on
  x86-64; on wasm32 the unknown-attribute warning instead).
- Semantic unit tests: `composite` of two functions differing only in
  convention is `None`; composite keeps the convention; the default-mapped
  conventions intern to the plain `TypeId`; `_Generic` and
  `__builtin_types_compatible_p` values of the measured probe (2,1,1,0,1,0, and
  `sizeof(int[_Generic(conv, int (*)(int): 1, cfn *: 2)])` = 8).
- `tests/integration/calling_conventions.rs` stays green: units with an
  applied convention are still refused by name, and the rest compile as
  before. Add a link test where the same function is declared plain in one
  unit and `cdecl`/`sysv_abi` in another on Linux (and `ms_abi`/`__cdecl`
  on Windows) to show the default-mapped conventions still link and run.
- Survey: recompile the Windows SDK and glibc header smoke tests; `__cdecl`
  and `__stdcall` are everywhere in Windows headers and must still map to
  `Default`.

## Out of scope

Lowering any convention; attributed-type sugar for printing written but
non-distinct conventions; Clang's "variadic function cannot use vectorcall
calling convention" and "function with no prototype cannot use the
vectorcall calling convention" (separate, small, and independent of type
identity); GCC on Windows. Update the open item in `language-standards.md`
and the "Not modeled" sentence of its calling-convention row when this
lands.
