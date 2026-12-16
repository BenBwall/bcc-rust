Research date: 2026-12-15.

The third round of generated differential testing, after
[the first](gcc-identity-optimizer-sweep-2026-12-13.md) and
[the second](differential-sweep-2026-12-14.md). Since the second round
(#520) these merged, each tested by its own generator in isolation:
dynamic rounding modes and `FENV_ACCESS` regions (#523), C23 `FENV_ROUND`
with `set_rounding` brackets and mode-correct `__float128` and `_Float16`
in the interpreter (#525), `-fexceptions` for C with `try`, `landing_pad`
and `resume` on the LLVM arm and the interpreter (#526), the unwind-table
options (#524), structure results as sibling calls and packed-atomic
read-modify-write (#522), `-funsigned-bitfields`, atomic complex objects
(#519), `__builtin_call_with_static_chain`, C2y complex `++`, flexible-array
designators, two optimizer folds (#518) and object sizes with `alloc_size`
(#516). This round generates programs that combine them.

The compiler is the **dev-profile** binary of `main` at `4118aaf06` (after
#525), frozen as `bcc-main` in the scratch directory; later runs use the
same with this branch's fixes, as each run says. Host: Linux 6.8.0 x86-64,
glibc 2.43, 8 CPUs shared with other agents' builds and runs; the
references are the host `gcc` 13.3.0, GCC 14.2's `cc1` (assembled and
linked by the host `gcc`) and the pinned Clang 23.1.5
(`toolchains/llvm-23.1.5`), each at `-O0` and `-O2`.

**Four bcc bugs found and fixed**, each where two of the new features
meet: a library call computed in a constant rounding mode in a cleanup's
scope under `-fexceptions` made lowering panic (#525 merged onto #526); the
native back end's object lost libatomic when the driver linked it in a
second step (`-lm` beside a packed atomic, old, made common by #522);
complex `*` and `/` computed in the dynamic mode in a `FENV_ROUND` scope
(#525); and the `__sync` compare-and-swap builtins on a packed member made
lowering panic or the native back end refuse them (#522). Beyond those,
**no disagreement between bcc's arms, no miscompile and no other panic,
internal error, verifier failure or LLVM abort** in 21,450 composed
programs (thirteen runs, both identities, every arm), and the
regression pass of the earlier generators found nothing new. The other
differences are GCC's (an internal compiler error at `-O0` in 108
programs, a checksum at `-O2` in one, the known `va_arg` crash in one) or
Clang's (a static initializer it cannot fold).

**After #527** (native landing pads, merged into this branch afterwards),
a fifth finding: the native back end's direct object writer had no
encoding for the MXCSR store and load of a `FENV_ROUND` bracket, so
`--native-object` refused every unit with one, and with #527 every such
unit with cleanups too. Fixed, with a test that runs a sample of every
machine instruction variant through the emitter and the direct writer
against the pinned Clang's assembler. A rerun of 6,950 composed programs
with the native arms in both output forms (most with landing pads now),
`unwind_differential.py` on its sixteen arms and `rounding_differential.py`
with the direct-object arms found nothing else of bcc's
("Native landing pads", below).

## Regression pass

On `main`'s binary, before any change of this branch:

| Generator | Seeds | Arms | Result |
| --- | --- | --- | --- |
| first round's shapes (`gcc_identity_differential.py`, default shapes) | 1-3,000 | reference, I1, A0-A3, B0, B1 under the GCC identity (3,000) and the Clang identity (1,653: those without `hardbool` or `_FloatN`), `--emit=ir --opt=bcc`, GCC 13.3 (1,644) and 14.2 (2,142) at `-O0` and `-O2` | no finding of bcc's; GCC 14.2 at `-O2` miscompiles the floating comparisons of seeds 403, 914, 1058, 1561, 1800 and 1863 and GCC raises invalid for `!=` under `-fsignaling-nans` in seed 1983, the programs and causes of the 14 December record |
| `--shapes r2` | 1-3,000 | the same arms under the Clang identity (2,806: without decimal types) and the GCC identity (3,000), the LLVM levels with and without `--opt=bcc` on every tenth (300), WebAssembly W0 and W1 under Node (1,289: 791 against the reference, 498 against each other), Clang 23.1.5 (2,806), GCC 13.3 (2,317) and 14.2 (3,000) | no finding of any kind |
| `tail_call_differential.py` | 1-60 `--deep`, 1,000-1,299, 1-200 `--family struct-result` | B0, B1, B1 with `-fstack-protector-all`, A0, A1 | all 560 pass on every arm; 61 programs with `musttail`, none refused; the deep mutual recursion completes on all five arms; the native arms made 492 jumps and kept 588 calls in the first two families and 513 and 87 in the third, and 171 of the 200 structure callers forward their result (the 14 December record's numbers); the host GCC agrees on all 200 |
| `rounding_differential.py --access round,pragma,option --extended` | 1-6, 300 cases, both identities | I0, I1, A0, A1, A2, A3, B0, B1 | 36 programs, 43,200 lines, no disagreement among the eight arms; the `round` lines under the Clang identity match the 14 December record's categories exactly (6,537 both references, 182 Clang's only, 277 Clang's where GCC's levels differ, 176 GCC's only, 28 neither); Clang's own build of the pragma programs differs on 669 of 7,200 (the record counted 682; Clang's build is not an oracle, and bcc's arms agree) |
| `rounding_differential.py --types f128,f16 --access pragma,option` | 1-6, 300 cases | the same | 24 programs, 28,800 lines, no disagreement; 28,304 both, 140, 132, 208, 16, as recorded |
| `--types f128,f16,bf16` | 1-4, 300 cases | the same (no LLVM arm with `__bf16`) | 16 programs, 19,200 lines, no disagreement; 19,024 GCC's at both levels, 176 the recorded GCC level and flag differences |
| `unwind_differential.py` (pinned Clang as an oracle) | 1-2,200 | A0, A1, A2, A3, A1 under the GCC identity, A0 with `-fstack-protector-all`, I0, I1 | all 2,200 pass on all eight arms; GCC 13.3 and Clang 23.1.5 at `-O0` and `-O2` all agree |

So no regression since the second round, in bcc or in the feature
generators' own results.

## The generator

`scripts/gcc_identity_differential.py --shapes r3` (`ComposeGenerator`;
unit tests in `scripts/test_gcc_identity_differential.py`,
`RoundThreeTests`) writes one deterministic, UB-free program per seed. A
program is two to four blocks, each a tree whose leaves are fragments and
whose inner nodes wrap the statements below them; the tree is up to four
levels deep.

| Fragment | What it does |
| --- | --- |
| `fenv` | one to four floating operations in `float`, `double` or x87 `long double` on `volatile` operands of every class (exact, inexact, tiny, huge, signed zero; NaN and infinity in comparisons): `+ - * /`, compound assignment, constant operands, conversions among the floating types and from 64-bit integers, `sqrt`, `rint`, `nearbyint`, `fma`, `sqrtf`, `rintf`, comparisons, an `_Atomic` compound assignment, and a `static const` initializer; each with `feclearexcept` before and `fetestexcept` after, in an `FENV_ACCESS ON` block (opened by the fragment where no enclosing block has one), often after `fesetround` of a random mode and sometimes under its own `FENV_ROUND` |
| `throw` | a chain of zero to three functions (plain, `static`, `static inline`, `always_inline`, sometimes variadic, sometimes under `FENV_ROUND`), each with cleanup variables of `int`, a structure and a `malloc`ed pointer, a variable length array, a loop whose second turn makes the call, ending in a call of `thrower`, which runs `_Unwind_ForcedUnwind` when a bit of the inputs says so |
| `tail` | a caller that returns its callee's result: `int`/`long long`/`double` arguments, a 12-byte or 32-byte structure result (directly, in parentheses, through a `volatile` function pointer), or a variadic callee; `[[clang::musttail]]` under `__clang__` for most, the caller sometimes under `FENV_ROUND` |
| `objsize` | `__builtin_object_size` and `__builtin_dynamic_object_size` in all four modes of a pointer into `malloc (n)`, a `noinline` function with `alloc_size (1)` or `alloc_size (1, 2)` (run-time or constant size), a VLA or a structure member array, the allocation sometimes held by a cleanup that frees it |
| `atomic` | an `_Atomic` scalar or a packed member (`unsigned char` to `unsigned long long`) through compound assignment, `++`/`--`, `<stdatomic.h>` fetch operations and exchange; `__atomic` builtins and (from version 8) the legacy `__sync` builtins, compare-and-swap included, on a plain packed member; an `_Atomic (double _Complex)` and a packed `_Atomic (float _Complex)` updated by `+=`, `-=`, `*=` and `++` |
| `section` | one of the second round's sections: aggregate, union, bit-field, initializer, complex, `_BitInt`, vector, atomic, `setjmp`, computed `goto` and `switch`, recursion, misc, memory, loops, conversion |
| `jump` | `break` or `continue` of an enclosing loop, by name under C2y |

| Wrapper | What it puts around the statements below |
| --- | --- |
| cleanup | a block with a cleanup variable (`int`, a structure, a `malloc`ed pointer) |
| round | a block starting with `#pragma STDC FENV_ROUND` of a random direction, `FE_DYNAMIC` included |
| access | a block starting with `#pragma STDC FENV_ACCESS ON` (or `OFF`), sometimes with `FENV_ROUND` |
| restore | a block that saves the mode in a cleanup variable whose cleanup calls `fesetround` with it, then sets another mode |
| inline | a `static inline`, `always_inline` or `static` function holding the statements (sometimes under `FENV_ACCESS` or `FENV_ROUND`), called half the time inside a cleanup scope, so that under `-fexceptions` the inliner meets a guarded call |
| loop | a `for` loop, named under C2y, that `jump` leaves may break or continue |
| tail | the callee of a `tail` fragment |
| guard | a `setjmp` on a stack of catchers around a `noinline` function whose cleanup arms the catcher, with a `throw` leaf in most; the stop function `longjmp`s back once the armed guard's frame has run its cleanups |

Code that may run in a mode other than to nearest (under `restore`, in a
`FENV_ROUND` scope) computes no floating value outside `fenv` fragments:
only the second round's integer sections, object sizes, integer atomics
and the integer `tail` shapes go there, so no fold an arm makes or skips
changes the checksum.

Three hashes keep the comparisons apart. The `checksum` line (and the exit
status, `h % 97`) holds what every compiler computes alike, including the
order in which cleanups ran; the `fenv` line holds the results computed in
a mode other than the default and the flags, which only bcc's arms under
one identity compare (Clang does not switch modes for `FENV_ROUND`, GCC
ignores `FENV_ACCESS`, and bcc's GCC identity ignores `FENV_ROUND` as GCC
does); and each `objsize ID MODE ANSWER WHOLE SUB` line gives an object
size beside the bytes really left in the object and in the subobject,
which the runner checks against the contract (modes 0 and 1 answer at
least that or `(size_t) -1`, modes 2 and 3 at most that or 0) and compares
exactly among the arms that share an optimizer setting: how precise an
answer is depends on what ran before the queries were answered (a pointer
still in a stack slot without `--opt=bcc` is unknown), as in GCC. The
directions in `FENV_ROUND` stay identifiers: the programs declare
`fesetround` and the rest and glibc's x86-64 constants themselves instead
of including `<fenv.h>`. bcc links libm itself, so only the reference
compilers get `-lm`.

Options: `-fexceptions` in 55% of the programs (always where a guard
unwinds), and one of none, `-fstack-protector-strong`, `-fPIC`,
`-fno-optimize-sibling-calls`, `-fwrapv`, `-g`, from version 7 the
unwind-table options (`-fno-asynchronous-unwind-tables`, with
`-fno-unwind-tables` or after `-funwind-tables`) and
`-funsigned-bitfields` (whose programs skip the comparison between the
identities: only GCC's honours it); `-std=gnu2y` with named loops,
`-std=gnu23` with `_BitInt`. The GCC identity gets `-frounding-math` in
every program with a `fenv` fragment, since it ignores `FENV_ACCESS`.

**Oracle.** As in the second round: bcc's interpreter without the
optimizer is the reference under each identity; I1, A0, A1, A2, A3, B0 and
B1 must print the same and exit with the same status, and in runs D and F
every tenth program adds `--llvm-opt=O1`, `O3`, `Os`, `Oz` and `Og`, each
with and without `--opt=bcc`. The two identities' references must agree on
the checksum; Clang 23 at `-O0` and `-O2` with the Clang identity's, and
GCC 13.3 (without `_BitInt` or C2y) and GCC 14.2 (without C2y) at `-O0` and
`-O2` with the GCC identity's. Until #527 the native back end refused a
program with landing blocks by name; such refusals were counted, not
findings. The
WebAssembly arms are not part of this round (no `<fenv.h>`, no landing
pads).

## Findings

### Fixed: a library call in a constant mode's bracket was guarded

Under `-fexceptions`, a call of `rint`, `fma`, `nearbyint` (or, under
`-fno-math-errno`, `sqrt` and the rest of Clang's list) in a `FENV_ROUND`
scope and in a cleanup's scope ended its block with `try` after the
bracket's `restore_rounding`, which the verifier refuses: nothing may come
between a guarded call and `try`. Lowering panicked on every arm:

```c
/* bcc -fexceptions (any arm, Clang identity): "lowering produced invalid
   IR: @f, inst8: invalid unwind edge: an instruction between the guarded
   call and `try` may unwind or is not allowed before ABI lowering". */
double rint (double);
static void cl (int *p) { (void) p; }
double f (double a)
{
#pragma STDC FENV_ROUND FE_UPWARD
  int c __attribute__ ((cleanup (cl))) = 3;
  return rint (a);
}
```

The first run (A, `main`'s binary) met it in 119 of 2,350 programs (and
version 8 on `main` in 3 of 150), and the
hand-written probe of the brief's first combination (an inlined function
with a `FENV_ROUND` scope called in a cleanup scope) met it at once. It
came with the merge of #525 onto #526 (`4118aaf06`): #526's binary guards
the call but has no bracket, #525's brackets it but makes no landing
blocks. Both GCC and Clang know these functions as builtins that do not
unwind (Clang's call is `call @llvm.rint.f64`, and without builtins an
`invoke`; GCC calls `rint` outside its call-site table), and lowering
brackets exactly the C library's function by its standard name with
builtins on, so the fix (`3db4d7b82`) gives a bracketed call no `try`.
Tests: `lowering::tests::exceptions::a_call_in_a_constant_rounding_bracket_is_not_guarded`
and `c_exceptions::tests::a_rounded_library_call_in_a_cleanup_scope_unwinds_on_every_arm`,
which unwinds by force through such a function on the five LLVM arms and
the interpreter with and without `--opt=bcc` (the GCC identity, which
ignores the pragma, rounding to even). The 119 programs, run again with
the fixed binary, gave no finding of bcc's.

### Fixed: the native back end's object linked later lost libatomic

With a library or a second input on the command line (`-lm`, say), the
driver compiles to an object and links in a second step, and it added
`-latomic` there only for the LLVM back end; a native object whose listing
calls libatomic (a packed or 16-byte atomic, which #522 sends through
libatomic's generic routines on every back end) then failed to link:

```text
$ bcc --backend=native atomic_packed.c -lm -o x
ld.lld: error: undefined symbol: __atomic_compare_exchange
```

The pilot runs met it in every program with a packed atomic, since the
generator then passed `-lm` to every arm; the one-step link (without
`-lm`) was right. It dates from the driver's stages (`dc5edbe21`,
2026-10-26), which recorded the need for the LLVM back end alone, and #522
made it common. Fixed in `daa85a254`: the native branch records the need
from its listing, as the one-step link reads it. Tests:
`backend::native::tests::selection::wide_and_buffer_atomics_call_libatomic`
checks the listing's answer, and
`atomic_compound::tests::under_aligned_objects_match_clang_under_every_identity`
links the packed-atomic fixture with `-lm` on the native back end and at
`-O0`. The generator passes `-lm` only to GCC and Clang (bcc links libm
itself), so that the finding does not hide the native arms.

### Fixed: complex `*` and `/` ignored a constant rounding mode

In a `FENV_ROUND` scope, complex multiplication and division call libgcc's
`__muldc3` and its relatives, which compute in the mode installed; lowering
called them outside any bracket, so they computed in the dynamic mode,
while C23 rounds every operator in the scope in the constant mode
(§7.6.2p4) and bcc's other operations there do:

```c
/* Upward, every bcc arm printed the to-nearest bits -0x1.69d0369d0369dp-3
   0x1.5c28f5c28f5c2p-3; __muldc3 called after fesetround (FE_UPWARD)
   gives -0x1.69d0369d0369cp-3 0x1.5c28f5c28f5c3p-3. */
double _Complex product (double _Complex a, double _Complex b)
{
#pragma STDC FENV_ROUND FE_UPWARD
  return a * b;
}
```

A probe of the brief's combinations found it (atomic complex values under
`FENV_ROUND`); the generator keeps complex arithmetic out of code that may
run in another mode, since the interpreter computes these routines only to
nearest. Present since #525. Fixed in `2fc8baa94` (with `901071aba`): the
call runs bracketed like an instruction that rounds; the interpreter now
refuses such a program by name ("a complex arithmetic or math routine in a
rounding mode other than to nearest"), as it refuses the routines in a
dynamic mode. Clang 23 marks its inline product `round.upward` but installs
no mode, so its code computes in the dynamic mode, as bcc's did. Tests:
`lowering::tests::complex::complex_products_and_quotients_run_in_a_constant_mode`,
`fenv_round::tests::rounding_operations_and_clangs_calls_run_bracketed`
(the IR) and `fenv_round::tests::complex_products_and_quotients_run_in_the_constant_mode`,
which compares the six compiled arms with `__muldc3` and `__divdc3` called
after `fesetround` (glibc 2.43 and GCC 13's libgcc) and checks the
interpreter's refusal.

### Fixed: the `__sync` compare-and-swap builtins on a packed member

#522 sends an operation on an object below the alignment of its size to
libatomic's generic routines. There, `__sync_bool_compare_and_swap` passed
its expected value where the byte compare-exchange takes the address of a
buffer, and the verifier refused it (a panic in lowering on every arm);
`__sync_val_compare_and_swap` was not sent at all and stayed a scalar
operation that the native back end refuses by name:

```c
/* bcc (any arm): "lowering produced invalid IR: @f, inst8: operand 1 is
   i32, expected ptr"; Clang 23 calls __atomic_compare_exchange. */
struct __attribute__ ((packed)) P { char c; unsigned p; } pk;
int f (void) { return __sync_bool_compare_and_swap (&pk.p, 102, 7); }
```

A probe of #522's builtins found it; version 8 of the generator, which
adds the `__sync` builtins on packed members, then met it in 67 of 150
programs on `main` (run `v8main`). #519's binary lowers both to a scalar
compare-exchange; #522 introduced the panic. Fixed in `d499f4052`: both
compare from a buffer that holds the expected value and ends holding the
value the object had, which `__sync_val_compare_and_swap` returns. Tests:
`lowering::tests::complex::legacy_compare_and_swap_of_a_packed_member_compares_a_value`
(the lowered module run in the interpreter) and the packed-atomic fixture,
which now calls both on a packed `unsigned long long` and `int` and is
compared with Clang 23 on every back end under both identities. The same
150 seeds with the fixed binary gave no finding of bcc's.

### Fixed: the direct object writer could not encode `stmxcsr` and `ldmxcsr`

A `FENV_ROUND` bracket saves and loads MXCSR and the x87 control word
(`stmxcsr`, `ldmxcsr`, `fnstcw`, `fldcw`, #525). The native back end's
direct object writer, which Linux uses under `--native-object` and the
Windows targets by default (falling back to the assembler when it refuses),
knew the x87 pair but not the MXCSR one, and stopped with "native object
emission: missing instruction width":

```text
$ printf 'int f(double *p){\n#pragma STDC FENV_ROUND FE_UPWARD\n *p /= 3.0; return 0; }\n' > r.c
$ bcc --backend=native --native-object -c r.c
error: cannot build `r.o`: native object emission: missing instruction width
```

Present since #525 on `main` too; #527's test arm
(`c_exceptions::tests::a_rounded_library_call_in_a_cleanup_scope_unwinds_on_every_arm`
with `--backend=native --native-object`) met it on the merged tree, and the
first round of this sweep never ran the direct writer. Fixed in
`d3465e56d` (with `c18749078`): `0F AE /3` and `0F AE /2` (SDM Vol. 2B,
"STMXCSR", "LDMXCSR"), in a table of the memory-only x87 and MXCSR forms.
Tests: `backend::native::tests::object::every_instruction_form_encodes_as_the_assembler_does`
emits the operand table's samples of every `MInst` variant (the table
names each variant in a `match`, so a new variant does not compile until
it has samples), one function each, and requires the direct object to
equal the pinned Clang's; it leaves out inline assembly (refused by the
direct writer by name) and forms the selector never makes (a
multiplication by an immediate in two-operand form, VEX.256 forms of the
16-byte scalar, AES and carry-less multiplication intrinsics, and VEX
scalar square roots), and the first run of it also listed `stmxcsr` and
`ldmxcsr` as the only reachable forms without an encoding.
`backend::native::tests::landing_pads::direct_objects_with_rounding_brackets_and_landing_pads_equal_the_assemblers`
compares a unit with cleanups, a `FENV_ROUND` scope, a bracketed `rint` and
an x87 division in all five code option sets. `rounding_differential.py`
now has direct-object arms too (`B0-obj`, `B1-obj`).

### Noted, not changed

- Under the Clang identity a mode 1 or 3 object size asked in an
  `always_inline` wrapper of a pointer that names no subobject (`p + 3` of
  a `malloc`ed or `alloc_size` block, or an argument passed on by a second
  wrapper) is unknown, where Clang 23 at `-O2` gives the whole object's
  bytes; of a member (`&s.a[2]`) bcc gives the member's bytes where Clang
  gives the object's (mode 1) or 0 (mode 3). Every answer is sound, and
  `middle-end.md` ("Object sizes") describes the hints that produce them;
  the GCC identity matched GCC 14.2 at `-O2` on the same probe.
- `musttail` on `__builtin_call_with_static_chain` is refused by both
  compilers, with different words: bcc says the attribute "requires that
  both caller and callee functions have a prototype", Clang 23 that the
  builtin's signature is incompatible with the caller's.

### GCC's and Clang's, not bcc's

- **GCC 13.3 and 14.2 at `-O0` stop with an internal compiler error** "in
  `expand_builtin_eh_common`, at except.cc:2084" on some programs with
  cleanups under `-fexceptions` (108 programs over all runs, for example
  seeds 143, 528 and 600 of run A; GCC 14 in all of them, GCC 13, which
  runs only the programs without `_BitInt` or named loops, in 72).
  `-O2` compiles them. Not reduced: each part of the function GCC names
  compiles on its own, and the line-based reducer could not keep the
  program free of undefined behaviour. The comparison with GCC is lost for
  those programs; every bcc arm and Clang agreed on them.
- **GCC 13.3 and 14.2 at `-O2` print another checksum for seed 11161** (run
  B), where GCC at `-O0`, Clang 23.1.5 at `-O0` and `-O2` and every bcc arm
  agree. The difference follows a forced unwind out of a guard whose
  frames hold `cleanup` variables, `musttail` callers and a mode restored by
  a cleanup, ended by `longjmp` from the stop function; it goes away with
  `-fno-ipa-reference`, `-fno-tree-fre`, `-fno-tree-dse` or `-fno-inline`,
  or when anything is added to `mix` (a trace) or the cleanup functions
  (`printf`), and under `-fsanitize=undefined`. Clang's
  `-fsanitize=undefined,address` find nothing in the program but the
  exception objects it deliberately never frees. Not reduced (a reducer
  without an undefined-behaviour guard drifts into programs whose
  functions return nothing); GCC's interprocedural tracking of the static
  `h` across the `longjmp` out of the unwinder is the likely culprit.
- **GCC 14.2 at `-O2` crashes reading a 16-byte-aligned structure with
  `va_arg`** in seed 121139 (run L; `movdqa` from the register save area in
  the second round's aggregate reader), the crash the 14 December record
  reduced.
- **LLVM 23 at `-O2` takes more than ten minutes** on seed 210,562 of the
  native rerun, for bcc's A2 arm and for Clang 23.1.5 alike (killed at
  600 s each); `-O0`, bcc's optimizer before LLVM's (A3) and the
  interpreter finish at once. It needs a `FENV_ROUND` scope around a call
  in a cleanup scope, the `tc2` tail-call caller and `-fexceptions`
  together; any one removed compiles in under a second.
- **Clang 23.1.5 refuses** `static const double sc = -0.0 / -0.0;` (and
  other static initializers whose quotient is a NaN) with "cannot compile
  this constant l-value expression yet" (16 programs of run A, before the
  generator kept such initializers finite); GCC and bcc fold them.

### The generator's own

Before and during the runs: GCC's code for a misaligned 16-byte atomic
(`_Atomic (double _Complex)` in a packed structure) crashes in libatomic's
`cmpxchg16b`, so the packed complex member is a `float _Complex`; `__atomic`
builtins on an `_Atomic` object are refused by Clang (they take a plain
one); a NaN or a division by zero in a static initializer (above); the
first pilots compared exact object sizes between arms with and without
`--opt=bcc`, which legitimately differ, and fed `-lm` to bcc's arms, which
hid the native ones behind the libatomic finding; the first round's
object-size check misread the new `objsize` lines; the runner took a
refusal's message from the first line naming one, which for
`-funsigned-bitfields` under the Clang identity is the driver's warning
(those "refusals" in runs D and E are the native back end's landing-pad
refusals); and too few guards saw an unwind until version 5 put a throw at
the end of most of them (in a sample of 40 seeds, 6 of the 16 programs
with a guard unwound at run time before, 9 after).

## Counts

| Run | Seeds (completed) | Generator | Binary | Programs |
| --- | --- | --- | --- | --- |
| A | 1-2,350 | version 3 | `main` | 2,350 |
| B | 10,001-11,550 | version 5 (unwinds in most guards) | `main` with the first two fixes (`3db4d7b82`, `daa85a254`) | 1,550 |
| C | 20,001-21,650 | version 6 | and the third (`2fc8baa94`) | 1,650 |
| D | 30,001-31,700 | version 7 (unwind-table options, `-funsigned-bitfields`), LLVM levels on every tenth | the same | 1,700 |
| E | 40,001-42,100 | version 7 | the same | 2,100 |
| v8 on `main` | 50,001-50,150 | version 8 (`__sync` builtins) | `main` | 150 |
| F-L | 60,001-61,650, 70,001-71,850, 80,001-81,600, 90,001-91,650, 100,001-101,900, 110,001-111,850, 120,001-121,450 (F with LLVM levels on every tenth) | version 8 | all four fixes (`d499f4052`) | 11,950 |
| confirmations | the 119 crashing seeds of A; 50,001-50,150 | versions 3 and 8 | all fixes | 269 |
| pilots | 1-6, 1-8, two of version 7 | versions 1, 2 and 7 | #526's branch, `main`, the fixes | 16 |

Each chunk ran until its time limit; each counts only the seeds before its
last progress line (every 50 programs), all of which finished. Version 8 is
`scripts/gcc_identity_differential.py` as committed; the earlier versions
differ in the generator's own corrections listed above.

Programs per arm, runs A to L (21,450 programs; seeds 50,001-50,150 counted
once, on `main`). Where the reference crashed (findings 1 and 4: under the
Clang identity in 119 programs of run A and 70 of the version 8 programs
on `main`, 3 of those finding 1; under the GCC identity in 67 of them), no
other arm and no reference compiler ran for that identity until the
confirmations:

| Arm | Clang identity (default) | GCC identity |
| --- | --- | --- |
| reference (`--interpret`) | 21,450 (189 crashed) | 21,450 (67 crashed) |
| I1, A0, A1, A2, A3 | 21,261 each | 21,383 each |
| B0, B1 | 21,261 each, of which 11,292 and 11,264 refused by name (landing pads) | 21,383 each, of which 11,413 and 11,385 refused |
| `--llvm-opt=O1`, `O3`, `Os`, `Oz`, `Og`, each with and without `--opt=bcc` | 335 each | 335 each |
| Clang 23.1.5 `-O0`, `-O2` | 21,261 each | - |
| GCC 13.3 `-O0`, `-O2` | - | 11,422 each (without `_BitInt` or named loops) |
| GCC 14.2 `-O0`, `-O2` | - | 14,801 each (without named loops) |

What the programs contain (a program draws several):
`fenv` fragments 21,302, `FENV_ROUND` 20,474, `FENV_ACCESS` blocks 13,374,
`restore` 13,313, cleanups 20,840, `-fexceptions` 11,776, guards 8,361 and
`throw` chains 7,477 (in a sample of 40 programs, about half of those
with a guard unwound at run time), tail calls 19,357 and `musttail`
16,030, `static inline` wrappers 16,008, object sizes 19,219, atomics
20,505 (packed members 15,990), complex values 11,608, named loops 6,608,
`_BitInt` 5,334, `-funsigned-bitfields` 753, and the second round's
sections 1,906 (initializer) to 6,171 (computed `goto` and `switch`)
each.

### Refusals by kind

- Before #527 the native back end refused every program with landing
  blocks, by name ("the native back end does not emit landing pads yet;
  use the LLVM back end"): 53% of the programs on B0 and B1 in runs A to
  L. On the merged tree it refuses none of them (below).
- On `main`, the native back end refused `__sync_val_compare_and_swap` on
  a packed member ("an atomic access of 4 bytes aligned to only 1", and of
  2 and 8 bytes) in 9 of the 150 version 8 programs: finding 4, fixed.
- The interpreter refused nothing in the runs. In a pilot it refused a
  complex product in a dynamic mode other than to nearest ("a complex
  arithmetic or math routine in a rounding mode other than to nearest"),
  documented; the generator keeps complex arithmetic out of such code, and
  since finding 3 the interpreter refuses such a product in a constant
  mode too.
- Combinations that each feature documents as refused stay out of the
  programs: `musttail` on a call a constant mode brackets, `musttail` in a
  cleanup's scope (refused as Clang refuses it), the flags after a
  `__float128`, `_Float16` or `__bf16` operation in the interpreter, the x87
  `long double` math functions in another mode in the interpreter, and
  `__bf16` in strict code on the LLVM back end.
- The WebAssembly back end was not run: it has no `<fenv.h>` and refuses
  landing pads by name.

## What the generator still does not cover

- The native back end's landing pads are exercised on ELF only (#527
  refuses them on Windows by name), and the direct writer's encodings are
  compared with Clang's assembler only for the instruction forms the
  operand table samples.
- `-fnon-call-exceptions` reaches code generation in few programs: lowering
  refuses most of them, since nearly every cleanup scope the generator
  writes reads through a pointer; no generated program traps.
- WebAssembly is not part of this round, and threads are not: the atomics
  run on one thread.
- Unwinding is only by `_Unwind_ForcedUnwind` ended by `longjmp` from the
  stop function; `exit` from a stop function or a cleanup and
  `_Unwind_RaiseException` are left to `unwind_differential.py`, and a
  cleanup function that itself unwinds is not generated.
- The rounded results and flags (the `fenv` line) are compared among bcc's
  arms only: no reference compiler implements `FENV_ROUND`'s modes, and GCC
  ignores `FENV_ACCESS`. The GCC identity always has `-frounding-math`
  there, so its reading of block-level `FENV_ACCESS` pragmas (it ignores
  them) is not what decides its results.
- Complex arithmetic and the second round's floating sections stay out of
  code that may run in another mode, and `fenv` fragments compute in
  `float`, `double` and `long double` only (`__float128`, `_Float16` and
  `__bf16` in a mode are `rounding_differential.py --types`'s).
- Exact object sizes are compared only among arms with the same optimizer
  setting, and not with GCC's or Clang's (the Clang identity's precision
  differs from Clang 23's through `always_inline` wrappers, above).
- `__builtin_call_with_static_chain`, flexible-array designators and C2y
  complex `++` outside an atomic object were probed by hand, not generated;
  `-funsigned-bitfields` is in about 3.5% of the programs.
- `goto` out of a cleanup scope is left to the second round's sections and
  `unwind_differential.py`.

All scratch results are in `build/scratch.sweep3/`: `run-*/results.jsonl`
holds every program with a finding, skip or refusal and `run-*/s*/p.c`
their sources, `run-*/counts.json` the per-arm counts of the later runs
(`counts.py` rebuilds the earlier ones from the generator), `gen-r3v*.py`
the generator versions, `tally.py` the grouping of findings, `feat/` the
feature generators' summaries, `torture/` the GCC torture surveys and
`probe/` the hand-written probes and the reproducers above.

## Native landing pads (after #527)

`main` gained native landing pads (#527: `.gcc_except_table`, a `zPLR`
CIE, per-call call-site records in both output forms) and a restricted
`-fnon-call-exceptions` while this branch was open; `origin/main` was
merged in (`3d42b1dac`) and everything below ran on the merged tree with
finding 5 fixed (`7441cbaf7`, dev profile).

Generator version 9 (`--shapes r3`) adds `-fstack-protector-all` to 15% of
the programs and, under the GCC identity only, `-fnon-call-exceptions` to
a quarter of those with `-fexceptions` (Clang's driver ignores the option,
as bcc's Clang identity does). The runner gains the direct-object arms B2
(`--backend=native --native-object`) and B3 (with `--opt=bcc`), counts a
by-name refusal at the reference (lowering's, which every arm shares) and
on any arm, and compares as before.

| Run | Seeds | Programs |
| --- | --- | --- |
| N-A | 200,001-201,050 | 1,050 |
| N-B | 210,001-210,900 (LLVM levels on every tenth) | 900 |
| N-C | 220,001-221,050 | 1,050 |
| N-D | 230,001-231,350 | 1,350 |
| N-E | 240,001-241,350 | 1,350 |
| N-F | 250,001-251,250 | 1,250 |

| Arm | Clang identity | GCC identity |
| --- | --- | --- |
| reference | 6,950 | 6,950, of which 920 refused by name (below) |
| I1, A0, A1, A2, A3 | 6,950 each | 6,030 each (A2 and A3 refuse about 72 more) |
| B0, B1 (assembly), B2, B3 (direct object) | 6,950 each, none refused | 6,030 each, none refused |
| LLVM levels, each with and without `--opt=bcc` | 90 each | 75 each |
| Clang 23.1.5 `-O0`, `-O2` | 6,950 each | - |
| GCC 13.3, 14.2 `-O0`, `-O2` | - | 3,135 and 4,086 each |

3,850 of the programs use `-fexceptions` (now compiled by the native arms
too), 2,697 have a guard and 2,490 a throw chain; 6,629 a `FENV_ROUND`
scope, 5,175 packed atomics, 5,182 `musttail`, 6,193 object sizes, 5,152
inlinable wrappers, 1,043 `-fstack-protector-all`, 364 `-fPIC`, 1,012 an
unwind-table option. Every bcc arm agreed with the reference in every
program; the only differences are GCC's internal compiler error (20
programs) and the LLVM compile time above (seed 210,562).

`-fnon-call-exceptions` was in 992 programs under the GCC identity:
lowering refused 920 by name ("under -fnon-call-exceptions, an operation
that may trap (an access through a pointer, an integer division or
floating arithmetic) in the scope of a cleanup"), the documented rule; in
the 72 that compile, the LLVM arms with LLVM's IR optimizer on refuse the
option by name ("-fnon-call-exceptions needs LLVM's IR optimizer off
(--llvm-opt=O0) or --backend=native"), and every other arm, the native
ones included, agrees with the reference.

`unwind_differential.py` (seeds 1-2,200) on its sixteen arms, eight of
them native (B0, B1, both direct-object forms, `-fstack-protector-all`,
`-fPIC`, `-fno-pie`, the GCC identity): all 2,200 pass on every arm, and GCC
13.3 and Clang 23.1.5 at `-O0` and `-O2` agree. `rounding_differential.py
--access round,pragma,option --extended` (6 seeds) and `--types f128,f16
--access pragma,option` (6 seeds) with the direct-object arms: 60 programs,
72,000 lines, no disagreement among the ten arms (on the merged tree
before the fix the direct-object arms stop with "missing instruction
width" on a `round` program, as on seed 1's).

The torture survey on the merged tree before and after finding 5's fix
(interpreter with and without `--opt=bcc`, A0, A1, B0, B1, both
identities): no test changes its result, and the passing counts equal the
14 December survey's.

## Torture survey

Because the fixes change lowering and the native back end's link, GCC
15.2's c-torture `execute` tests (1,677) ran on `main`'s binary and on the
fixed one (`d499f4052`), on the interpreter with and without `--opt=bcc`,
A0, A1, B0 and B1, under both identities: no test changed its result on
any arm (Clang identity 1,539/1,538/1,588/1,581/1,588/1,582 passing,
GCC identity 1,622/1,621/1,673/1,666/1,674/1,668, as on 14 December).
