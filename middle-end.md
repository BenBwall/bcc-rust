# Middle end and back end plan

This document describes what comes after semantic analysis: an intermediate
representation (the bcc IR), the lowering from the analyzed syntax tree into it,
an optimizer over it, and back ends that turn it into machine code. It began as
the plan and specification for the first prototype, and all of its stages are
now implemented except where a section says otherwise. The sections up to
"Open questions" keep the plan's shape, with sections marked **Prototype**
describing what the first implementation covered; the dated sections after
them record later work and take precedence where the two differ.

The research behind the decisions lives in `docs/research/`:

- [middle-end-ir-designs.md](docs/research/middle-end-ir-designs.md) surveys
  LLVM IR, Cranelift, MLIR and ClangIR, GIMPLE, QBE, libFirm, sea of nodes and
  Rust MIR, and recommends the IR shape below.
- [front-end-lowering-readiness.md](docs/research/front-end-lowering-readiness.md)
  audits what semantic analysis retains for lowering and lists the gaps.
- [llvm-backend-integration.md](docs/research/llvm-backend-integration.md)
  compares ways to drive LLVM and checks them against the pinned toolchain.
- [optimizer-comparison-methodology.md](docs/research/optimizer-comparison-methodology.md)
  designs the experiments that compare our optimizer with LLVM's.
- [optimizer-gap-analysis.md](docs/research/optimizer-gap-analysis.md)
  measures the optimizer gap, introduces control arm N, and prioritizes missing
  transformations.
- [optimizer-performance-2026-10-14.md](docs/research/optimizer-performance-2026-10-14.md)
  adds seven benchmarks, measures `sroa`, `combine`, branch threading and
  join-aware GVN against LLVM, and ranks the transformations still missing.

## Goals

1. Compile C to native code through our own optimizer.
2. Compile the same programs through LLVM, so that LLVM's optimizer and ours can
   be compared on the same input with the same code generator.
3. Keep the repository's engineering rules: arena allocation only, explicit work
   stacks instead of native recursion, dense indices, and fast compilation.
4. Keep every stage testable on its own: a textual IR, a verifier, and an IR
   interpreter that serves as the reference semantics.

## Architecture

```text
 C source
   │  translation phases 1-7 (existing front end)
   ▼
 SemanticTranslationUnit<'tu>      typed syntax, bindings, conversions, layouts
   │  lowering (src/lowering)      Braun SSA construction, C rules made explicit
   ▼
 bcc IR, pre-ABI profile           aggregates by value at calls, va_arg as an op
   │  optimizer (src/optimizer)    fixed pipeline, verifier after every pass
   ▼
 bcc IR, pre-ABI profile (optimized)
   │  ABI lowering (src/abi)       per-target classification, sret/byval, va_arg
   ▼
 bcc IR, post-ABI profile          scalars and pointers only
   │
   ├──► LLVM back end (src/backend/llvm)        textual .ll → bundled clang
   ├──► interpreter (src/backend/interpreter)   reference semantics, test oracle
   ├──► native back end (src/backend/native)    x86-64 assembly → bundled clang,
   │                                            or objects encoded in process
   └──► WebAssembly back end (src/backend/wasm) wasm32 modules, linked with a
                                                bundled C runtime for WASI
```

One IR serves every stage. The analyzed syntax tree is already the C-aware high
level, so no second IR is introduced. The IR has two *verifier profiles* instead:
before ABI lowering, calls may pass and return aggregates by value; after it,
every value is a scalar or a pointer. Every back end consumes the post-ABI form,
so they see identical calling-convention decisions. The optimizer runs before ABI
lowering, where aggregate copies and calls are still visible as such; passes that
need post-ABI form can run after it later.

The driver (`pipeline::lower_translation_unit`) follows this order: it lowers,
optimizes when asked, and lowers the ABI for every back end, the interpreter
included. `--emit=ir` prints the pre-ABI module the optimizer worked on and
`--emit=ir-abi` the post-ABI one the back ends receive.

### Comparison arms

The LLVM back end exists as much for measurement as for code generation. The
arms below differ only in who optimizes; LLVM's code generator is shared
(details in the methodology note):

| Arm | Middle end | LLVM invocation | Question it answers |
| --- | --- | --- | --- |
| A0 | none | `default<O0>`, O0 machine | baseline |
| N | none | no IR passes, O2 machine | codegen-only control on unoptimized bcc IR |
| A1 | bcc pipeline | no IR passes, O2 machine | our optimizer alone, LLVM codegen |
| A2 | none | `default<O2>`, O2 machine | LLVM's optimizer alone on our IR |
| A3 | bcc pipeline | `default<O2>`, O2 machine | does our optimizer help or hurt LLVM |
| B0 | none | native back end | our code generator alone |
| B1 | bcc pipeline | native back end | our optimizer with our code generator |
| R | clang front end | `clang -O2 x.c` | reference ceiling |

A1/N isolates what our optimizer adds on top of LLVM's code generator;
N/A2 measures the work left to it. B1/A1 compares the two code generators on
the same optimized IR, and B1/B0 measures our optimizer with a code generator
that does not clean up after it. A ratio below 1 means the numerator arm is
faster.

`--llvm-codegen-only` skips `LLVMRunPasses` entirely while the target machine
keeps the selected optimization level. Otherwise LLVM-C runs the new pass
manager's `default<O0|O1|O2|O3>`. All arms share the same module construction,
target machine CPU/features, flags and ABI attributes. Access tags remain
unmapped until the IR has a TBAA descriptor table.

Lowering builds SSA for non-address-taken scalars directly (see below). Clang's
own front end instead emits every local as an `alloca` and lets LLVM's SROA
promote it. To show that the comparison is not skewed by that difference, the
lowering also offers a `memory` mode that keeps every local in a stack slot; A2
can then run on either form.

## The bcc IR

### Entities

All entities are `u32` newtypes indexing dense per-function or per-module
tables:

| Entity | Scope | Meaning |
| --- | --- | --- |
| `Value` | function | an SSA value: an instruction result or a block parameter |
| `Inst` | function | an instruction |
| `Block` | function | a basic block; the entry block's parameters are the function's parameters |
| `StackSlot` | function | a fixed-size, fixed-alignment region of the frame |
| `BlockLabel` | function | an address-taken block: a stable name `block_addr` and relocations use while passes renumber blocks |
| `FuncId` | module | a function, defined or declared |
| `GlobalId` | module | a global object, defined or declared |
| `SigId` | module | an interned call signature |

Stack-slot byte sizes are `u32`, so one slot can hold at most 4,294,967,295
bytes. Aggregate layout sizes remain `u64` in both IR profiles: wider layouts
can be verified and represented by LLVM's array types. ABI lowering currently
refuses aggregate parameters and results above the stack-slot limit on both
System V and Win64, including `sret` results and caller-owned copies, rather
than widening stack slots or allowing target-dependent storage limits. This is
an ABI lowering limit, not a verifier constraint. Alignments are independently
bounded by `Align` to powers of two no greater than 2^31 for LLVM-C.

Instruction records are fixed size; operand lists longer than two (call
arguments, branch arguments, switch cases) live in a per-function value pool and
are referenced by `(start, len)`. A size test pins the record size, in the style
of `parsing/tests/node_sizes.rs`. There are no use lists; passes that need uses
compute them as an analysis.

Each block keeps its instructions in program order in its own arena vector. A
pass that rewrites a function rebuilds block contents rather than splicing a
linked list. The research note leaves this choice (contiguous vs linked list) to
measurement; contiguous order is simpler and suits a fixed pipeline of rebuilds.

### Types

`i1`, `i8`, `i16`, `i32`, `i64`, `i128`, `f16`, `bf16`, `f32`, `f64`, `f80`,
`f128`, `ptr`. A `ptr` is 64 bits on the x86-64 targets and 32 on wasm32,
whose pointer objects lowering accesses as `i32` (see "WebAssembly back
end"). `f16` is IEEE binary16 and `bf16` bfloat16 (the top half of a
binary32 encoding); they only move and convert: the verifier rejects
floating arithmetic, `fneg` and `fcmp` on them, since `_Float16` and
`__bf16` compute in `f32` (below). A conversion to either rounds once, from
any type: `sitofp.bf16` of an `i64` is not rounded to `f32` first, so the
LLVM back end calls libgcc's `__floattibf` and `__trunc{df,xf,tf}bf2` where
LLVM would round twice or fold `fptrunc (sitofp x)` into one conversion.
`fpext` of a `bf16` is exact and keeps a signaling NaN signaling, as the
shift GCC and Clang widen it with does. Integers are signless: signedness is part of the operation (`sdiv`/`udiv`,
`slt`/`ult`, `sext`/`zext`). Pointers are opaque. Aggregates are never values;
they live in stack slots or globals and are copied with `copy`. `i1` is the
result of comparisons and the type of branch conditions; C's `_Bool` is an `i8`
in memory.

### Undefined behaviour

The IR follows LLVM's model without `undef`. A `nsw`/`nuw` add, sub, mul or
shl that overflows, an `exact` division that is inexact, and an `inbounds`
pointer offset that leaves its object all produce *poison*. Poison propagates
through arithmetic; branching on poison, dividing by it, or using it as an
address is undefined behaviour. `freeze` turns poison into an arbitrary but
fixed value. An uninitialized local read in memory yields `poison`. Promotion
to SSA refines a read on a path without a store to one `freeze` of `poison`, so
masking it clears bits and testing them decides nothing about the rest of the
function, which is how GCC and Clang read such a program; an edge that carries
no store still passes `poison`, which a merge folds away, as LLVM folds a `phi`
with an `undef` operand. `--interpret` therefore no longer reports a plain read
of an uninitialized scalar: it runs on the frozen value. A `volatile` load
never produces poison: it reads the bytes as they are in memory, where a byte
never written or written with poison is arbitrary and the others keep their
values, since what a volatile load returns is beyond the program's control and
no pass may reason about it. LLVM's rule for a load is stricter on paper, but
nothing in LLVM looks through a volatile load, and the machine has no poison.
The interpreter implements this exactly and is the specification the optimizer
is tested against.

C lowering sets `nsw` on signed `+ - *`, because C99 §6.5p5 makes signed
overflow undefined; unsigned arithmetic wraps and gets no flags. A signed left
shift gets no `nsw` either: C99 §6.5.7p4 leaves its overflow undefined, but GCC
documents that it does not use that latitude and Clang emits a plain `shl`, and
code such as `addr <<= 8` (GCC's torture test `20121108-1.c`) relies on bits
shifting into the sign. Pointer arithmetic gets `inbounds` (C99 §6.5.6p8).

### Instructions

Arithmetic and logic (operands and result share one type):

```text
iadd isub imul sdiv udiv srem urem          flags: nsw nuw exact
and or xor shl lshr ashr
fadd fsub fmul fdiv frem fneg
icmp <eq|ne|slt|sle|sgt|sge|ult|ule|ugt|uge>  → i1
fcmp <oeq|one|olt|ole|ogt|oge|ord|ueq|une|ult|ule|ugt|uge|uno>  → i1   flags: signaling
select cond, a, b
freeze v
is_constant v                                 → i1   (GCC constant query)
```

Conversions: `zext sext trunc fpext fptrunc fptosi fptoui sitofp uitofp ptrtoint
inttoptr bitcast`.

Constants: `iconst <ty> <value>`, `fconst <ty> <bits>`, `poison <ty>`,
`null` (a `ptr` zero).

Memory:

```text
stack_addr  slot                 → ptr
global_addr global               → ptr
func_addr   func                 → ptr
block_addr  label                → ptr     (GNU label value)
ptr_add     base, offset_i64     → ptr     flags: inbounds
load  <ty> addr                  → ty      flags: volatile, align, access tag
store <ty> value, addr                     flags: volatile, align, access tag
copy  dst, src, size, align                flags: volatile, may_overlap
fill  dst, byte, size, align               (memset)
dyn_alloca.i64 size             → ptr     (until restore or return, align 16)
stack_save                     → ptr     (opaque current stack position)
stack_restore position                   (releases later dynamic objects)
sjlj_setjmp buf                → i32     (GCC __builtin_setjmp's resume point)
sjlj_longjmp buf                         (__builtin_longjmp; then unreachable)
apply_args                     → ptr     (GCC __builtin_apply_args: the frame's argument block)
apply fn, args, size_i64       → ptr     (__builtin_apply: an untyped call; its result block)
apply_return block                       (__builtin_return; then unreachable)
object_size.i64 [dynamic] ptr, mode → i64 (GCC object size, mode 0-3)
subobject   ptr, size_i64        → ptr     (ptr, naming a subobject)
allocated   ptr, size_i64        → ptr     (ptr, an alloc_size allocation)
```

**Object sizes.** `object_size` is GCC's `__builtin_object_size (ptr,
mode)` (`__builtin_dynamic_object_size` with `dynamic`), asked of an IR
pointer: the bytes from `ptr` to the end of its object, the most (modes 0,
1) or the fewest (2, 3), of the whole object (0, 2) or of the closest
surrounding subobject (1, 3). Like LLVM's `llvm.objectsize`, it is answered
after inlining: semantic analysis answers a query whose C operand names its
object, and lowering emits `object_size` for the others in a function,
which evaluates the operand. GCC never evaluates it, so only an operand
whose evaluation reads named variables and computes addresses is deferred;
one that has side effects, reads through a pointer (which may fault), reads
an atomic or volatile object, calls a function other than a nested query,
or has a variably modified type anywhere (a cast to `char (*)[*n]` reads
`*n`) gets the unknown answer at once.
The rest of a deferred operand is dead once the query is answered and
`dce` removes it. A deferred query is not an integer constant expression,
as in Clang.
`subobject` is its pointer operand, with the size of the closest
surrounding subobject from that pointer on: `-1` when it is not known, `-2`
when the complete object stands in for it (a flexible array member), and
the declared size with bit 62 set for a trailing array that may run past
its bound (`-fstrict-flex-arrays`), whose most bytes are the object's and
whose fewest are its declared ones, under GCC's rules. The IR's addresses do not record
subobjects, so these hints are how a mode 1 or 3 query finds `s.name`
once the pointer has passed through variables, block parameters or an
inlined call. The hint closest to the query decides, and a path that meets
no hint designates its complete object. Lowering emits hints in two ways:

- **GCC's rules** (`--compiler-identity=gcc`), in a unit that defers a mode
  1 or 3 query: every address that narrows its object, `&s.m` and the
  decay of a member array or of an element of an array of arrays, gets
  the hint semantic analysis retained for it
  (`FunctionExtensions::subobject_extent`, see "Subobjects under GCC's
  rules" below), and the call-site hints below are not needed.
- **Clang's rules**: each pointer argument of a call to an `always_inline`
  function (an argument pack copy is one) gets one when it names a
  subobject with a constant number of bytes left
  (`__builtin_object_size (arg, 1)` and `(arg, 3)` agree in the caller).
  An argument that is the calling wrapper's own parameter, offset by
  pointer arithmetic and casts alone, never assigned, incremented or
  decremented, and whose address `&` never takes, gets no hint (its
  caller's still names the subobject), and every other argument gets a
  `subobject ptr, -1`, "not known", so that no hint from further out
  answers across a member access (`char *q = &p->a[1]`) that narrowed the
  subobject. Likewise a mode 1 or 3 query is emitted only in such a
  wrapper and of such a parameter expression; any other asks about the
  whole object in mode 1 (mode 0's answer, an upper bound of the
  subobject's) and gets the unknown answer at once in mode 3, as Clang,
  which emits `llvm.objectsize` without a subobject, answers mode 1 and
  never answers mode 3 more.

Either way every narrowing on a path to a query carries a hint, which is
what makes a hint-less path the complete object. The optimizer treats
`subobject` as an address derived from its pointer at offset 0 (`sroa`,
`gvn` and the memory analyses look through it), so hints do not keep
slots in memory.
A flexible array member of a declared object has no size of its own, so a
pointer into it is bounded by the object in the subobject modes too (under
Clang's rules mode 3 keeps the member's declared size, none): by the storage
the object's initializer extends through its own member, and by the object's
type for a member nested deeper (GCC), whose longer string GCC emits past
the symbol. `union { struct { int n; char s[]; } a; char r[16]; } u` answers
12 for `u.a.s` in every mode. The object's own member is its structure's
last member, of incomplete array type, never a nested one that begins at the
same offset. A decayed row of the member (`z.s[1]` of
`struct { int n; char s[][4]; } z`) is bounded by the object, as in GCC; an
element of the row by the row.

`optimizer::resolve_object_sizes` (`optimizer/object_size.rs`) answers every
query before ABI lowering, for every back end and at every optimization
level, after the always-inline expansion (`resolve_inline_copies`, or for
the LLVM back end `expand_object_size_wrappers`, which expands the calls of
`always_inline` functions that ask, directly or through another such
function, and keeps the copies LLVM needs). It walks the pointer back
through `ptr_add`, `subobject`, `select` and block parameters (at most 64
values) to stack slots, defined non-weak globals, `dyn_alloca` and, in a
hosted unit (not `-ffreestanding`, where a program may define them as
anything, as GCC and Clang assume), calls of the library's `malloc`,
`calloc`, `realloc` and `aligned_alloc`, and takes
the most or fewest bytes left over the objects reached; modes 1 and 3
answer the fewer of the closest hinted subobject's bytes and the object's,
or the object's alone where no hint (or a `-2` one) is closest. Past the
closest hint, a runtime offset (`&q->a[i].c[2]`) moves the subobject
within the object, not the pointer within the subobject: mode 1 then
answers the subobject's bytes, and mode 3 does too when the object is not
known (as GCC trusts the type of what a pointer points to), and is
unknown otherwise. Queries whose offset another query decides wait while
`fold` makes it constant (`p + ((B(p) + 1) & 1)`); a static query still
facing a runtime offset or a loop then bounds it (below). The walk follows
the C library calls that return their destination, in a hosted unit:
`memcpy`, `memmove`, `memset`, `strcpy`, `strcat`, `strncpy`, `strncat`
and glibc's `_chk` forms of them return it (C99 §7.21.2-§7.21.3,
§7.21.6.1), `mempcpy` a constant count past it, and `stpcpy` and
`stpncpy` an unknown count past it, never before. `strdup` and `strndup`
are allocations: of the string's length and terminator for a constant
string (at most the count plus one for `strndup`), and otherwise of at
least one byte and, for `strndup`, at most the count plus one and the
source's bytes left plus one (a source without a terminator in its object,
a fixed-width field, must hold `count` bytes, and the copy adds one);
`strdup` of an unknown string has no known upper bound, as in GCC.

`allocated` is its pointer operand, which is null or the start of an
object of `size` bytes (unsigned): the GNU `alloc_size` attribute of the
function that returned it says so. Semantic analysis records each call
whose callee has the attribute, on a function, on a pointer or member that
points to one, or on a typedef of either, which declarations through the
typedef inherit, as GCC gives it to the function type
(`attributes/alloc_size.rs`). It keeps only an attribute GCC and Clang
would act on, with their diagnostics otherwise: one or two operands, each
an integer constant naming an integer parameter, on a prototyped function
that returns a pointer. In a unit that defers an object-size query
lowering passes the call's result through the hint, its size the argument
at the first position converted to `size_t`, or the product with the
argument at the second, all ones where the product overflows `size_t`;
a call whose value is not a pointer gets no hint, whatever was kept.
The walk reads the hint as an object of that size, in every mode and
whether or not the unit is hosted (the attribute is the program's own
promise, as for GCC and Clang). A size above `PTRDIFF_MAX` says nothing:
a static query answers unknown, and a dynamic one all ones for the most
bytes and none for the fewest, so an overflowing product (or a negative
`int` converted) never yields the small number it wraps to. A dynamic
query of `calloc (count, size)` with runtime operands computes the
product at run time with the same rule (C99 §7.20.3.1: such a `calloc`
allocates nothing). `__builtin_alloca_with_align` is a `dyn_alloca`, sized
as any. A dynamic query of `strndup (source, count)` with a runtime count
answers at most `count + 1` bytes (all ones for a count of all ones, whose
sum would wrap to none), and no more than the source's bytes left plus one
where the walk knows them, as GCC's dynamic pass bounds it; its fewest
bytes are the terminator's, as GCC answers. The hints go where the
`subobject`s go.

**Ranges.** A static query in the last round bounds what it cannot compute,
as GCC 15 does, assuming what C99 §6.5.6p8 requires of a program whose
behavior is defined: pointer arithmetic keeps the pointer within its array
object, or one past it.

| Met on a path | Modes 0, 1 (most) | Modes 2, 3 (fewest) |
| --- | --- | --- |
| a runtime offset that is never negative (`zext`, `and` with a mask, an `nsw`/`nuw` sum or product of such) | the bytes at the constant part of the offset (clamped at the object's start) | 0 |
| a runtime offset of unknown sign | unknown, as GCC | 0 |
| a loop that steps the pointer forward | the bytes at the loop's entry | 0 |
| a loop that steps it back | the whole object's (or subobject's) size | the bytes at the loop's entry |

Each bound holds for every value the runtime part may take: moving
forward only removes bytes (so the entry is the most and nothing more is
known about the fewest), moving back only adds them (so the entry is the
fewest, and the pointer, still in its object, has at most the object's
size), and loops are detected as a block parameter reached again with
another offset. A runtime offset past the closest hint of a subobject
query leaves the pointer's place in the subobject known (`adrift`, above).
A dynamic query does not use these bounds: it computes its answer.
A dynamic query on one path computes a runtime answer from a runtime size or
offset. A dynamic query of a pointer that may point into several objects,
or that a loop steps, answers for the object it reaches at run time
(`optimizer/object_size/shadows.rs`), as GCC's dynamic pass builds phis:
each pointer value on the way gets shadow `i64` values, its object's size
and its offset in it (and, for modes 1 and 3, the closest hinted
subobject's size and offset), computed where the pointer is defined, a
`select` selecting them, and a block parameter receiving them as new
parameters on every incoming edge, so a loop steps the shadow offset with
the pointer. The answer is then exact: `offset <= size ? size - offset :
0` (the fewer of the subobject's and the object's for modes 1 and 3). A
`strdup` copy of a string that is not constant is sized `strlen (source)
+ 1` right after the call, while the string is what it copied (bcc
declares the library's `strlen` for it when the unit does not). A path it
cannot follow (a pointer loaded from memory, a function's parameter, an
unknown subobject) leaves the query to the rules below; any other query left gets the answer for an unknown object,
`(size_t) -1` for modes 0 and 1 and 0 for modes 2 and 3. Positions past the
end leave 0 bytes. Before the start the most bytes are unknown and the
fewest none: a type 0 or 1 answer is never small because the walk found
the pointer outside its object, as the walk may have mis-modeled the
arithmetic that put it there. Outside its subobject (before its start, or
more than one past its end, as `container_of` computes the structure from
a member) a pointer designates its complete object for the most bytes,
and has none of the subobject for the fewest. So no answer exceeds the
bytes the pointer has left, and a checked call never accepts a write the
object cannot hold. The `subobject`s are then
removed and `fold`, `simplify-cfg` and `dce` clean up the tests of the
answers. Back ends that meet an unanswered query in hand-written IR give
the unknown answer (and `subobject` is its pointer): LLVM's `llvm.objectsize`
would answer it after LLVM's inlining, but could disagree with the
interpreter and cannot tell a member from its enclosing object for modes 1
and 3. Not answered (the unknown answer, as before): pointers loaded from
memory or passed to functions that are not expanded, offsets that stay
runtime values in non-dynamic queries, and, under Clang's rules, modes 1 and
3 of a pointer that is not a wrapper parameter's arithmetic (`char *p =
s.name; strcpy (p, ...)`, or a member address formed in a wrapper). Heap
buffers are the common case of the last: a `malloc`ed pointer held in a
variable names no subobject at the call, so under Clang's rules glibc's
mode 1 checks (`strcpy`, `snprintf` at `_FORTIFY_SOURCE=2`) get no bound
for it, though mode 0 ones (`memcpy`, `read` in GCC mode) do; Clang-mode
wrappers that take `pass_object_size` (`read`) are answered by semantic
analysis at the call, which sees no allocation. Under GCC's rules the
hints answer both (the allocation is its own complete object).
GNU extension: [GCC Object Size Checking](https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html).

**Subobjects under GCC's rules.** GCC's C front end takes a decayed array
`x` as `&x`, and its `addr_object_size` steps out of one array element:
`&a[i]`, a decayed row `a[i]` and a decayed `a` designate the array `a`,
while `&a[1][2]` designates the row `a[1]` and `&s.m` the member `s.m`.
Semantic analysis (`semantic_analysis/object_sizes/subobjects.rs`)
retains, for each `&` of a member and each decay of a member array or of
an element of an array of arrays (as a value, or as a subscript's base),
the closest subobject's size; or, when GCC lets the complete object stand
in for it, `-2` for a member of incomplete type or a trailing structure or
union that ends in a C99 flexible array member, and the widened declared
size for a trailing array with a bound; or `-1` when the complete object
is a declared object of unknown size (`extern struct A a[];`, which GCC
answers as unknown in every mode). The complete object stands in when the
subobject is reached through a pointer and is, or is an element of, a
trailing array that is flexible, or is a trailing structure or union that
ends in a C99 flexible array member, with only union members between it
and the pointed-to object (GCC's walk over `v` in `addr_object_size`). A trailing array is
flexible when it is the last member of its structure (any member of a
union) and of each structure between it and the pointer, no array element
lies between, and `-fstrict-flex-arrays=N` (or its own
`strict_flex_array (N)`) admits its bound: at 0 every bound, at 1 `[1]`,
`[0]` and `[]`, at 2 `[0]` and `[]`, at 3 only `[]`
(`Configuration::strict_flex_arrays`). A member of incomplete type stands
for the object too. Lowering emits the hints only in a unit that defers a
mode 1 or 3 query.

Semantic analysis answers a mode 1 or 3 query itself when the operand forms
its address from a declared object (`&s.m`, `s.a + 2`): the fewer of the
subobject's bytes from the pointer and the object's. Otherwise the query is
deferred, and the walk above answers it after optimization. GCC answers no
mode 1 or 3 query of pointer arithmetic on an address (`s.a + 2`) without
optimization (GCC PR 71831, whose `-O0` test checks it), and neither does
bcc under GCC's rules without `--opt=bcc` (`Configuration::optimization`).
GCC at `-O0` also answers nothing it would have to find after inlining or
through a variable; bcc still answers those as when optimizing, as far as
its unoptimized IR shows them, which is sound and only more precise.

Why each answer is sound (modes 0 and 1 must be at least the bytes the
pointer has left, modes 2 and 3 at most):

- A hint's size is the declared size of the closest subobject from the
  pointer it marks, so `size - offset` (clamped at 0, and unknown in mode 1
  before the subobject's start) is exactly the bytes left in it; taking
  the fewer of those and the object's bytes left, where the object is
  known, never exceeds what either holds, so mode 3 is a lower bound, and
  mode 1, the same number, is an upper bound of the subobject's bytes.
  This is what makes `b = malloc (offsetof (struct A, buf) + 212)`
  answer 212, not 255, for `b->buf` in mode 3 (bcc answered the
  member's 255 before).
- A `-2` hint (a flexible array member, or a structure ending in one)
  answers as for the complete object: such a member has exactly the bytes
  the object has after it. A widened trailing array (`[1]`, `[n]`, a union
  member at `-fstrict-flex-arrays=0`) may have the object's bytes after it
  or only its declared ones (the object may be an array of such
  structures): mode 1 answers the object's, the larger, and mode 3 the
  fewer of the declared array's and the object's, the smaller (none for
  an object the walk does not know, which may be shorter than the
  structure). The doubtful case decides each bound.
- A pointer outside its hinted subobject gives no subobject bound for the
  most bytes: it designates the complete object, whose bytes bound it
  from above, or is unknown; for the fewest it has none of the
  subobject, 0, a lower bound of anything.
- An `allocated` hint's size is the object's by the program's own
  attribute; one above `PTRDIFF_MAX` (an overflowing product, a negative
  size) belongs to no object that can exist, so it bounds nothing. A
  runtime `calloc` product is the object's when it does not overflow.
- A runtime `strndup` copy holds at most `count + 1` bytes and at most the
  source's bytes left plus one (C23 §7.26.2.7), and at least its
  terminator.
- A member of a GNU structure with a member of variable size lies at an
  offset known only at run time: a dynamic query takes the bytes after the
  member's address (`ObjectSize::Remainder`), a static one is unknown.
  The structure once answered from offset 0, the most bytes but more than
  the fewest. A member of variable size has no fewest bytes of its own
  that semantic analysis knows: its hint is widened from none, so mode 1
  answers the object's bytes and mode 3 none (GCC answers the object's
  bytes in mode 3 too, 208 for a 64-byte member).
- Where a subobject query's object is known only at run time (an element
  of a variable length array at a runtime index), the subobject's bytes
  are capped by the object's at run time (`ObjectSize::capped`): the
  pointer's offset is then exact, and more than one past the end of the
  object leaves none, as GCC answers. A static range of offsets past the
  end (the walk's bound over a loop) leaves the most bytes unknown, as
  before the start: only an offset known exactly answers none there.
- A path with no hint designates its complete object: lowering hints every
  narrowing (above), so a path to an object without one never narrowed,
  and the object's bytes are the subobject's.
- Where paths join (`select`, block parameters), the walk takes the most
  bytes in modes 0 and 1 and the fewest in 2 and 3, so the answer bounds
  every path's.
- An adrift path (a runtime offset past the closest hint) keeps only the
  subobject's bytes as its bound: an upper bound in mode 1, and in mode 3
  only for an object the walk does not know, as GCC answers (trusting that
  a pointer to `struct A` points to a whole `struct A`).
- Without optimization, modes 1 and 3 of pointer arithmetic on an address
  answer unknown, which is sound in every mode.

GCC answers bcc deliberately does not copy, as each breaks the bound its
mode promises or is less precise than the bytes left:

- Mode 3 after pointer arithmetic on a member's address answers the rest
  of the object (`s.c + 2` of `struct { char a[10]; int b; char c[10]; }
  s` answers 10; `s.c` has 8 left; GCC PR 77293). bcc: 8.
- Mode 1 after a negative step answers the bytes before it (`p = s.a; p +=
  4; p -= 3` answers 10, where 9 are left). bcc: 9, also an upper bound.
- `strndup (src, n)` of a source with no terminator in its object answers
  one byte fewer than the copy holds (`char f[2] = {'x', 'y'};
  strndup (f, 2)` allocates 3; GCC 13 and 14 answer 2, and a fortified
  3-byte copy into it aborts). bcc: 3.
- Mode 1 of a pointer moved back from a member to its structure
  (`sp->b - offsetof (struct S, b)`) answers 12 statically and 0 in the
  dynamic form (a fortified `strcpy` into the structure aborts), and a
  pointer before a member or more than one past its end answers 0 in mode
  1 (`&t.buf2[-4]`, `&t.buf[11]`). bcc: the structure's bytes, or unknown.
- A pointer before its object's start answers 0 in mode 0 (`&t.buf[-4]`).
  bcc: unknown.
- Mode 3 of a bounded trailing array or union member reached through a
  pointer answers the rest of the allocation (`b->a2` of a union with
  `char a2[3]` in a 212-byte allocation answers 212), and the dynamic form
  answers the rest of an array of unions for a member of one of them.
  bcc: the declared array's bytes, which an array of such structures
  allows no more than.

- `alloc_size (1, 2)` of a product that overflows answers the wrapped
  product (`(2^63 + 1) * 2` answers 2), and a negative `int` size the
  huge `size_t` it converts to in every mode, mode 2 included. bcc:
  unknown (`(size_t) -1` for the most bytes, 0 for the fewest).
- GCC 14's dynamic form takes a pointer parameter's object from its
  `access` attribute's size (`access (read_write, 1, 2)`) and from a
  variable length array parameter's bound (`char p[n]`, `char p[static
  n]`), in every mode. The size bounds the access, not the object (the
  GCC manual: "The actual size of the access may be less"), and C99
  §6.7.5.3p7 makes a parameter's array a pointer: GCC answers 10 for a
  100-byte buffer passed with `n = 10`, below what the object has, and a
  fortified copy within the buffer aborts. Only `[static n]` promises
  anything, a lower bound, and only for modes 2 and 3. bcc: unknown for
  parameters (see the triage record, "Object sizes, second round").
- Mode 3 of a member of variable size (GNU) answers the bytes of the
  object after it. bcc: none.

These cost GCC's own tests checks they make of those answers:
`builtin-object-size-1`, `-2`, `-6`, `-8`, `-13` and their dynamic twins
(`docs/research/gcc-dg-failures-2026-12-12.md`, "Review round"), and the
parameter checks of `builtin-dynamic-object-size-0` ("Object sizes,
second round").

**Constant queries.** `is_constant v` is GCC's `__builtin_constant_p` asked
of an integer or floating IR value, for the optimizer to answer after
inlining and constant propagation: GCC folds the builtin that late when it
optimizes, and Clang emits `llvm.is.constant`, which LLVM folds as late.
Its result is not a function of the operand's value: `false` is always a
correct answer, and `true` is one only where the compiler has made the
operand a constant. `fold` answers `true` once the operand is an `iconst`,
an `fconst` or an instruction folded to one; nothing else answers, so a
query copied by inlining stays open in each copy.
`optimizer::resolve_constant_queries` (`optimizer/constant_query.rs`) closes
the rest before ABI lowering, after the always-inline expansion and before
the object-size answers. Closing is mandatory lowering, as LLVM's
`LowerConstantIntrinsics` is, not an optimization: it runs under every
`--passes` list and `--opt-bisect-limit`, is counted neither as a rewrite nor
in `--time-passes`, and does only what an answer decides. Each query is
`true` if its operand is a constant as the IR stands, else `false`; the
instructions and branches that use an answer fold, and those that use what
that folded; a block parameter that receives one constant on every edge
left into it, where an answer removed one of its edges or passes it a value,
becomes that constant and its uses fold too (`__builtin_constant_p (x) ? f
() : 0` is 0 below the join, so a call it guards goes, and so is a join
further down that receives that 0 on every edge left); the blocks this cuts
off go, and no other: a block nothing reached before stays for
`simplify-cfg`, with every block it still branches to, and where such a
block uses a value defined in a block that goes, the use becomes poison,
since it never runs; and the instructions this leaves unused go, starting
from the operands of what was folded or removed (the query's operand
first). A query in a block nothing reaches is answered too, and nothing
there folds. Nothing else changes: in
`__builtin_constant_p (x) + x * 0` under `--opt-bisect-limit=0` the query
becomes zero and the sum becomes the product, which stays, because folding
`x * 0` is `fold`'s rewrite. The interpreter and every back end give `false`
for one left in hand-written text.

Lowering emits the instruction only for a module the bcc optimizer will run
on (`--opt=bcc`, without `-fsanitize` checks), and only for a query that
semantic analysis marks as answered late (`ExpressionInfo::late_query`): in
function code, of a real arithmetic operand that is no constant to the front
end and whose value lowering can compute where the source evaluates nothing.
The builtin never evaluates its operand, but an `is_constant` needs the
operand as an IR value, so lowering computes it into the query's block; that
is the source's meaning only if the computation can be neither observed nor
fail, whether it is later removed or stays. One predicate decides
(`Analyzer::speculatable_query_operand`,
`semantic_analysis/emission/late_query.rs`), by the operand's form:

```text
late (is_constant)                         early (the front end's answer)
  integer constant expressions               a call, `pure` and `const` ones and builtins included
  floating constants                         `&&`, `||`, `?:`, a statement expression
  parameters, automatic objects, statics     `*p`, `p->m`, `a[i]`, an object with external
    without external linkage, members          linkage, a thread-local, volatile, atomic or
    of such structures, `"hi"[0]`              register object
  + - ~ !  casts                             `/` and `%` by anything but such a constant
  * + - << >> < > <= >= == != & ^ |          a variably modified type (`sizeof (int[n])`)
  / % by a constant not 0 (nor -1 where      a pointer, complex, 16-bit floating, `_Float128` or
    the division is signed),                   wider-than-128-bit operand
    or of floating operands                  a `weakref` object, whose address may be null
  a comma of two such operands               any floating type where the floating environment is
                                               observable; everything under `-ftrapv`
```

Semantic analysis marks the query by that predicate and lowering emits the
instruction for exactly the marked queries; in debug builds lowering asserts
that the operand added only constants, stack addresses, non-volatile loads,
comparisons, conversions and non-trapping arithmetic, all to the current
block. Every other operand keeps the answer it had before queries were
answered late. That is zero where GCC and Clang may say one: for a function
inlined with a constant argument, GCC 13.3 and Clang 23 at `-O1` answer one
for `x ? 3 : 4`, `x && 1`, `100 / x`, `({ x + 1; })`, `__builtin_expect (x,
1)`, a `?:` whose condition is itself a late query
(`__builtin_constant_p (__builtin_constant_p (x) ? x : x + 1)`, also at
`-O2`), a `const` inline function's call, `*p` and `a[0]`, and Clang also for a
`pure` call and `sizeof (int[x])` (GCC: zero); bcc answers zero for each, which is always a valid
answer. In return `__builtin_constant_p (({ while (*p) {} 1; }))` does not run
its loop, `__builtin_constant_p (f (123))` leaves no call of `f` to link, and
`__builtin_constant_p (sizeof *(int (*)[++a]) 0)` does not increment `a`, at
any optimization setting. Under GCC's rules the queries
GCC answers zero even when optimizing stay zero: a compound literal read and
an overflowed floating conversion. Everywhere else the builtin is
the front end's constant: without the optimizer (as `gcc -O0` and
`clang -O0` answer zero), in a constant expression (an array bound, a case
label, a static initializer), and for LLVM's own optimizer arms
(`--llvm-opt` without `--opt=bcc`), which therefore still see zero where
Clang's pipeline would fold `llvm.is.constant`. An operator around such a
query (`!__builtin_constant_p (x)`) is evaluated as written rather than
folded with zero. What is not answered: a query in a callee the inliner
refuses (its size is counted with both arms still present, a recursive or
variadic callee), and a constant that only a pass after the last one would
reach, since closing folds nothing of its own.
GNU extension: [GCC Other Builtins](https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html), `__builtin_constant_p`.

Atomic memory operations carry their operation, success and failure orders,
alignment and volatile flag in one 16-byte instruction record. Operands live in
the function value pool. Scalar load/store/exchange/compare-exchange use integer
object bits; arithmetic RMW operations also support `f32`/`f64`. Separate byte
buffer operations cover arbitrary-sized objects. The verifier checks operand
shapes, eligible types and LLVM-compatible memory-order combinations. Consume
is conservatively acquire; dynamic orders are conservatively sequentially
consistent. Fences and every atomic operation are optimizer memory barriers,
including when unused or encountered on paths joining the current block.

Calls: `call func(args)` and `call_indirect sig, callee(args)`, each with zero
or one result in both profiles. A call to a variadic signature carries its extra
arguments after the fixed ones. `va_start`, `va_arg`, `va_copy` and `va_end` are
operations until ABI lowering expands `va_arg` for the target; `va_start`,
`va_copy` and `va_end` stay operations after it.

**Aggregates at calls.** The IR has no aggregate values, so a structure or union
passed or returned by value is a `ptr` parameter that the signature describes
with an aggregate kind and the layout facts conventions classify by: size,
alignment, whether a member is misaligned (`unaligned`) or the aggregate ends in
a flexible array (`flexible`), and, for aggregates of at most 16 bytes, the
scalars it flattens to by offset (lowering records these from sema's type
graph, since the IR has none). Before ABI lowering there are two kinds:

```text
function @swap(ptr result(size 16, align 8, [0: i64, 8: f64]),
               ptr aggregate(size 16, align 8, [0: i64, 8: f64])) external
```

- `aggregate(...)`: the argument is a copy the caller made for this call; the
  callee owns it until it returns, may write it, and nothing else addresses it.
  The callee uses it as the parameter object itself.
- `result(...)`, parameter 0 only, in a signature without a result: the address
  of a fresh object the caller passes, which the callee stores the result into
  before returning.

Aggregates in the variable part of a call are not described and are refused by
lowering. ABI lowering replaces each description by the target's decision:
plain scalars for an aggregate in registers, a plain `ptr` for one passed by
reference (Win64), nothing for an empty one (System V), or one of three
post-ABI kinds:

- `byval(size, align)`: copied to the stack argument area (LLVM `byval`); the
  alignment is the stack slot's.
- `sret(size, align)`, parameter 0: returned in memory (LLVM `sret`).
- `registers(t1[, t2], align a)`, parameter 0: returned in one or two registers.
  The IR keeps storing the result through the parameter, a *return area*, but
  the parameter is not passed: a back end reserves the area in the callee and
  loads the registers from it at `return`, and in the caller stores the
  returned registers to the area the call passes, which ABI lowering makes at
  least as large as the registers. This settles post-ABI register pairs without
  multi-result values.

**Narrow integers at calls.** Conventions differ in whether a `char`, `short`
or `_Bool` argument or result arrives widened to 32 bits, so the signature
records what C knew: before ABI lowering an `i8` or `i16` parameter or result
of such a type carries `signed`, `unsigned` or `bool`, and ABI lowering
replaces it by the target's decision, `signext`, `zeroext` or nothing:

```text
function @f(i8 signed, i16 unsigned, i8 bool) -> i8 signed external      ; pre-ABI
function @f(i8 signext, i16 zeroext, i8 zeroext) -> i8 signext external  ; System V
function @f(i8, i16, i8 zeroext) -> i8 external                          ; Win64
```

The values stay `i8` and `i16` in both profiles; only the LLVM attributes, and a
native back end's extension instructions, depend on the decision.

Extensions describe register bits only: they do not require an argument or
result to be defined. Poison may reach an unused parameter or be returned to
a caller that ignores it, with the same semantics in the interpreter and LLVM.
`noundef` is an independent signature attribute available in both profiles:

```text
function @f(i8 signed noundef, ptr noundef, ... noundef) -> i32 noundef external
```

Passing or returning poison in **any bit or byte of a value** at a `noundef`
position is immediate undefined behaviour, even when the callee ignores the
argument or the caller ignores the result. The interpreter reports the existing
UB trap (CLI status 70). `... noundef` applies this promise to every extra
variadic argument; LLVM emission places it on those call-site arguments, since
LLVM declarations have no attribute position for the ellipsis. Unmarked
positions retain the poison semantics above. An attribute on a memory parameter
(`aggregate`, `result`, `byval`, `indirect` or `sret`) normally constrains
the pointer value only. An incoming `aggregate`, `byval` or `indirect`
`complex` argument descriptor instead represents a scalar: its `noundef` also
covers each meaningful real/imaginary component byte, excluding padding. The
interpreter checks these bytes before entering the callee. Result-area pointer
attributes constrain only the address. Complex memory descriptors retain their
two leaves after ABI lowering;
Win64 uses `indirect(...)` to describe an ordinary pointer to the caller's copy
without an LLVM `byval` attribute. A synthetic `registers` return-area parameter cannot
be marked as an argument because it is not passed; `-> noundef` instead marks
the actual returned registers and checks every byte of every register. Its LLVM
packing does not freeze those bytes. Ordinary unmarked register returns retain
the existing bytewise freeze refinement.

Both profiles carry the attribute so optimization can see C scalar argument
facts before ABI lowering. The verifier requires sorted, unique, in-range
parameter indices, a real returned value for a return attribute (a scalar or
post-ABI registers), and a variadic signature for `... noundef`. It deliberately
does not reject a poison operand statically: reaching the position at runtime
is UB. Signature interning and indirect calls include these contracts.

C lowering follows **bundled Clang 23.1.1 at `-O0 -S -emit-llvm`** on System V
and both Win64 targets. Scalar parameters (including pointers, `_Bool` and
`__int128`) and scalar variadic arguments carry `noundef`. Aggregate register
coercions carry none, including a struct containing a single scalar. `byval`
pointers and Win64 indirect aggregate/`__int128` pointers carry it; hidden
`sret` pointers do not. Pre-ABI C aggregate arguments mark the pointer to the
caller-owned copy; register expansion removes this pointer contract rather
than applying it to the object's potentially poisonous bytes. Explicit IR
contracts on return-area pointers survive when the address becomes `sret`.
Ordinary scalar contracts retain their positions through aggregate expansion.
Win64 `__int128` arguments become pointer-only contracts on caller-owned storage;
this coercion can refine executions already undefined in the pre-ABI form, but
never imposes a defined-byte promise on the pointed-to storage. Explicit scalar
return contracts survive Win64 `__int128` register coercion. **Clang's C return values
have no `noundef` at `-O0` in the tested signatures**, so C lowering leaves
return attributes absent; hand-written IR can mark returns explicitly.
This also preserves C99 §6.9.1p12 (printed p. 142; PDF p. 154): reaching the
closing brace of a non-void function is undefined only if the caller uses the
call's value. An unused result from falling off a non-void function does not
acquire an immediate UB contract merely by crossing the return boundary.
`src/abi/tests/conformance/noundef.rs` compares this policy with live bundled
Clang output, including direct and indirect variadic call sites.

This adopts Clang's practical assumption that evaluating an indeterminate
scalar as a C argument is UB. C99 §6.2.6.1p5 (printed pp. 37-38; PDF pp. 49-50)
makes non-character reads of trap representations UB; §6.3.2.1p2 (printed p. 46;
PDF p. 58) specifies lvalue conversion. Those clauses **do not prove the broader
assumption for every indeterminate non-trapping or character representation**;
the broader rule is an explicit lowering policy, not a claim about all C99
indeterminate values. Aggregate padding remains outside that assumption.

Optimizations may use a marked entry parameter as non-poison: `fold` removes
`freeze` of that parameter. They must preserve defined executions: speculation
must not introduce poison into marked arguments or returns, and a freeze of an
otherwise possibly poisonous value must remain. Inlining can refine executions
already undefined at a removed call boundary, as with other immediate UB.
The differential generator produces parameter and return contracts; the
interpreter oracle discards their UB cases before comparing LLVM arms and
rejects any optimization that introduces a UB trap into a defined execution.

Inline assembly (no result; see [GNU inline assembly](#gnu-inline-assembly-2026-10-26)):

```text
asm [sideeffect] "template" (out|in "constraint" <ty> [bytes N] value, ...) [clobber(name, ...)]
```

Named target instructions (see [x86 intrinsics](#x86-intrinsics-2026-11-16)):
a vector operand is the `ptr` to its bytes, a vector result is written
through a destination `ptr` that comes first, and a scalar result is the
instruction's value:

```text
[v =] intrinsic x86.<name> [immediate,] values
```

Terminators end every block and nothing else does:

```text
jump  block(args)
brif  cond, block(args), block(args)
switch value, default block(args), [case_value: block(args), ...]
indirect_br addr, [block(args), ...]
return [value]
unreachable
try block(args), unwind block(args)
resume exception
```

`indirect_br` continues at the listed edge whose target block's label has
the address `addr`; see [Labels as values and computed goto](#labels-as-values-and-computed-goto-2026-10-14).
`try` follows a call that may unwind, `resume` continues unwinding, and a
landing block starts with `v = landing_pad`; see
[Cleanups while unwinding](#cleanups-while-unwinding-fexceptions-2026-12-15).

Two edges from one terminator to the same block must pass the same arguments;
lowering and passes split such an edge with a forwarding block. That keeps the
IR mappable onto LLVM's one-phi-entry-per-predecessor rule, and the verifier
checks it.

### Memory facts

`lowering/alignment.rs` owns each backing place's guaranteed alignment, indexed
by its IR address in function scratch. Aggregate operands carry only that address;
converting their C type cannot introduce another alignment fact. Stack/global
addresses obtain their guarantee from the allocation, incoming aggregate and
return-area pointers from the retained ABI descriptor, and aggregate `va_arg`
fetches from their descriptor's backing allocation contract. A parameter whose
declared storage alignment exceeds the incoming guarantee receives a fresh aligned
home and a copy at the weaker guarantee.

`Types::storage_alignment` supplies declared object requirements, including
variable arrays. Lowering owns its fresh slots, call-result areas, snapshots and
dynamic allocations. Constant offsets refine the base guarantee by their common
power-of-two divisor; indexing uses the element stride. Runtime VLA strides
retain the constant element-size factor, rather than an array typedef's storage
alignment. Opaque dereferences use
the retained pointee/member requirement as C's default. Resolved member offsets
and packed guarantees come from semantic analysis. Control joins conservatively
retain byte alignment.

Every load, store, copy and fill crosses `align_memory`, through `inst` or
`memory_op`. Copies use the weaker source/destination guarantee. Bit-field pieces,
zero and string initialization, floating representation operations and overflow
builtin stores use this same boundary. Fixed slots and dynamic allocations are
created through the alignment owner, and static object/literal declarations use
the same retained storage query. Initializer and member consumers no longer
encode backing guarantees by rewriting C types.

C99 6.3.2.3p7, pp. 47-48 (PDF pp. 59-60), 6.7.2.1p12, p. 103 (PDF p. 115),
6.5.16.1p2-3, p. 92 (PDF p. 104); C11 6.7.5p6, p. 127 (PDF p. 145);
GNU [aligned/packed](https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html)
and [Cast to Union](https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html);
System V AMD64 ABI 3.2.3/3.5.7 and Microsoft x64 parameter passing.

Every memory operation records its access type, alignment and `volatile`.
Strict aliasing becomes an *access tag*: an index into a per-module table of
type descriptors shaped like LLVM's struct-path TBAA, built once from sema's
canonical types (character types alias everything; unions and `may_alias` are
handled as in Clang's `CodeGenTBAA.cpp`). Tags are optional; the prototype emits
none. Function parameters declared `restrict` become `noalias` parameter
attributes. Functions that may return twice (`setjmp`, `vfork` and attributed
functions) carry the IR flag `returns_twice`; the LLVM back end marks their
declarations and direct calls, the inliner keeps their callers' frames, and the
native back end keeps values live across their calls out of coalescing (see
"Returns-twice calls" below).

The optimizer's current alias check uses object identity and byte ranges, not
access tags: distinct stack slots and distinct globals are disjoint, as are
non-overlapping constant `ptr_add` ranges from the same base. A slot whose
address never escapes cannot alias an opaque pointer. Escape analysis follows
pointer offsets and conservatively treats stored, call, returned,
integer-converted and unsupported uses (including block arguments) as escapes.
Variable or overflowing offsets retain object identity but give no range proof.
All remaining pairs may alias.

Bit-fields are lowered in lowering, not in the IR: loads and stores of the
bytes that hold the field with shifts and masks, from sema's byte offset, bit
offset and width. A read loads exactly the field's bytes, a write loads (and
`freeze`s) only the bytes it covers in part, and a `volatile` field is accessed
with volatile loads and stores. The accesses stay inside the field's own bytes
because a load of bytes never written is poison as a whole. Only under
`-fstrict-volatile-bitfields` does a `volatile` field get wider accesses: the
ones GCC performs, one of its declared type's width where that works and GCC's
ordinary access otherwise, or a refusal of the shapes it cannot match
(`lowering/bit_fields/volatile_access.rs`). A volatile load's freedom from poison
makes them sound.

GCC's reverse scalar storage order is lowered too, never an IR concept
("GCC scalar storage order" below): the IR has one byte order, the target's,
and a scalar stored the other way is a load or store of an integer of its
size with a `bswap` beside it. So is GCC's `hardbool` ("GCC hardbool types"
below): its value is an integer pattern, and checks and selects beside its
loads and stores convert it.

### Module

A module holds its functions, its globals, its interned signatures, its
constructor and destructor list and the target. A function has a name, a
signature, a linkage (`external`, `internal`, `weak`), an optional code
alignment, symbol attributes and, if defined, a body. A global has a name, a
linkage, size, alignment, a `constant` flag, a `thread_local` flag, symbol
attributes and an initializer: zero, or bytes plus relocations
`(offset, target, addend)` for address constants. A target is a function or
global (eight bytes), a label of a defined function (eight bytes,
`blockaddress(@f, label0)`), or a label difference truncated to `i8`-`i64`
(`labeldiff.i32(@f, label1, label0)`). A `weak` definition may be replaced by
a strong one at link time; a `weak` declaration may stay undefined with a null
address. Symbol attributes are an alias target (another definition of the
same kind, not itself an alias; the alias has no body or initializer), a
section, `used` retention and `hidden`/`protected` visibility. Constructors
and destructors are parameterless defined functions with a 16-bit priority,
kept in registration order. See [GNU entity attributes](#gnu-entity-attributes-2026-10-14).

A symbol is interposable when the linker or the loader may bind it to another
definition than this module's, or to none (`Module::is_interposable`): a weak,
select-any, link-once or common symbol, a declaration, and, in a module whose
definitions are preemptible, an external definition of default visibility.
Lowering calls `Module::set_preemptible_definitions` for ELF code a shared
library can contain (`-fpic`, `-fPIC`) or that bcc links into one (`-shared`,
whatever model compiled it; `CodeOptions::interposable_definitions`): the
executable, or a library loaded earlier, may define the same name, and every
reference then binds to that definition. The LLVM back end cannot mark a
definition `dso_local` and always reaches it through the GOT; the native back
end does only for `-fpic` and `-fPIC`, so its executable code that refers to
such a definition does not link into a library, as GCC's and Clang's does not.
An ELF executable (`-fpie`, `-fno-pic`), COFF and WebAssembly bind a module's
references to its own definitions. An alias is judged by its own linkage and
visibility: it is one more symbol at its target's address. What the optimizer
reads from a definition (a constant initializer, an object's size) it reads
only through a symbol that is not interposable; the textual form does not carry
the flag, which tests set on the parsed module. Relocations of an initializer
are held in order of offset.

File-scope GNU basic assembly (`__asm__("...")` outside a function) is kept as
module assembly: one text block per `asm`, in source order. It prints as
`module asm "text"` lines after the target lines, with backslashes, quotes
(`\u{22}`) and controls such as newlines (`\u{a}`) escaped so each block stays
on one line. Lowering reports qualifiers, operands and wide or Unicode
templates as invalid, in Clang's words, and refuses a template with NUL or
bytes that are not UTF-8 as unsupported, each at its syntax. The LLVM back end appends each block to the module's inline
assembly; the native listing writes the blocks verbatim after its first
`.text`, before every function and object, as Clang's output places them, then
`.att_syntax`. Direct object encoding reads only the emitter's own
vocabulary, so the native back end assembles such a module with the bundled
clang even where direct objects are its default (Windows), and
`--native-object` refuses it. The interpreter refuses to run it, since the
assembly may define code or data it cannot see.

A `thread_local` global (`global @g external thread_local size 4, align 4`)
has one copy per thread, initialized from its initializer when the thread
starts; `global_addr` yields the evaluating thread's copy. Its address is
therefore no link-time constant, and the verifier rejects a relocation that
names it (C11 §6.2.4p4, §6.6p9). Lowering gives every object with semantic
analysis's `Duration::Thread` such a global, file-scope or static local
alike. The interpreter runs one thread and has no thread-creating host
operation, so its thread-local globals are ordinary globals of that thread.
The LLVM back end marks them `thread_local` and computes each access with
`llvm.threadlocal.address`, as Clang does. The ELF access model follows the
relocation model and `-ftls-model`, as Clang's (`target/code_options.rs`).
In an executable (the default position-independent one, `-fpie`/`-fPIE`, or
`-fno-pic`) Clang marks definitions `dso_local`, which gives them the
local-exec model; LLVM-C cannot set `dso_local`, so definitions (weak ones and
aliases included) request local-exec directly, and declarations keep the
default that becomes initial-exec. Code for a shared library (`-fpic`/`-fPIC`)
requests general-dynamic, which LLVM refines to local-dynamic for internal and
hidden objects, so a library bcc builds can be linked at startup or loaded
with `dlopen`. `-ftls-model` names the least specific model allowed; a more
specific implied model wins, as in LLVM. Windows targets use native TLS
through `_tls_index` and the TEB, as Clang does for both MinGW and MSVC; the
relocation flags do not change their code. The native back end uses the same
executable models (local-exec for declarations too with
`-ftls-model=local-exec`). In a shared library it uses local-dynamic for
internal, hidden and protected definitions and general-dynamic for the rest,
or initial-exec or local-exec when `-ftls-model` names them; as in GCC, a
local-dynamic request reaches a preemptible symbol general-dynamic.

### Textual form

The printer and parser round-trip a textual form used by `--emit=ir`, golden
tests (`BLESS=1` rewrites them, as for the lexing snapshots) and pass unit tests.

Symbols use `@name` when the nonempty name contains only ASCII letters,
digits, `_`, `.`, `$`, or non-ASCII characters other than controls. UTF-8
identifiers (including decoded C universal character names) remain UTF-8.
Other names use `@"name"`: quotes and backslashes escape as `\"` and `\\`,
and controls as `\u{hex}` Unicode scalars. The parser accepts these same
escapes and rejects invalid scalars and NUL (`\u{0}` or a literal NUL).
Every function and global symbol name must be NUL-free; the verifier enforces
this invariant for programmatically constructed modules too. C identifiers
cannot introduce NUL (C99 §6.4.3p2); lowering also rejects it in asm labels.
Values, blocks and stack slots have
numeric IDs (`v0`, `block0`, `slot0`), not source identifier names.

All alignments are powers of two from 1 through 2^31 bytes. `Align` construction
enforces this common limit for globals, stack slots (LLVM allocas), loads,
stores, memory intrinsics and ABI layouts; the text parser rejects larger
values. LLVM's C++ IR supports 2^32, but `LLVMSetAlignment` takes a 32-bit
unsigned byte count, so 2^31 is the largest representable power of two.

```text
function @add(i32, i32) -> i32 external {
block0(v0: i32, v1: i32):
    v2 = iadd.i32 nsw v0, v1
    return v2
}

function @count(i32) -> i32 external {
    slot0 = stack_slot 4, align 4
block0(v0: i32):
    v1 = iconst.i32 0
    jump block1(v1, v1)
block1(v2: i32, v3: i32):
    v4 = icmp.i32 slt v2, v0
    brif v4, block2, block3
block2:
    v5 = iadd.i32 nsw v3, v2
    v6 = iconst.i32 1
    v7 = iadd.i32 nsw v2, v6
    jump block1(v7, v5)
block3:
    return v3
}
```

Debug information prints only behind `--ir-debug-locations`, so `-g` leaves
`--emit=ir` and every golden test unchanged. It adds the tables after the
target lines, and ` dbg locN` after an instruction that has a location; the
parser accepts both forms and printing a parsed module reproduces either. Each
table is numbered from 0 in order, the files and scopes come before the
locations that name them, and a location names only earlier locations:

```text
debug file file0 @a.c
debug file file1 @"dir/in c.h"
debug unit file0 language c11 level 2 dwarf 4 optimized
debug type type0 base @int size 32 encoding signed
debug type type1 function type0 (type0, type0) prototyped
debug scope scope0 @add name @add file file0 line 7 scope_line 8 type type1
debug scope scope1 block scope0 @add file file0 line 9 column 3
debug variable var0 @a scope scope0 file file0 line 7 type type0 argument 1
debug global @g name @g file file0 line 2 type type0
debug loc loc0 file0 line 9 column 11 scope scope0
debug loc loc1 file1 line 3 column 3 scope scope1 at loc0

function @add(i32, i32) -> i32 external {
    slot0 = stack_slot 4, align 4
    debug declare var0 slot0 loc0
block0(v0: i32, v1: i32):
    v2 = iadd.i32 nsw v0, v1 dbg loc0
    return v2 dbg loc0
}
```

A `debug declare` line in a function says where it keeps a variable: a stack
slot or a value holding its address. A type may name a later type, as a
structure's member points back at the structure; the verifier checks that it
exists. `at` names the call an inlined location's instruction was copied for. The
verifier checks that a location exists and that its chain of calls ends in the
function holding the instruction.

### Verifier

The verifier runs after lowering, after every pass in debug and test builds, and
on every parsed test input. It checks:

- every block ends in exactly one terminator, and no terminator appears earlier;
- operand types match each instruction's rules, and flags are legal for the
  opcode;
- each edge passes as many arguments as the target has parameters, with matching
  types, and duplicate edges to one block pass identical arguments;
- every use is dominated by its definition (dominators from the iterative
  Cooper-Harvey-Kennedy algorithm), where the unwind edge of a `try` leaves
  its block before the guarded call, so nothing the call or a later
  instruction defines is available along it;
- a `try` guards a call (pre-ABI, the instruction right before it), its
  normal edge goes to an ordinary block and its unwind edge to a landing
  block, which starts with `landing_pad`, has no label, and only unwind
  edges enter;
- labels name distinct blocks other than the entry; `block_addr` names an
  existing label; an `indirect_br` lists distinct labeled blocks; a label
  relocation names a label of a defined function;
- a debug location exists, and its chain of inlined calls ends in this
  function;
- the profile's constraints: no `va_arg` post-ABI; each aggregate kind only in
  its profile, on a `ptr` parameter, results on parameter 0 of a signature
  without a result, and layout scalars within the aggregate; each extension
  only in its profile and on an `i8` or `i16` parameter or result. A post-ABI module
  prints an `abi lowered` line, which the interpreter reads to lay out
  `va_list` for the target.

## From the front end to the IR (lowering)

### Inputs

Lowering reads `SemanticTranslationUnit<'tu>` and the syntax tree it annotates.
The readiness audit found that most of what lowering needs is retained: a typed
record for every expression (`ExpressionInfo`: type before conversion, value
category, resolved binding, bit-field information, operation type, folded
constant), the conversion records applied to each operand in order, every
binding with storage duration and linkage, and the type graph with target
layouts and member offsets.

Inline body emission is decided by semantic analysis and consumed by lowering:
C99 inline-only bodies and GNU89 `extern inline` bodies remain external
declarations in IR, so uninlined calls and addresses refer to the external
symbol. An `always_inline` one (without inline assembly) is also lowered as
an internal `name.always_inline` function, marked `alwaysinline`, that
direct calls name; addresses keep the external symbol. The copy records the
external function it stands for (`inline_copy_of @name`): the LLVM back end
emits its body as that function's `available_externally` definition and
points the copy's uses at it, as Clang emits the inline definition, so
LLVM's always-inliner makes Clang's choices (a recursive body is not inline
viable, and its calls reach the external definition). bcc's optimizer
expands the copy where it can; for the interpreter and the native back end,
`optimizer/always_inline.rs` then repeats the always-inliner's walk (module
order, with a copy in its external function's place, and inline viability
rechecked as each expansion can make a body call itself) and points every
call that still names a copy at the external function, so every back end
reaches the same definition: a recursive `__forceinline` function calls the
external definition at O0 on all of them (#109). The walk expands every
internal `always_inline` function as well, ordinary or nested, as LLVM's
always-inliner and GCC do at -O0, so the frame and return addresses such a
body takes are its caller's on every back end. The interpreter links
nothing else, so such a call stops it with an undefined-function trap, as
the program alone fails to link with Clang; it stops plain inline-only
calls the same way. A plain inline-only body (without inline assembly,
`noinline`, or a call of its own symbol through an assembler label or a
builtin, Clang's `isTriviallyRecursive`) is lowered too, as a copy named
`name.inline` that nothing calls: LLVM emits it as the external function's
`available_externally` body, so LLVM's inliner can expand it at O1 and above
as Clang's does and drops it at O0. Under `--opt=bcc` the copy is lowered on
every back end, and bcc's inliner expands a call of the external function
from the copy's body, under its usual size budget, as LLVM expands an
`available_externally` body (a recursive copy is not expanded); the call
stays a call of the external function wherever it is not expanded. The
interpreter and the native back end then drop the copies
(`resolve_inline_copies`), and so does the LLVM back end when its own
pipeline does not optimize (`--llvm-codegen-only`, or O0), where Clang
would emit no such body. So a program whose inline-only functions have no
external definition links with the optimizer on as with GCC and Clang at
`-O2` (`gcc.dg/pr48837`), and fails to link without it as at their `-O0`.
Lowering refuses nothing for these bodies: if the unit does not lower with
them it is lowered again without. A GNU `weak` inline definition is a weak
definition, emitted where it is referenced, as Clang gives it weak linkage
before inline-only emission. A function whose body uses GNU
`__builtin_va_arg_pack ()` or `__builtin_va_arg_pack_len ()` (glibc's GCC
fortify wrappers) is not lowered once: each direct call calls an internal
`alwaysinline` copy, `name.va_arg_pack`, specialized for the call's promoted
anonymous argument types, which it takes as extra parameters. In the copy the
pack expands to those parameters at a call whose last argument it is, the
length is an `iconst`, and `fold`, `simplify-cfg` and `dce` run on it right
after lowering, at every optimization level, so a guarded call of an `error`
function disappears as GCC folds it when it inlines. Copies are lowered on
demand by a liveness walk once every definition is lowered
(`lowering/argument_pack.rs`): it starts at externally visible, `used`,
alias-target, inline-copy, constructor and initializer-addressed functions
and follows calls and addresses through lowered (and, for copies, folded)
bodies, relaxing each copy's nesting depth to the shallowest live path at a
fixed point, so a copy that only a folded branch or an unreached internal
helper requests stays a bodiless declaration that nothing names, the
64-copy nesting limit counts only the shallowest live path, and internal
bodies left unreached are dropped, as GCC drops them at -O2. The function's
own body is lowered when it is an external definition, or internal and
`used` or with an address live code takes; in any of these a pack it
evaluates is an error, as in GCC. A copy's object-size queries of its
parameters are IR `object_size` operations, answered once the copy is
expanded into its caller ([Object sizes](#instructions)), so glibc's
`snprintf` wrapper checks the caller's buffer as GCC's does after inlining;
the same holds for every other `always_inline` wrapper (`memcpy`, `strcpy`,
`read`) in GCC and Clang mode. Known deviations from GCC, which finds the pack after constant folding:
bcc sees through parentheses, `__extension__`, casts and unary `+` that keep
the type, generic selections, and `*`, `&` or a same-type cast on the
callee, but not arithmetic (`0 + pack`) or a comma before the pack; and the
liveness walk runs at every optimization level, so dead code GCC keeps at
-O0 (and then fails to link or diagnoses) is dropped. Functions carry
their inline control in IR (`noinline` for GNU `noinline` and, under
GCC's identity, `noipa`, which Clang's identity does not know;
`alwaysinline`), which the inliner and the LLVM back end honor. Plain GNU89 `inline` and `static inline` bodies are lowered normally.
The interpreter and LLVM therefore share the same decision, at -O0 too: the
walk in `optimizer/always_inline.rs` runs in every module with an
`always_inline` body, for the native back end, the interpreter and
WebAssembly, so `__builtin_frame_address(0)` and
`__builtin_return_address(0)` in such a body give its caller's, as with LLVM
and GCC (before 2026-12-10 it ran only in a module with an `always_inline`
inline copy or weak definition, and those back ends kept an internal
function's calls). An internal `always_inline` function that nothing names
once its calls are expanded (no call, address, initializer, alias,
constructor or `used`) then loses its body, at -O0 and after `--opt=bcc`,
as GCC and LLVM's always-inliner emit no code for it; before that the native
back end assembled the label of an assembly statement in such a function
twice, in the copy and in the kept body, and the assembler refused the unit.
Two copies in one unit still define the label twice, as with GCC. What still
differs from GCC 13.3 at -O0:

- GCC keeps an inlined `alloca` until the caller returns, so a call in a
  loop grows the stack (100,000 calls allocating 4 KiB each overflow it);
  the walk brackets the copy with a stack save and restore, as LLVM's
  inliner does, so the storage goes where the call would have returned.
  A variable-length array is released at the end of its block by all three.
- The functions GCC refuses to inline (see
  [nested functions](#gnu-nested-functions-2026-10-30)) keep their calls.

The walk reads each function once, expanding a block's calls together
whatever bodies they name and then reading only the copied blocks for the
calls they brought (which calls are expanded does not depend on the order: a
body has had the steps before its own, so a copy brings no call that an
earlier step should have expanded). Finding each body's calls by reading the
caller again made one function calling 16,000 different one-line bodies take
25 s where keeping the calls took 5 s; it takes 4 s (debug builds).
The walk costs time in proportion to the code it copies: a function of 4,096
`_mm_add_epi32` calls compiles in 2.6 s natively at -O0 where keeping the
calls took 1.7 s, and 16,384 calls in 6.1 s against 4.6 s (debug builds).
Internal functions
and objects are planned in `lowering/module_items/reachability.rs`: external
definitions seed an explicit worklist over retained semantic entity references,
as do constructors, destructors, aliases and their targets, and `used`
entities, which Clang emits without references.
Calls, function addresses and object initializer references reach internal
definitions transitively. Unreferenced static objects do not seed the worklist;
their initializers therefore do not force function emission. Unreachable
function signatures and bodies are not lowered, so unsupported vector or
assembly implementations in system headers do not refuse otherwise supported
programs. Unevaluated `sizeof`, `alignof` and `typeof` references are excluded
by semantic analysis; VM typeof operands retain their runtime references.
See
`language-standards.md` for mode overrides and the per-function `gnu_inline`
attribute. C99 §6.7.4p6-7 (pp. 112-113; PDF pp. 124-125), §6.9p5 (p. 140;
PDF p. 152), and [GCC Inline](https://gcc.gnu.org/onlinedocs/gcc/Inline.html).

Creation order follows definitions already emitted because of `used`, a
constructor or destructor even if a later declaration makes an inline body
external. Plain C99 inline-only bodies are not created at O0 merely because
`used` is written. A block-scope static initializer contributes only values
whose bits survive later initializer replacements, in final element order; retained references carry
their containing initializer-value identity for this query. Its enclosing
function is indexed once per scope, so nested block statics do not repeatedly
walk their ancestry. GNU range replications copy the source value identities
before subsequent replacements; a uniform contiguous range stays one interval,
and other ranges visit no more elements than static emission itself.
These rules affect creation order, independently of ordinary reachability and
of the stacked local-static elision work.

### Retained semantic interfaces

Lowering consumes typed expressions and conversions, bindings and definitions,
resolved members/types, function records and the M1 control/lifetime graph.
Each function has an explicit semantic identity/root and parameter aliases.
Each lowerable statement, label and jump must have its retained fact; a missing
record produces a `MissingFact` internal error carrying source provenance.

**M1 is complete.** Semantic analysis produces execution regions and transitions;
lowering maps semantic labels and loop/switch owner IDs to IR blocks and VLA region
IDs to SSA stack tokens. It no longer indexes VLA scopes, reconstructs label/parent
maps, invents pointer/binding region IDs, walks switch bodies to rediscover cases,
or recasts case endpoints. Lexical name scopes and execution regions remain distinct.

**M2 is complete.** Lowering consumes declaration occurrences, parameter facts,
identity-indexed type names, runtime-bound records and the shared size-formula DAG.
The declarator `(name, source_vectors)` index and initializer association walk are
deleted. Semantic inspection no longer joins parameter minima by provenance.
Runtime allocation, sizeof and strides emit the retained formulas, and casts and
size queries schedule their retained site actions. M1 had already removed the
consumer type-name search and bound-discovery type walk; those remain absent.

**M3 is complete.** Lowering consumes bottom-up designation summaries,
`CallFacts`, `StatementExpressionFacts` and `MemberFacts`. Calls use their retained
direct/indirect/builtin classification, point-of-use type/shape and argument
conversion references. Function pointers and conversion-changing wrappers retain
their indirect behavior. GNU blocks schedule retained outer labeled tails and
prefixes; member queries index owning tags/fields and retained access facts.
The linear address-use scan queries designations and calls. Consumer selection
walks, repeated direct-callee checks, tail reruns and owning-record recovery are
deleted; selection/tail helpers are private to semantic analysis. Missing facts
produce provenance-bearing `MissingFact` errors. Open-external ABI policy remains
later migration work.

**M4 is complete.** The phase-neutral `src/builtins.rs` registry owns scalar and
library contracts, exact spelling/ID lookup, signatures, feature/naming policy,
operand evaluation/conversion/constant rules, effects and library equivalence.
`BindingOrigin` preserves user shadowing before intrinsic lookup. Named scalar,
library and varargs calls, plus keyword varargs and offsetof, retain
`BuiltinCallFacts` inside `Callee::Builtin`: descriptor, checked operation,
normalized operands and result/operation types. Lowering schedules those operand
modes and dispatches the checked operation. Scalar name redispatch, the synthetic
varargs `Builtin` AST adapters and varargs storage rediscovery are deleted. ABI
classification and cursor movement remain downstream. Atomic builtins now use
the neutral registry and retain object types and memory-order operands for
execution. Scalar/library support is tested against the registry on every
current target and environment.

**M7 is complete.** Lowering queries finalized entity records for effective
symbol requests, known definitions/open calls, inline-body permission,
returns-twice and `FunctionEnd`. It retains IR symbol collision checks,
reachability and ABI projection. Host signature validation shares neutral
builtin contracts and continues to reject malformed textual IR independently.
See the [M7 receipt](docs/research/semantic-facts-m7.md).

**M6 is complete.** The x86, vector and type-generic families are registry
descriptors too, and `__has_builtin` queries the registry. Their operations are
`Semantic` (folded or selected by semantic analysis) or `Family` (expanded by
identity in `lowering/x86.rs`, `lowering/vectors.rs` and
`lowering/elementwise.rs`); neither retains a checked instance. A family member
lowering does not expand, and an opaque binding, reach the same refusal as
before (an unsupported builtin, or its unanalyzed type), never an external
symbol. Lowering's
keyword scheduling still matches the keyword of a varargs, offsetof or
`choose_expr` form.

**M8 is complete.** Automatic and static initializers store by the
`InitializerPlan` semantic analysis retained for each accepted initializer
(`sema.initializers.plan`). `initializers/plan.rs` replays its operations as
source-ordered leaves at absolute offsets: a range `Repeat` runs once per
element with an explicit cursor, a changed union `Select` becomes the reset
zero leaf `CoverageIndex` expects, and a whole `Copy` forgets the selections
inside it. A static `Copy` that a `Select` follows in the plan then selects
the members its value does (a compound literal's or whole named constant's
own plan, replayed, or the member semantic analysis chose for a cast to a
union, `SemanticTranslationUnit::union_cast_member`), as GCC folds it into
the object's constant: in
`struct { union { int n; struct { short lo, hi; } s; } j; } o =
{ .j = (union J){ .n = 1 }, .j.s.hi = 5 }` the selection of `s` zeroes the
copied `n`, and selecting the same member keeps the copy's bytes. An
automatic copy keeps its bytes for any member, as in Clang. A range whose
first element records a copy's members still copies that element to the
others when no `Select` of the plan can reach the range's bytes
(`SelectionReach`: each selection's union offset, spread over the ranges
around it), since no selection then compares with them. Selections are
looked up by offset and union type at once (`UnionSelections`), and also
listed by offset, so a copy forgets those inside it by looking at no more
offsets than it has bytes. Automatic emission keeps the coverage-indexed zero gaps and
evaluates each ranged `InitValueId` once, remembering its converted value;
static emission maps the same leaves to bytes and relocations. The second
current-object machine (`Walker`, `leaves`, its field-name designator search,
braced-scalar and whole-copy classification) and the expression-address
counting that chose which range values to remember are deleted. Lowering
refuses a plan operation whose destination it cannot represent (a vector,
binary128, an unmodeled type, an empty scalar brace pair) with the refusal
the walker gave.

A range's later elements copy its first (issue #82) when the first
element's leaves select no union member and write one run of whole bytes:
every later element would get the same bytes and relocations from them.
Replay then ends with one `Leaf::Replicate` instead of a leaf per element,
so `{ [0 ... 999][0 ... 999] = 0 }` is one store and two replications.
Static emission copies the run's bytes and relocations into the buffer,
doubling adjacent copies, and an all-zero object still becomes `zero`. An
automatic range of at least 16 elements whose run is the whole element and
is not volatile becomes one `fill` of zero, or `copy` instructions that
double the initialized elements (at most 64); shorter or volatile automatic
ranges, ranges that select a union member, a whole copy that would forget a
later element's selection or whose value's members a later selection reads,
and partial-byte runs are still replayed element by element. Copied ranges keep exactly the bytes, relocations and effects
of element stores; `lowering/tests/ranges.rs` compares both forms and
counts the replay work of 2^20-element ranges.

An automatic initializer whose every leaf writes only zero bytes (implicit
zeros, integer constant zeros, and positive floating zeros, including an
integer zero converted to a floating type) is one `fill` of the whole
object, as Clang's `memset` is. Otherwise the 48 bits after an x87 `long
double`'s 80 value bits are padding, which the zero gaps cover like the
rest. A typed `f80` store of `{0}` into a union would otherwise give
LLVM's SROA an `f80` view through which it copies a later member's bytes on
the x87 stack, which does not keep every bit pattern (gcc.dg/torture/pr58416.c).

**M5 is complete.** Effects-only evaluation (an overflow predicate's third operand
and the statements of a GNU block inside it) interprets retained
`EffectRecipe`s: nothing, evaluate-and-discard, the node's type-site actions and
child uses, a single branch on a condition with optional arms, or the
statement-expression body in effects mode. `builtin_effects.rs` no longer
inspects operators, volatility, ICE state or selections, and never consults a
purity predicate. A branch with one empty arm uses one effects block and the merge
block, the same shape short circuits already had; an omitted conditional, or a
conditional with one effect-free arm, now takes that shape too. A missing summary
or recipe is a provenance-bearing `MissingFact`.

Symbolic constants and final symbol/function policies remain later migration
work.
Some consumers therefore still inspect syntax in those families. See
[semantic-analysis.md](semantic-analysis.md) for producer/query contracts and the
[M1 receipt](docs/research/semantic-facts-m1.md),
[M2 receipt](docs/research/semantic-facts-m2.md),
[M3 receipt](docs/research/semantic-facts-m3.md),
[M4 receipt](docs/research/semantic-facts-m4.md),
[M5 receipt](docs/research/semantic-facts-m5.md),
[M6 receipt](docs/research/semantic-facts-m6.md) and
[M8 receipt](docs/research/semantic-facts-m8.md) for checks and corpus comparisons.

### Atomic execution

`_Atomic` objects use memory storage. Ordinary reads and writes are sequentially
consistent atomic operations; compound assignments and increments retry a
compare-exchange against the observed value, evaluating the lvalue and right
operand once. The loop loads and compares the object's own representation:
each attempt converts the observed value to the computation type, operates,
and converts the result back (C11 §6.5.16.2p3), so `_Atomic float` `+=` a
`double` adds in `double` and `_Atomic int` `-=` `0.5` subtracts in `double`.
An integer object with a `_Float16`, `__bf16` or `_Complex _Float16` operand
converts straight to `float`, the operation runs in `float` or `float _Complex`,
and the result (its real part, for a complex one) converts straight back, under
both identities, atomic or not, as GCC and Clang do. The bundled Clang 23
miscompiles atomic integer objects updated by floating operands (it computes
`+=` and `-=` in the integer type and treats narrow or negative signed values
as unsigned in its loop), so `tests/fixtures/programs/atomic_compound_integers.c`
takes GCC 15 as the reference for every identity.

A complex object is held as its two parts and accessed whole, as the array
of real and imaginary part C lays it out as (C99 §6.2.5p13). One of 2, 4, 8
or 16 bytes (`_Complex char` to `double _Complex`, and `long double _Complex`
on MSVC, where it is 16 bytes) moves as one integer whose low half is the real
part: a load, store, exchange or compare-exchange of that width, which for 16
bytes both native back ends make through libatomic's `__atomic_*_16`, as for
`__int128` and as GCC 14 does.
A 32-byte x87 or binary128 `long double _Complex` takes the byte operations
(libatomic's generic `__atomic_load`, `__atomic_store`, `__atomic_exchange`
and `__atomic_compare_exchange`), its parts stored to and loaded from a
buffer around them, as GCC 14 compiles it; the WebAssembly back end refuses
it, as any compare-exchange without a lock-free size. Sizes and alignments
are GCC's and Clang's (`_Atomic(float _Complex)` 8 aligned to 8, `double
_Complex` 16 to 16, x87 `long double _Complex` 32 to 16). A compare-exchange
compares the object's bytes, so an x87 value with other padding bytes than
the expected one's may fail once and refresh the expected value, as in GCC.
Footnote 113 of C11 asks that floating-point exceptions of the discarded
attempts of a compound assignment be discarded too (GCC holds and restores the
environment around its loop, `__atomic_feraiseexcept`); bcc, which does not
model the floating environment (`FENV_ACCESS`), keeps them, for complex
objects as for real ones. `tests/fixtures/programs/atomic_complex.c` checks
every operation against GCC on each back end.

An atomic object lowering knows to sit below the alignment of its size, as
a member of a packed structure does, takes the byte operations at every size
for its loads, stores, assignments, compound assignments and `++`/`--`: no
instruction makes such an access atomic, and GCC and Clang call libatomic's
generic routines for it (GCC manual, "`__atomic` Builtins"); its value is
stored to or loaded from the buffer around them. A builtin reaches the object
through a pointer, whose type promises its alignment. A structure smaller
than its atomic object (a 12-byte one's is 16 bytes) is copied into an object
of the atomic size before a byte operation stores it, which then never reads
past the structure, and a compound assignment or `++`/`--` seeds its loop from
the bytes its operand's read loaded: one read of the object, as in GCC, which
a volatile object makes observable. A read-modify-write builtin on such an
object (`atomic_fetch_add` and the other `<stdatomic.h>` fetches, GCC's
`__atomic_fetch_OP` and `__atomic_OP_fetch` for `add`, `sub`, `and`, `or`,
`xor` and `nand`, the `__sync` ones, and the minimum and maximum) reads it
with the generic `__atomic_load` and updates it by the same loop of the
generic `__atomic_compare_exchange`, retrying from the value it found, as
Clang emits it; the library routines are sequentially consistent, which
every requested order allows. GCC 13 and 14 instead issue the
`lock`-prefixed instruction on the misaligned address, which x86 executes
atomically only with a bus lock (a split lock, which recent kernels may
trap). The legacy `__sync_bool_compare_and_swap` and
`__sync_val_compare_and_swap`, which take the expected value itself, compare
from a buffer holding it with the generic `__atomic_compare_exchange`; the
buffer ends holding the value the object had, which the second returns.
`tests/fixtures/programs/atomic_packed.c` checks them against Clang (GCC 13
and 14 crash on its `double _Complex` member).
C11: §6.5.16.2 paragraph 3 and footnote 113, pp. 103-104; PDF pp. 121-122.

`<stdatomic.h>`, the modeled `__c11_atomic_*`, `__atomic_*` and
`__sync_*` spellings share the builtin registry. Compare-exchange updates the
expected buffer only on failure; weak operations may use a strong instruction.
Pointer fetch offsets follow each family: C11 scales by the element size, while
GNU and legacy sync offsets are bytes. Signed fetch arithmetic wraps.

LLVM emits real atomic instructions and fences. A generic `__atomic_*` call on
a scalar of 1, 2, 4 or 8 bytes aligned to its size moves the value through the
caller's buffers into one scalar instruction, as GCC and Clang expand it. An
array, structure, union or vector keeps the byte operations at every size: its
padding and unstored members are poison bytes, which a scalar read of the
object would spread to the members it holds. Generic buffers and large
objects call the platform `libatomic` ABI; executable linking adds `-latomic`
for buffer, 128-bit or under-aligned atomic operations. Objects using those paths
require the same runtime at final link. On Linux, an `__atomic_is_lock_free`
(or `__c11_atomic_is_lock_free`) whose size is not one that is always lock
free calls libatomic's `__atomic_is_lock_free (size_t, const volatile void *)`,
as GCC and Clang do, so the processor's answer is the library's and a
program may supply the routine itself (GCC's `atomic-lockfree`); its `bool`
is read unnormalized, as GCC reads it. As with GCC and Clang, that call is
the program's to link: it passes `-latomic` (forwarded in order with the
other inputs on both back ends) or defines the routine; neither driver adds
the library for it, and a weak reference to it stays null. Other targets
keep the inline answer (1, 2, 4 and 8 bytes at an aligned address). The
interpreter answers as libatomic does on x86-64: an object within one
aligned 8-byte word is lock free.
Windows native execution of these paths
requires a compatible libatomic installation; interpreter coverage of the
Windows data model does not verify that runtime. The interpreter executes each
operation as one indivisible step in its single-threaded model, including
x87 `f80` operands; LLVM supports the x87 object representation through padded
memory.
The native back end selects the standard C11-to-x86-64 mapping: `mov` for
loads and relaxed or release stores, `xchg` for sequentially consistent
stores and exchanges, `lock xadd`, `lock cmpxchg` and `lock` arithmetic, a
`lock cmpxchg` loop for the other read-modify-writes, and `mfence` only for
sequentially consistent thread fences. Like LLVM without `cmpxchg16b`, it
calls libatomic for `i128` and byte-buffer operations, and its driver then
links `-latomic`. The LLVM back end inlines `cmpxchg16b` where the command
line has it: `-march=x86-64-v2` and later or `-mcx16`, unless `-mno-cx16`
comes last, as in GCC and Clang, which `__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16`
follows (`target/x86_features.rs`). It refuses floating minimum and maximum, `i128` minimum and
maximum, and an atomic access of IR from elsewhere aligned below its
size, which lowering never gives it (`isel/atomic.rs`;
`docs/design/native-backend.md`, "Atomic operations").
Evidence (2026-10-26): GCC 15.2.0's `gcc.dg/atomic` run tests, through
`scripts/run_gcc_torture_execute.py` for Linux, pass 34 of 48 on both
native arms, up from 3, as many as LLVM at O0; the rest fail on every arm
(front end, compile-only tests without `main`, and atomic complex values,
which lowering refused until 2026-12-14). The
native end-to-end program `atomics` matches the interpreter and LLVM, and
`tests/fixtures/programs/atomic_threads.c` keeps its counters exact with 1,
4 and 8 threads under both back ends. The counters drift once the `lock`
prefixes are removed from the listing.

### Algorithm

Lowering walks each function body with an explicit work stack, like semantic
analysis, and builds IR with a function builder:

- **Locals.** A pre-pass marks locals whose address is taken (`&x`, array decay,
  aggregates, `volatile`). Those get stack slots. A `setjmp` (or GCC's
  `__builtin_setjmp`) in the function changes nothing here: C99 §7.13.2.1p3 makes a non-volatile local changed
  between `setjmp` and `longjmp` indeterminate, so it may stay an SSA value.
  Every other scalar local is an SSA *variable* handled with Braun et al.'s
  algorithm: `def_var` on assignment, `use_var` on read, and `seal_block` once
  all predecessors of a block are known (loop headers after their back edge;
  label blocks at the end of the function). The recursive `readVariable` of the
  paper becomes Cranelift's explicit-stack formulation.
- **Expressions** produce either a value or a *place* (an address, plus bit-field
  information when the place is a bit-field). The conversion records drive the
  rest: an `Lvalue` conversion is a load (or a variable read), `ArrayDecay` takes
  the place's address, `Arithmetic`, `Assignment` and `DefaultArgument`
  conversions become `sext`/`zext`/`trunc`/float conversions chosen from the
  source and target scalars.
- **Short-circuit and conditional operators** become control flow with a block
  parameter carrying the result.
- **Statements** become blocks: `if`, loops, `break`/`continue` targets on a
  stack, `switch` from sema's sorted case list, `goto` through a label-to-block
  map, `return` with its recorded conversion.
- **Objects with static duration** become globals. Their initializers are
  evaluated by sema's constant evaluator into bytes and relocations.
- **Calls** pass arguments after their default-argument or assignment
  conversions; unprototyped calls use the promoted argument types.

### Prototype

The first lowering covered: integer and pointer arithmetic, comparisons, casts
between integer types, `&& || ?: !`, assignment and compound assignment, `++`
and `--`, local scalars (SSA and address-taken), arrays and structs in stack
slots with member access and subscripts, direct and indirect calls, structures
and unions passed and returned by value, string literals,
`if`/`while`/`do`/`for`/`break`/`continue`/`return`, and file-scope functions.
It rejected anything else with a "not yet supported by lowering" diagnostic
rather than producing wrong code.

Lowering now covers what the rest of this section and the dated sections
below record: `switch`, `goto` and computed `goto`, floating, complex and
`_BitInt` values, bit-fields, static initializers, variadic functions,
variable length arrays, atomics, GNU vectors, nested functions, inline
assembly and the builtin families. The refusal remains for what is left:
`Construct` and `LoweringErrorKind` in `src/lowering/errors.rs` list every
construct lowering names, among them MSVC `__asm`
blocks and structured exception handling, the types semantic analysis does
not model (decimal floating types, for one), and builtins without a contract.

GNU assembler labels select the IR symbol name of functions and static-duration
objects, and propagate across linked declarations. Labels must be nonempty,
NUL-free UTF-8. On an automatic object the label names a register: a GNU
local register variable (`register long x asm("rdi")`, GCC manual, "Local
Register Variables") is an ordinary object (`EntityFacts::register_variables`)
except as a general-register `asm` operand, whose constraint lowering narrows
to that register when the object is declared `register`, as GCC and Clang
place it (without `register` both ignore the label); GCC's names are accepted (`rax`
to `rdi` in every width, `ah` to `dh`, `r8` to `r15`), with or without `%`.
A register outside the operand's class leaves the class alone. On a
file-scope `register` object the label makes a GNU global register variable
instead, which is the register itself ("GNU global register variables"). Semantic completion
retains decoded requests and their inheritance; lowering checks IR symbol
collisions and reports retained capability refusals. Semantic analysis resolves
calling-convention modifiers on every declaration and type name, including
typedefs and abstract function-pointer types. It accepts the target's default
(`ms_abi` on Windows, `sysv_abi` on Linux) and the conventions bundled Clang
ignores on x86-64 (`stdcall`, `cdecl`, `fastcall`, `thiscall`, `regparm`). Other
conventions, such as the opposite target ABI or `vectorcall`, are refused.

Floating point and bit-fields are lowered as well. `float`, `double` and
`long double` become `f32`, `f64` and, on the x86 GNU targets, `f80` (`long
double` is `f64` on MSVC); arithmetic is `fadd`/`fsub`/`fmul`/`fdiv`/`fneg`,
comparisons are ordered `fcmp`s except `!=`, which is `une` (`<`, `<=`, `>` and
`>=` signaling ones under the GCC identity; see
[Signaling floating comparisons](#signaling-floating-comparisons-2026-12-12)), and conversions are
`sitofp`/`uitofp`/`fptosi`/`fptoui`/`fpext`/`fptrunc` (a value converts to
`_Bool` by comparing with zero). Floating constants and static initializers use
sema's folded values, rounded to the destination format. Real and complex
binary128 (`__float128`, `_Float128`) lower to `f128` with the same
instructions; a folded binary128 constant becomes `fconst.f128`, and complex
products and quotients call `__multc3` and `__divtc3`. `_Float16` is `f16` in
memory, arguments and results, and its values compute in `f32`
(`lowering/half.rs`): an `Operand::Excess` carries an `f32` result of `+`,
`-`, `*`, `/` or unary `+`/`-` with the range and precision it is evaluated
to, `pop` rounds it with `fptrunc.f16` for every consumer that does not ask
for it, and the operators read it with `excess`, so `a * b / c` rounds once.
Under the GCC identity conversions to other types, comparisons, `?:` (an
`f32` merge parameter), the comma operator and a folded constant keep the
excess too, and an integer operand converts straight to `f32`; Clang's rule
rounds at all of those. An integer converts to or from `f16` through `f32`,
which is exact wherever binary16 is finite. `__bf16` is `bf16` and follows
the same rules; a `__bf16` operand of a `_Float16` operation, which
outranks it, converts straight to `f32` for GCC, as an integer operand
does, so one beyond binary16's range stays finite, and is rounded to `bf16`
and then to `f16` for Clang. An integer
becomes a `__bf16` as the claimed compiler converts it: through `f32` for
Clang, rounding twice as LLVM does, and once for GCC, through `f64` (32 bits
or fewer), `f80` (64 bits) or `sitofp.bf16` (`i128`). Other `bf16`
conversions go through `f32`. `_Complex _Float16` is a pair of `f16` parts
computed in `float _Complex`: an excess is a complex pair of `f32` parts
typed as the complex half, which `settle` rounds; products and quotients
call `__mulsc3` and `__divsc3`, as both compilers do, and the excess ends
where a real `_Float16`'s does (GCC's `?:` merges it in two `f32`
parameters). Under GCC, a plain half converted to the other half type is
widened to `f32` without rounding (`widen_plain`); a cast leaves such a
value, a store rounds it, and so does the conversion of a `?:` arm to
`_Complex _Float16` unless either arm is an excess-precision expression
(`excess_expression`, recorded per arm in `conditional_arms`); `+` and `-`
of a plain value give a widened one. A folded plain half constant is a
`Value` in its own format, so it converts as GCC's constant folder converts
it, unless GCC's parser would not have folded it (`folded_constant`): then
it converts as a run-time value. Clang's `__fp16` is `f16` storage; semantic
analysis promotes its values to `float`.

A `_BitInt(N)` of up to 128 bits is the IR integer of its storage size
(`i8` to `i128`, `Repr::Int` with its `width`), kept extended from N bits by
its signedness: `normalize` re-extends after `+`, `-`, `*`, `<<`, unary
`-` and `~`, increments, conversions to the type, and every value read from
outside (loads, parameters, call results, `va_arg`), whose padding bits are
unspecified. The other operations keep extended operands extended. On the
x86-64 targets a 65-128-bit argument or result is described to ABI lowering
as the aggregate of its two 64-bit limbs (`lowering/bit_int.rs`), which
System V passes in two general registers or 8-aligned on the stack and
Win64 by reference and `sret`; WebAssembly passes the `i128`. A wider
`_BitInt` is `Repr::Aggregate`: an object of its 64-bit limbs whose value
is its address, as a structure's is, so calls pass it as an aggregate of
its size (in memory on both x86-64 conventions). Its operations write fresh
objects, inline for conversions to and from integers of at most 128 bits
and otherwise through calls to the routines of
`lowering/wide_bit_int/runtime.c`, which lowering declares as internal
functions without bodies, named `bcc.bitint.*` so that no C function can
take their names. A result's stack slot is reused once an operation has
read it and at the next statement (`release_wide`,
`free_wide_temporaries`), and a function needing more than 6 MiB of them
is refused. After lowering, the middle end compiles that C
runtime with bcc for the unit's target when a module calls one of them and
moves the bodies the module reaches into it
(`wide_bit_int::runtime::link`), before the optimizer runs, so every back
end sees ordinary internal functions. They are `noinline`: each is a loop
over limbs, and expanding one at every wide operation made LLVM's `-O2`
spend most of its time on the copies. `language-standards.md` ("`_BitInt`
types") records the semantics and the GCC and Clang ABI facts.

Complex scalars use two immutable SSA component values retained in a sparse
arena table; taking an lvalue's value immediately loads both components.
GNU `__real__` and `__imag__` preserve component lvalues, packed alignment and
volatile access. Conversions, comparisons, truth, assignments, conditional
values, initializers and direct/indirect calls operate on both components.
The usual arithmetic conversions preserve real/complex domains while finding
the common real precision, so adding a real value preserves the imaginary
component's signed zero. Complex multiplication and division use the target's
`__mul[sdx]c3` and `__div[sdx]c3` runtime helpers; constant folding uses a native
C bridge in the selected component precision rather than a denominator-square
formula.

Call boundaries materialize fresh complex objects and retain a top-level scalar
ABI flag. This differs from an ordinary record of two real members: System V
complex `long double` returns two x87 values at offsets 0 and 16 in a 32-byte
return area, while a same-layout record uses a hidden result pointer.
`ResultRegisters` records that second offset explicitly. Complex meaningful
bytes are never frozen during argument packing; padding remains unspecified.
Register parameters carry scalar `noundef` contracts. Memory parameters retain
the complex descriptor and its meaningful-byte definedness contract. Complex
register results retain the `complex` marker, suppressing aggregate byte-freeze
refinement while still allowing unused indeterminate returns without an
immediate return `noundef` contract.

The default interpreter host bridges F32/F64 arithmetic helpers through real
scalar inputs and host output temporaries and implements `crealf`/`creal` and
`cimagf`/`cimag` extraction, including target ABI coercions. LLVM supports x87
complex arithmetic and transport; the interpreter extracts x87 parts with
`creall`/`cimagl`, runs libgcc's `__mulxc3` and `__divxc3` on the software
x87 model (the routine that folds a `long double _Complex` constant) and
glibc's `cabsl` and `cargl` as `hypotl` and `atan2l` (with their `errno`), and the native
backend retains its existing explicit F80 arithmetic limitation. This does not implement the
complete complex math library or GNU complex conjugation
and increment/decrement extensions. Atomic complex objects are atomic objects
like any other of their size (see "Atomic execution" above).

## The optimizer

A fixed pipeline in one function, with analyses computed explicitly (as QBE and
Cranelift do) rather than a pass-manager framework. Every pass is checked by the
verifier, and the interpreter checks that a test program's result is unchanged.

The command line exposes `--passes=<list>` for ablation, a global transformation
counter for bisecting a miscompile (`--opt-bisect-limit`), per-pass timing, and
`--print-after-all`.

**Prototype:** eleven passes: direct-call inlining (`inline`), scalar replacement
of aggregates (`sroa`), stack-slot promotion (`promote`), constant folding
(`fold`), peephole combining (`combine`), CFG simplification (`simplify-cfg`), sparse
conditional constant propagation (`sccp`), dominating-condition integer facts
(`known-bits`), dominator-scoped value numbering (`gvn`), loop-invariant code motion
(`licm`) and dead code elimination (`dce`). When inline is enabled, an explicit-stack
Tarjan walk of the module's original direct-call graph orders callees before
callers and marks recursive SCCs. Each function runs inline once, then the other
passes repeat to a fixpoint (at most eight rounds). Callees therefore finish
cleanup before callers copy them, and newly copied slots are promoted in the
caller. This avoids spending the caller's growth budget again each cleanup round.
An explicit `--passes` list runs in its given order once per function, including
any repeated inline entries; without inline, functions keep declaration order.

Inlining eagerly expands small leaves (at most 30 instructions) and accepts other
defined internal or external callees of at most 100 instructions, including
terminators, after their cleanup. The caller can grow by its original instruction
count or 256 instructions, whichever is larger, with an absolute cap of 2,000.
Every site consumes exactly one `allow()` rewrite, including all block splits,
return joins and copied definitions. Recursive callees, variadic callees,
`va_start` bodies and bodies with labels or indirect branches are refused. Functions
flagged `returns_twice` (lowered from the retained semantic fact, or projected
by the textual parser from the external-symbol catalog), their direct wrappers
and bodies taking their addresses are refused too. A call through a function
pointer carries no returns-twice mark, as in Clang.

Call expansion splits the caller at the call (a block with several calls in
one pass over its instructions, each instruction placed once, so a block of
4,096 calls is not copied 4,096 times), maps entry parameters directly to
arguments, copies every other parameter, instruction, constant and stack slot,
and redirects each return to a continuation parameter (no parameter for void).
Address-taken slots remain independent per call site. Global and function symbols,
access tags and signatures retain their module ids; indirect calls retain owned,
remapped operand lists. Inline runs only in the pre-ABI pipeline. Aggregate-by-value
signatures are currently rejected by lowering; the pre-ABI design represents them
as pointers to caller-owned copies, and expansion preserves those pointers without
inventing ABI copies. Definitions are retained even if their direct calls vanish,
so address references and exported symbols remain intact.

The editable draft supports inserting general non-terminators at a position,
rewriting their records without changing result identity, moving them across
blocks, and owning new call operand lists. Operand reads use the current
records and the replacement map; lowering densely renumbers the live results,
blocks and instructions. Added stack slots and foreign wide constants also live
in the draft arena and are densely copied on rebuild.

`sroa` splits a stack slot accessed only by loads and stores at constant
offsets, and by `copy` and `fill` of constant ranges, into one slot per field,
which `promote` then turns into SSA values. A copy between two slots spreads
the fields inside its range to the other side; overlapping fields, a variable
offset or any other use of the address keep the slots whole. A field moves as
a value, which is poison as a whole where one of its bytes is, so a slot that
lies on a copy path from other memory to other memory is *retained*: it keeps
its memory and every write, so the copy out still moves exact bytes, and its
loads read promoted shadow fields. Bytes of a slot that reaches a copy out but
that no access covers become integer fields, so fills and copies carry them.

`fold` computes integer operations on constants with the IR's poison rules
and applies the identities of one operand. Besides `x + 0` and the like, a
shift of zero (`0 << x`, `0 >> x`) is zero and an arithmetic right shift of
all ones is all ones: a count of the width or more makes the shift poison,
as a violated `nsw`, `nuw` or `exact` does, and the constant refines poison.
`is_constant` of a constant is `true`. Floating arithmetic is not folded.

`combine` rewrites short chains: booleans and their zero extensions
compared with 0 or 1, negated comparisons, branch conditions and select
conditions, boolean selects of constants, two constant bounds of one value
joined by `and`, `or` or the lowered `&&`/`||` selects (one unsigned
comparison of `x - lo`), and nested additions of constants. Its comparison
rules (`combine/compare.rs`) read a condition as the set of relations it
accepts between its operands: less, equal, greater, and for floating
operands unordered. Two comparisons of one operand pair joined by `and`,
`or` or the `&&`/`||` selects are then the comparison accepting the
intersection or union, or a constant: `x < y && x > y` is `false`,
`x <= y || y < x` is `true`, `x <= y && x != y` is `x < y`. A NaN is the
unordered relation, which the ordered conditions reject and the unordered
ones accept, so `x == y && x != y` is `false` for floats (`oeq` and `une`
share nothing) while `x < y || x >= y` is `fcmp ord`, not `true`; signed
zeros need no case, since both comparisons see the same operands. A
comparison is poison exactly when an operand is, so the pair and its
replacement are poison together. With a constant: a zero extension compares
as its operand or is decided when the constant is outside the operand's
range, `x + c1 == c2` is `x == c2 - c1` (addition of a constant is a
bijection in wrapping arithmetic, and with `nsw` the sum is poison where it
wraps) where the comparison is the sum's one use, as in LLVM, since
otherwise both `x` and the sum stay live, and an ordering bound at the
end of the type's range is decided or an equality (`x <u 0` is `false`,
`x >u 0` is `x != 0`). A floating
comparison with a NaN constant is decided, two `f32` or `f64` constants
compare exactly, the negation of an `fcmp` is its inverse condition
(`!(x < y)` is `uge`), and the result of the C library's `fabs`, `fabsf` or
`fabsl` is never less than zero, so `fabs (x) < 0` is `false` and
its inverse, `fcmp uge`, `true`: the callee must be an external function
of that name and type that the module does not define and that
`-fno-builtin` or `-ffreestanding` does not hand to the program (C99
§7.12.7.2; `fabs (-0)` is +0 and `fabs (NaN)` a NaN, annex F.9.4.2). The
floating rules remove comparisons and with them the invalid exception a
signaling comparison raises for a NaN, as GCC's folds do without
`FENV_ACCESS`; a comparison that replaces two is signaling if either was,
and the inverse of a signaling one is signaling (see
[Signaling floating comparisons](#signaling-floating-comparisons-2026-12-12)).
They do not apply in a module whose floating environment is observable
(below).

**The floating environment.** `Module::floating_environment_access` says
that the program may read the floating exception flags or run under another
rounding mode: `-fsignaling-nans`, `-ftrapping-math` given on the command
line (Clang's strict exception behavior; the default, where GCC assumes
trapping math and Clang does not, is not it), or a
`#pragma STDC FENV_ACCESS ON` anywhere in the unit, under either identity
(GCC ignores the pragma and warns; bcc still keeps the flags), or
`-frounding-math`. The module records it as a whole: the IR has no
per-function or per-region record, so one pragma covers the unit's
operations (semantic analysis follows the pragma's extent for the constants
it folds; see [Dynamic rounding modes](#dynamic-rounding-modes-2026-12-14)).
`Module::dynamic_rounding` says that the rounding mode may change too (the
pragma or `-frounding-math`, not `-ftrapping-math` or `-fsignaling-nans`).
`-ffp-exception-behavior=` is not an accepted option. In such a module `Draft::keeps_floating_environment`
pins every floating comparison, floating arithmetic instruction and
conversion from or to a floating type where and as often as the program runs
it: `combine` applies no floating rule, `simplify-cfg` does not evaluate a
skipped comparison, `licm` does not hoist one out of a loop that may not
run, `gvn` does not merge two equal ones (the rounding mode may change
between them), `dce` does not remove an unused one, and no query operand of
floating type is answered late. `fneg`, `bitcast`, loads, stores and selects
only move bits and are free. A quiet comparison (`isless`) is pinned like a
signaling one (`<`), though it raises nothing for a quiet NaN. The LLVM back
end honors the record too: in such a module its functions are `strictfp` and
their floating operations LLVM's constrained intrinsics with
`fpexcept.strict` (`backend/llvm/function.rs`, `strict`), as Clang's under
the pragma, so LLVM's code generator and optimizer (`--llvm-opt`) keep them
as well; those that round take `round.dynamic` where the mode may change
and `round.tonearest` elsewhere. A module with a `bf16` value keeps ordinary operations, since LLVM
23 miscompiles `bf16` conversions in a `strictfp` function; its comparisons
are still strict constrained ones, which LLVM keeps without `strictfp`. Where
the mode may change, such a module is refused by name instead, since LLVM
would fold and move its operations as if rounding to nearest.

`simplify-cfg` threads an edge that passes a constant to an empty block
branching on that parameter straight to the chosen successor, unless the block
heads a loop or blocks below it use its parameters, and merges a branch with a
single-entry arm that only tests a second cheap condition for one of the
branch's destinations into one branch on a `select` (LLVM's
`FoldBranchToCommonDest`). It also forms selects for diamond and triangle joins whose arm blocks
have a single incoming edge and at most four cheap computation units per arm.
Constants and addresses cost zero. It refuses loads, stores, calls, division,
remainder and other potentially trapping or expensive instructions. A
floating comparison counts as cheap, except in a module whose floating
environment is observable, where evaluating it on a path that did not would
raise the invalid exception for a NaN, and except a signaling comparison
while traps are kept (`Draft::raises_where_moved`), unless the branch
condition is a signaling comparison of its operands (constant numbers
aside) in the same block with no call or other effect after it, which has
already raised the exception for a NaN (`Draft::signals_for`). Moved
instructions lose `nsw`, `nuw`, `exact` and `inbounds`, because the original
path's facts no longer guard them. Each differing join argument consumes one
rewrite; a partial bisect run retains the branch and the unconverted arguments.
A select of integer one and zero becomes a zero extension.

Debug locations (`-g`) follow the instructions through a draft, as
[below](#debug-information-2026-11-06) describes. No pass reads one to decide
anything, and a test compares the output of every pass with and without them.

`known-bits` follows `sccp` and walks the dominator tree with explicit enter/leave
frames. Scoped known-zero masks and signed ordering facts come from unambiguous
branch edges, with rollback on leaving a subtree; multi-entry block parameters
remain unknown. Masks propagate through constants, bitwise operations, zero
extension, truncation, logical shifts and selects. An ordered `nsw` subtraction
is nonnegative. Positive power-of-two signed division becomes `ashr exact` when
the low bits are zero, or `lshr` when the dividend is nonnegative; nonnegative
signed remainder becomes a mask. Unsigned power-of-two division and remainder
become a logical shift and a mask for any dividend. The same edges decide the
branch condition itself: below the true edge of `brif c` the value `c` is
true, and below the false edge false, so a `brif` on `c` in a block that edge
dominates becomes a `jump` (branching on poison is undefined, so `c` is
defined there); the 64 innermost decided conditions are searched. The
same walk records the floating values that cannot be NaNs and makes a
signaling comparison of two of them quiet ([Signaling floating
comparisons](#signaling-floating-comparisons-2026-12-12), "Ordered
operands"). Each
rewrite consumes one `allow()` call. Later pipeline rounds let these cheap shifts enable select
formation, including the Collatz parity diamond.

`gvn` also eliminates redundant non-volatile loads and forwards non-volatile
stores to loads with the same resolved address and exact type. A non-volatile
load of an integer of whole bytes, an `f32` or an `f64` at a constant offset
in a `constant` global is the little-endian bytes of the initializer, when
the module has that initializer for certain: such a global is never written
(C99 §6.7.3p5), but the symbol the load names may be bound to another
module's object. `Module::definitive_initializer` decides by that symbol,
before any alias is followed (LLVM's `hasDefinitiveInitializer` with
`isInterposable`):

```text
symbol the load names                          executable, COFF, wasm   ELF -fpic/-fPIC
internal definition                            folds                    folds
external definition, default visibility        folds                    stays (preemptible)
external definition, hidden or protected       folds                    folds
weak, select-any, link-once, common            stays                    stays
declaration, dllimport, thread-local           stays                    stays
alias: judged by the alias's own linkage and visibility as above, then
       reads its target's initializer (the alias names this module's storage)
```

`Module::set_preemptible_definitions` marks ELF code that a shared library
can contain, the rule by which the native back end reaches a symbol through
the GOT (`backend::native::binds_locally`): bcc behaves as GCC's default
`-fsemantic-interposition` says. GCC 13.3 and Clang 23 nevertheless fold a
read of a default-visibility `const` array in `-fPIC` code at `-O2` (Clang
without `-fsemantic-interposition`, GCC even at `-O0`); bcc does not, so the
program sees the definition the loader chose. `object_size` uses the same
`Module::is_interposable` for the size of a global. The inliner does not: it
refuses only weak definitions, and still copies a default-visibility
function in `-fPIC` code, as Clang does and GCC does not. Bytes that a
relocation patches are never read; the relocations of an initializer are
kept in order of offset (`Module::define_global`), so the ones near a load
are found by a search (`GlobalInit::relocated`) rather than by scanning a
table's every pointer for each load. `memory.rs`
keeps a scoped table of available values and an EarlyCSE-style memory
generation, the length of a write log on the current dominator path. A fact
from an earlier generation survives only when the alias check proves every
intervening store disjoint. Calls (direct and indirect), volatile accesses,
`copy`, `fill` and every `va_*` operation advance the generation with a full
barrier. One classifier, `memory_write`, decides what an instruction writes for
both numbering and the region scan below, so a new writing instruction is added
in one place. Each eliminated load consumes one `allow()` rewrite; stores stay.
Facts cross a dominator-tree edge as they are when the child has exactly one CFG
predecessor, the parent. Entering a join or loop header, GVN logs the writes of
every block on a path from its immediate dominator (the loop body, for a
header), so a fact survives when no such write may alias it; a region of more
than 64 blocks is a full barrier instead. Scope rollback restores both
overwritten facts and generations before visiting siblings. No loop-carried
load elimination, load motion or type-based aliasing is attempted. Later
pipeline rounds let removed arm loads enable select formation in sorts-style
diamonds.

**Compile time.** A pass costs about the size of the function, so that a
generated function or one with many inlined calls (1,024 `_mm_add_epi32`
calls leave 3,000 stack slots) compiles in proportion to its length. The
passes keep to this by working per item only on what the item touches:

- `sroa` files every use under its slot's component in one scan and places
  the instructions it adds once, when all components are rewritten
  (`sroa/place.rs`). `promote` visits, for a slot, only the blocks that access
  it, the joins that get a parameter and the sources of their edges, in
  preorder of the dominator tree, and passes a value on the edges into those
  joins alone, found in an index of incoming edges, so a wide `switch` is not
  read for every slot.
- `optimizer/addresses.rs` remembers where each pointer's chain of `ptr_add`s
  starts, for `sroa` and `gvn`, so a pointer stepped `n` times is followed
  once. Entering a join or loop header, GVN remembers the origins of the
  region's addresses for that scan only, so a loop body that steps a pointer
  `n` times is followed once there too. GVN's write log (`memory.rs`) indexes
  the last write of each kind and of each byte of each object, so a load does
  not read the log back to its fact; the index of bytes is filled when the
  first load asks, and a function without loads keeps no memory facts.
- `licm` walks the blocks whose innermost loop is the loop at hand and finds
  the `indirect_br`s that enter a loop in a table by target; `sccp`
  revisits one parameter when one edge argument drops; `sccp` and `dce` drop
  the dead parameters of a block together; `known-bits` finds a block's edge
  from a `switch` in a table; and `combine`, `known-bits` and `sccp` queue the
  constants they add (`Draft::queue_constant`) instead of inserting each into
  the entry block's list.

`optimizer/tests/scaling.rs` bounds each of these on a function built for
it. Select formation in `simplify-cfg` updates each block's count of incoming
edges as it converts a branch (`simplify_cfg/select.rs`), and the inliner and
the always-inline walk split a block at all of its calls in one pass over it
(`inline.rs`), so the function of 4,096 `_mm_add_epi32` calls spends 0.08 s
in the inliner. Closing the `is_constant` queries after the pipeline
(`constant_query.rs`) takes rounds, since a parameter one answer decides may
decide the branch below it; each round reads only the instructions, branches
and joins the round before changed (`constant_query/rounds.rs`), so 2,000
joins decided in turn close in 0.05 s rather than 6.2 s, and a join reads only
its own incoming edges, indexed by target, so an unchanged `switch` into each
of 3,000 such joins with 60,000 more cases closes in 0.06 s rather than 4 s.
What stays above
linear is work the input asks for: `n` `always_inline` functions that each
call the next are each optimized, or at `-O0` expanded, with the whole chain
below them inlined, as LLVM does too.

## ABI lowering

`abi::lower_abi(module, target, scratch)` turns a verified pre-ABI module into a
post-ABI one. The driver calls it after the optimizer and before any back end, for
`--emit=llvm`, `--interpret`, `-o` and `--emit=ir-abi`; only `--emit=ir` stops
before it:

```text
lowering → optimize → lower_abi → emit_module (LLVM) | run (interpreter)
```

It plans every interned signature for the target without changing the module,
checks aggregate storage sizes and expanded parameter counts, then interns the
lowered signatures and gives each function its
lowered signature, and rebuilds each body: the entry block rebuilds an
aggregate that arrived in registers in a fresh slot standing for the old
pointer parameter; each call loads the register parts of its aggregate
arguments from their copies (one load for a lone scalar, else scalar by scalar
with `freeze`, so an unwritten member does not poison its neighbours, and byte
by byte for overlapping union members), makes `byval` copies and return areas
as aligned and large as the target needs, and drops ignored aggregates; each
`va_arg` becomes the target's walk over `va_list` and a load. Unsupported cases
are reported before anything changes. The interpreter runs both profiles; in a
post-ABI module its `va_start` lays the variadic arguments out as the target
passes them.

ABI refusal ownership includes indirect-call signatures and aggregate-fetch
descriptors. C lowering retains the emitted function symbol and its semantic
binding's source at the existing function projection, including assembler
aliases. The pipeline carries that association into a refusal diagnostic;
it does not rediscover functions from syntax or C spellings. Raw textual IR
keeps its function owner without inventing a C source location.

The storage preflight covers fixed aggregate parameters of variadic signatures
as well as ordinary parameters, return areas and `byval` copies, whether a call
passes an existing stack slot or needs a temporary. Scalar variadic arguments
and `va_arg` use at most sixteen bytes; aggregate variadic arguments and
aggregate `va_arg` descriptors use the same storage preflight as fixed aggregates. Signatures and their expanded parameter
counts must also fit `u32`, as required by IR indices and LLVM-C.

**System V x86-64** (Linux): eightbyte classification per the psABI §3.2.3, with
Clang's choices where the document leaves room — aggregates over 16 bytes or
with a misaligned member are MEMORY, and so, under the Clang identity, are
those with a flexible array member, which GCC (since 4.4) and the GCC
identity classify by their other members; INTEGER
eightbytes travel as the narrowest integer covering their scalars (or the lone
scalar's own type), SSE ones as `f32` or `f64`, SSE+SSEUP as `f128`, and a
narrow low part before a narrow high part widens to eight bytes. Arguments get
registers only if all they need of the six general and eight vector registers
are free; an `sret` pointer takes the first. `long double` aggregates go in
memory as arguments and come back in ST0 (`registers(f80)`). `va_arg` follows
psABI §3.5.7 for integers, pointers, `f32`, `f64`, `i128`, `f80` and `f128`.
Every narrow integer argument and result is widened to 32 bits, signed ones with
`signext` and unsigned ones and `_Bool` with `zeroext`: the psABI leaves those
bits unspecified, but Clang widens them and relies on it. A GNU
`transparent_union` argument is classified as its first member, as GCC and
Clang do: its `aggregate(...)` descriptor keeps the union's size and alignment
and adds `first(size N[, extension])` with the member's scalars, so it takes the
member's registers (a narrow integer member with its extension) and, once
they are taken, goes on the stack, and through `va_arg`'s overflow area, as the
whole union. Lowering also gives an array variable of at least 16 bytes, or of
variable length, 16-byte storage on the GNU targets unless its declaration
specifies an alignment (psABI §3.1.2), without changing the C type's
alignment.

Atomic types split the two compilers. Clang's `X86_64ABIInfo::classify` has
no case for an atomic type and leaves its eightbyte MEMORY, so under the
Clang identity a record with an `_Atomic` member at any depth (an array
element, a nested record, a union member) and an `_Atomic(_Complex T)`
parameter or result go in memory (`byval` and `sret`), whatever the atomic
value's type, also where AVX would pass the record whole in YMM; an atomic
scalar or vector itself travels as its value type. GCC classifies the value
types, and the GCC identity does too. Lowering marks such layouts `memory`
(`types::clang_memory_for_atomic_member`, which every System V
classification asks first).
`src/abi/tests/conformance/atomic_members.rs` exchanges them with Clang and
`tests/fixtures/programs/atomic_member_abi.c` links bcc's halves with the
claimed compiler's under each identity.

**Win64** (both Windows targets): aggregates of 1, 2, 4 or 8 bytes without a
flexible array member travel as integers of that size and come back in RAX;
any other is passed by reference to the caller's copy and returned through
`sret`. Scalar `__int128` arguments instead use pointers to caller-owned,
16-byte, 16-aligned storage, and scalar `__int128` results come back as
`<2 x i64>` in XMM0, matching bundled Clang on GNU and MSVC targets. The
post-ABI IR models that vector result with `registers(i128, align 16)` and
a memory return area; the interpreter transports the same 128 bits.
`va_arg` reads 8-byte slots for scalars of at most eight bytes; `i128`,
`f80` and `f128` are refused for now. Only `_Bool` arguments and results are
widened (`zeroext`), as Clang does; other narrow integers leave their upper bits
unspecified.

bcc classifies aggregates that contain a `__float128` as the psABI says,
as GCC does, in every compiler identity and position (named parameters,
results, variadic and unprototyped arguments, `va_arg`). Clang deviates for
an aggregate with a `__float128` at offset 0 and a member of class SSE over
its second eightbyte: it classifies the eightbytes as SSE and SSE (or SSE
and INTEGER) but its IR type for the aggregate starts with `fp128`, which
`GetX86_64ByValArgumentPair` widens to `i64`, so it passes the low eightbyte
in a general register while counting a vector one, and its own `va_arg`
reads both eightbytes from the vector save area. So code built by Clang
does not link with GCC's or bcc's for these shapes (`Q` is `__float128`),
checked against bundled Clang 23.1.1 and GCC 15:

| Union | Clang | psABI, GCC and bcc |
| --- | --- | --- |
| `{ Q q; double d[2]; }`, and with the members swapped | `i64`, `double` | `double`, `double` |
| `{ Q q; float f[4]; }` | `i64`, `double` | `double`, `double` |
| `{ Q q; _Complex double z; }` | `i64`, `double` | `double`, `double` |
| `{ Q q; struct { double a; long b; } s; }` | `i64`, `i64` | `double`, `i64` |

A structure wrapping one of these passes like it. Clang follows the psABI
for `{ Q q; double d; }` and `{ Q q; Q r; }` (one vector register), for
unions whose low eightbyte is INTEGER anyway (`{ Q q; long l; }`, `int`,
`char`, `long l[2]`, `struct { long a; double b; }`), for a lone
`__float128` and `struct { Q q; }`, and passes `{ Q q; long double ld; }` in
memory, so those link with Clang. `tests/integration/binary128.rs` links
bcc's halves with GCC's in both directions and with Clang's for the shapes
it follows, and `tests/fixtures/programs/binary128_varargs.c` checks every
later variadic argument after such unions.

The LLVM back end emits register extension and `noundef` independently and
exactly as the signature records them, on declarations, definitions and both
kinds of call. A C `signed char` parameter on System V becomes
`i8 noundef signext`; its result remains `signext i8`.

**Layout notes:** packed structures reach ABI lowering with their retained
sizes, member offsets and unaligned-member facts. A named bit-field in a small aggregate
contributes one `i8` scalar per byte its bits reach, so its bytes classify as
INTEGER, as Clang classifies them.

The conformance tests in `src/abi/tests/conformance.rs` link bcc-compiled C with
Clang-compiled C, exchanging every supported shape and the narrow integers in
both directions, and run the result at `-O0` and `-O2`: natively for Windows
GNU and under WSL, as a freestanding static executable, for System V.

## From the IR to machine code

### Back-end interface

A back end receives a module and produces an artifact or, in the
interpreter's case, runs it. The command line hands every back end the
post-ABI module with the target; the interpreter's own interface accepts
either verifier profile and takes the entry function, its arguments and a
host instead of a target. The plan proposed one
`Backend` trait; the implementation has none, since the artifacts differ. Each
back end has its own entry points in `src/backend/`: `llvm::emit_module`
(LLVM IR text), `llvm::emit_assembly_text` and `llvm::compile_module`
(assembly and objects), `native::emit_assembly` (assembly, which
`native/object.rs` encodes as ELF or COFF), `wasm::compile` (a linked
WebAssembly module) and `interpreter::run`.

### LLVM back end

The backend constructs LLVM 23.1.5 modules directly through `llvm-sys` 231.0.1
and the scoped wrappers in `src/backend/llvm/api.rs`. LLVM verifies the module
before optimization; the new pass manager runs the requested default pipeline,
then the target machine emits an object (or assembly) into an LLVM-owned memory
buffer. `--emit=llvm` prints the constructed module using
`LLVMPrintModuleToString`. The handwritten printer and `.ll` compile process
are gone. Final executable linking still uses bundled clang/LLD.

Each target retains its triple and data layout. Block parameters become phis;
all blocks and phis exist before instructions, and incoming edges are attached
last, including duplicate terminator edges. Stack slots become entry allocas,
`ptr_add` becomes byte GEP with its inbounds flag, arithmetic flags survive
construction, and memory/varargs operations use overloaded LLVM intrinsics.
Calls and declarations share byval, sret, alignment and narrow integer
extension attributes. Register aggregate returns retain their return areas.
Each return part is loaded as a byte vector and frozen lane by lane before
bitcasting to its ABI type, preserving defined bytes beside poison bytes.
Paired returns assemble these parts independently at the shared byte offsets.
Globals with relocations use packed structures with exact byte offsets.

Windows GNU needs a separate GNU-ABI static library build in `target/llvm-libs`:
the shared MSVC-built `target/llvm` remains untouched. Bundled clang/clang++
use the located MinGW sysroot and its static C++/pthread runtime. The build
script queries the installed `llvm-config` for the link closure. Binding-only
llvm-sys features avoid Cargo's dependency/bootstrap ordering problem. Linux
source tool distributions include libraries and llvm-config, and compatible
prebuilt installations can supply both directly.

With `-g`, `src/backend/llvm/debug_info.rs` writes the module's debug tables as
metadata; see [Debug information](#debug-information-2026-11-06).

### Interpreter

The interpreter executes a module directly: one frame per call with a value
array, a byte-addressed memory with provenance (object, offset) for pointers, and
exact poison tracking. It calls a small set of host functions (`putchar`,
`printf`, `malloc`, `free`, `exit`, `abort`) so test programs can report
results. It is the oracle for differential tests: a program
must print the same output when interpreted before optimization, interpreted
after optimization, and compiled through each LLVM arm.

The default host also implements the C99 real `<math.h>` function families in
float, double and long double spellings, including pointer outputs, integer
results and NaN constructors. Native libm evaluates float and double in their
own precision; guest pointers stay in interpreter memory. Long double follows
the target representation: binary64 on MSVC, and x87 `f80` on the GNU targets.

Binary floating arithmetic, conversions and the math functions compute in
the default floating-point environment (round to nearest even, exception
flags not kept) unless the program can see its environment: then the
interpreter keeps the program's rounding mode and flags, and `<fenv.h>`'s
functions run (see
[Dynamic rounding modes](#dynamic-rounding-modes-2026-12-14)). The decimal
types have libgcc's own environment, which the host keeps (see
[Decimal floating types](#decimal-floating-types-2026-12-11)).

`f16` and `bf16` values are their bits, converted by
`src/half_precision.rs`, which rounds once from each format bit for bit as
libgcc's `__trunc*hf2` and `__trunc*bf2` routines do. `f128` values compute in `src/binary128.rs`, IEEE binary128 arithmetic in
software that rounds once to nearest even and propagates NaNs as libgcc's
soft-float routines do on x86-64, so interpreted programs print what
programs linked with libgcc print. The host provides glibc's `strtof128`
and `strfromf128` (with `printf`'s exact digits, since glibc's `printf`
has no binary128 conversion) and the exact `_Float128` math functions
(`sqrtf128`, `fabsf128`, `floorf128`, `fmodf128`, `frexpf128`, …), and
the complex helpers `__multc3` and `__divtc3` as libgcc computes them
(`host/complex/quad.rs`: Annex G's recovery of infinities, the scaling
of a divisor near the range's ends, and the operand order GCC 13 and 15
compile libgcc's sums and products in, which decides a NaN result's sign
and payload); the other `_Float128` functions are refused.

x87 values compute in `src/x87.rs`, a software model of the processor's x87
unit under the default control word (64-bit precision, round to nearest even,
exceptions masked): exact integer arithmetic rounded once, pseudo-denormals
as valid operands, unnormals and pseudo-NaNs as invalid operands that give the
negative "real indefinite" NaN, and the processor's NaN propagation. A test
compares it with the host's x87 unit on random encodings of every class. The
host computes the `long double` functions as glibc's x86-64 versions do,
bit for bit: the exact ones (rounding to integers, `sqrtl`, `fmodl`,
`remainderl`, glibc's `remquol` algorithm, scaling, decomposition,
neighbours, `nanl`) and the ports of glibc's C code (`sinl`, `cosl` and
`tanl` with their argument reduction, `asinl`, the hyperbolic functions,
`erfl`, `erfcl`, `lgammal` with `__lgamma_negl`'s expansions about the
zeros between -33 and -2, `tgammal`, `cbrtl`, `hypotl`, and `fmal`
correctly rounded) on the x87 model. The exponentials, logarithms, `powl` and the arctangents follow
glibc's assembly language, whose `f2xm1`, `fyl2x`, `fyl2xp1` and `fpatan`
results come from the processor's microcode: those four instructions run
on the host's own x87 unit, so the results match glibc on the same
processor (they may differ between processor makers, as glibc's do), and a
host without an x87 unit refuses those functions. The return values of
glibc's SVID wrappers apply (`NAN` for `asinl`, `acosl` and the logarithms
of out-of-domain arguments, and `tgammal`'s values for poles, negative
integers and overflows). The `lgamma` family stores the sign of Γ in the
program's `signgam` when it declares one (a host-defined object, as the
standard streams are), or through `lgamma_r`'s pointer, with glibc's
`gamma` names as aliases; `float` and `double` take the sign glibc's own
`lgamma` left in the host's `signgam`.
`src/backend/interpreter/host/math/extended/tests.rs` compares every
function with the test binary's glibc on random encodings (skipping, on a
glibc before 2.43, the `powl` cases its commit 1b657c53c21a changed, and
`tgammal` of an unnormal, which reaches them), and
`tests/fixtures/programs/long_double_math.c` and `gamma_functions.c` with
programs built against glibc; `long_double_modern_glibc.c` pins the `powl` cases (non-canonical
bases to small integer powers) on which glibc 2.39 and 2.43 differ. `printf` formats every
conversion of `double` and `long double` exactly, digit for digit as glibc
does, with halfway cases to even, or in the program's rounding mode where
the interpreter keeps it, as glibc's `round_away` rounds.

`errno` is one `int` in the program's memory, which glibc's `<errno.h>`
reaches through `__errno_location` (`host/errno.rs`). The host functions set
it where glibc's do: allocation failures (`ENOMEM`, `realloc` included),
`strtol` and its C23 `__isoc23_` forms (`ERANGE`, `EINVAL` for a bad base),
`strtod`, `strtof`, `strtold` and `atof` (the host's C library converts and
reports `ERANGE`), `scanf`'s integer conversions, which clamp as `strtol`
does, every stream and file failure (`EACCES` for a refused access, `EBADF`,
`EINVAL`, `EMFILE`, `EILSEQ`, and the host system's codes for reads, writes,
seeks and opens), and the math functions under glibc's `math_errhandling`
(`MATH_ERRNO | MATH_ERREXCEPT`): the host's libm reports its own `errno` for
`float` and `double`, with the positive `NAN` glibc's dynamic SVID wrappers
return for `acos`, `asin`, `log10` and `tgamma` domain errors, and
`host/math/extended_errno.rs` applies glibc's wrapper rules to the x87
functions, and `host/quad.rs` those of glibc's `_Float128` wrappers to the
binary128 ones (`strtof128` reporting `ERANGE` for an overflow or, as
glibc's `round_and_return` decides with x86's tininess after rounding, a
tiny inexact value). `strerror`, the GNU `strerror_r`, the XSI `__xpg_strerror_r` that
glibc's headers select without `_GNU_SOURCE`, and `perror` give glibc's
Linux messages, "Unknown error N" for other codes.

A normal end runs the `atexit` and `on_exit` handlers in reverse order of
registration, with the destructors where glibc's dynamic linker registered
its own handler (after every handler `main` or a constructor registered),
calls a handler registered meanwhile next (an `atexit` handler a destructor
registers runs from crtbegin's `__cxa_finalize`, between the destructors
without a priority and the prioritized ones), continues the list with the
new status when a handler or destructor calls `exit`, and then writes out
the streams (`exit.rs`). The handlers run on top of the frames that called
`exit`, whose automatic objects stay live; only a return from `main` ends
its frame first. `quick_exit` runs the
`at_quick_exit` handlers and `_Exit` and `_exit` nothing; both lose what the
streams hold, `stdout` included, as glibc does. A handler must be a function
the program defines, of its registration's type, checked when it is
registered. `abort` is unchanged: no handlers, no write-out, and the command
line still shows all of `stdout`, as it does for a program any fatal signal
ends (`raise` at a default action that terminates): glibc loses what the
streams hold then, and the interpreter keeps this one deviation so that a
failing test's last output stays visible.

`signal` sets a signal's disposition and returns the previous one
(`host/signals.rs`), and `raise` and `abort` deliver by it (`signals.rs`).
The model is synchronous and deterministic: the interpreter installs and
raises no signal of its own process, only the program raises signals, and a
computational exception (a division by zero, an invalid access) stays the
undefined behaviour the interpreter reports rather than a `SIGFPE` or
`SIGSEGV` handler's call. `sigaction`, `sigprocmask` and `kill` are not
provided.

`raise` makes the signal pending, and the machine then delivers every
pending signal that is not blocked, as the kernel does when a system call
returns. A handler gets a frame on top of the frames still live, as the
kernel builds a handler's frame on the interrupted stack, with the return
address of the C library's trampoline (one for every `raise`), and the
machine's ordinary loop runs it: handlers nest as frames, without native
recursion, up to the frame limit. `raise` has stored its zero by then, and
execution continues after it when the handlers have returned. A handler
may instead end the program or leave by `longjmp` to a frame below it,
which discards its frame as any other.

GNU/Linux follows glibc and musl, and Linux's `signal(7)`:

- Signals 1 to 64 exist. `SIGKILL`, `SIGSTOP` and the real-time signals the
  C library keeps (32 and 33 in glibc, 32 to 34 in musl) refuse a
  disposition (`SIG_ERR`, `EINVAL`). `raise (0)` returns zero; glibc's
  `raise` refuses 32 and 33 (`-1`, `EINVAL`).
- A handler stays installed, and its signal is blocked while it runs. The
  host keeps the signal mask as a value: a handler's call saves it and its
  return restores it whole, so the return also unblocks the signal of a
  handler that jumped back into this one.
- A signal raised while blocked stays pending whatever its disposition
  (`SIG_DFL` and `SIG_IGN` included; setting `SIG_IGN` discards it): once
  for a standard signal, once per `raise` for a real-time one. When a mask
  that no longer blocks it is restored it is delivered by the disposition
  it then has. Of several signals unblocked at once the lowest of those a
  fault raises synchronously (`SIGILL`, `SIGTRAP`, `SIGBUS`, `SIGFPE`,
  `SIGSEGV`, `SIGSYS`) is taken first, then the lowest, and the handler
  taken last runs first, with the others' signals blocked, since the kernel
  builds every handler's frame before the program continues. Raising
  `SIGCONT` discards the pending stop signals, and raising a stop signal a
  pending `SIGCONT`, whatever their dispositions.
- `_setjmp` and `__sigsetjmp (env, 0)` save no mask, so a handler left by
  their `longjmp` leaves its signal blocked. `__sigsetjmp (env, 1)` and
  glibc's function `setjmp` (BSD's; `<setjmp.h>` defines `setjmp` as
  `_setjmp`, and musl's `setjmp` saves none) save the mask in the
  environment, at glibc's and musl's own offset, and every `longjmp`
  restores a saved one and delivers what that unblocks. glibc restores it
  before the jump, so those handlers run on top of the frames the jump
  discards and still see them; the jump goes on when they return. musl
  restores it once the saving frame executes again, and they run on top of
  that frame.
- A signal at `SIG_DFL` ends the program (`--interpret` exits with 128
  plus the signal, as a shell reports it), is ignored (`SIGCHLD`,
  `SIGCONT`, `SIGURG`, `SIGWINCH`) or would stop the process, which traps
  as unsupported.
- `abort` raises `SIGABRT`, so a handler runs first, and an instance that
  handler raised is delivered when it returns; the `abort` call runs again
  when the handlers have returned and ends the program, as its `SIG_DFL`
  and second `raise` do. On the glibc target `abort` unblocks `SIGABRT`
  before raising it (delivering one that was pending first), which glibc
  did up to 2.40; musl and glibc 2.41 or later raise it blocked, where it
  stays pending and no handler runs.

Windows follows the Universal CRT: `SIGINT`, `SIGILL`, `SIGFPE`, `SIGSEGV`,
`SIGTERM`, `SIGBREAK` and both `SIGABRT` numbers (6 and 22, which share one
disposition; the handler receives the number raised), no mask, a handler
reset to `SIG_DFL` before its call, and a default action that exits with
status 3. Its `abort` raises `SIGABRT` unless it is at `SIG_DFL`.

The host's C library also covers streams and files: `stdin`, `stdout` and
`stderr` are objects holding pointers to stream objects the program cannot
access, and a stream used after `fclose` (or a failed `freopen`) traps, even
when `printf` or `getchar` uses it implicitly. Every stream, the captured
`stdout` and `stderr` included, keeps glibc's buffer state
(`host/stdio/stream.rs`, `host/stdio/console.rs`): a buffer of the
descriptor's `st_blksize` (4096 for a pipe), written out when a byte finds it
full, when a block does not fit (whole buffers' worth going straight
through), after each newline when line-buffered, at once when unbuffered,
and at `fflush`, seeks, reads, `fclose` and a normal end; `printf` writes
through glibc's 128-byte staging area when the put area has no room.
`setvbuf`, `setbuf`, `setbuffer` and `setlinebuf` set the mode and the
buffer size, with glibc's mode constants (or the Windows runtimes' on
Windows targets). The command line replays `stdout` and `stderr` in the
order a shared pipe or file would have received them. Host files are
opt-in: with `--interpret-allow-fs`, `fopen` (including C11's exclusive
`x`), `freopen`, `remove`, `open`, `stat` and `unlink` act on the host's
file system; without it they fail as glibc does for a permission error
(`EACCES`), the command line notes the refusal, and `tmpnam` names files
without looking at the file system.

The POSIX descriptors (`host/posix.rs`) are a table of numbers from 0 to
1023, of which only 0, 1 and 2 (the console) are open at the start, handed
out lowest first: `open` and `openat` with Linux's flags and the mode
after the umask, `creat`, `close`, `read`, `write`, `lseek`, `dup`,
`dup2`, `dup3`, `pipe`, `fstat`, `stat`, `lstat`, `fstatat` (and glibc's
older `__xstat` forms, which accept both x86-64 `_STAT_VER` values)
filling glibc's 144-byte x86-64 `struct stat`, `unlink` and `isatty`,
each with the `errno` glibc's wrapper reports. A full table fails with
`EMFILE` before the file system is touched, so a refused `O_TRUNC` or
`fopen` in `w` empties nothing. A descriptor
on a file holds a host duplicate, so offsets and `O_APPEND` are shared as
an open file description shares them. A pipe is a host pipe kept
non-blocking: the program is its only process, so a read of an empty
pipe with an open write end, or a write to a full one, would wait
forever, and a write to one without a reader raises `SIGPIPE`; the
interpreter stops the program in all three cases, through a descriptor or
a stream. The console's output and error descriptors present a pipe of
the buffer size glibc would choose (a terminal under
`--interpret-terminal-stdout`), which cannot seek. Streams and descriptors
interoperate as glibc's do (`host/stdio/descriptors.rs`): each stream
keeps its descriptor number (`fileno`), `fopen` takes the lowest free one
and `freopen` keeps the old one, `fclose` closes it whatever it now refers
to (failing with `EBADF` once it is closed) and, as glibc 2.42 does
(commit be6818be31e7), first seeks a stream that has read ahead (or holds
pushed-back characters, wide ones included) back to its position, ignoring
`ESPIPE`, which `ftell` reports since commit 7b47b3dd214c for a device
whose offset stays 0 (a wide stream's `do_ftell_wide` still gives
`EINVAL`, which fails the close), and failing where `ftell` cannot place
a wide character in glibc's backup area, `fdopen` makes a stream on a descriptor with glibc's access
checks (in an appending mode setting `O_APPEND`, and starting at the end
only when it had to set it), `ftell` counts from the offset the stream
cached rather than the descriptor's, and a stream follows its number
through `close`, `dup2` and reuse. `stdout` and `stderr` stay in the
console model; after each call the host passes what they wrote out to what
descriptors 1 and 2 refer to then (a file after `dup2`, nothing after
`close`, which sets the stream's error indicator), and a `write` to the
console lands after what it has received and before what the streams still
buffer, so `write(1, ...)` overtakes buffered `printf` output exactly as
with glibc.
It provides the `fprintf`, `vprintf`, `vfprintf`, `vsprintf` and
`vsnprintf` family and glibc's `__printf_chk` forms, with `%lc` and `%ls`;
`sscanf`/`fscanf`/`scanf` with glibc's failure rules, the wide conversions
and the C23 `__isoc23_` forms' `%b` and `0b` prefixes (not `long double`
input); the wide streams (`host/stdio/wide.rs`): `fwide`, `fputwc`,
`fputws`, `fgetwc`, `fgetws`, `ungetwc`, the `wprintf` family with
`swprintf`, and the `wscanf` family through the narrow engines, with a
byte function on a wide-oriented stream (or the reverse) trapping as
undefined; `setlocale` for glibc's "C" and "C.UTF-8" locales
(`host/locale.rs`; the empty name selects "C", as an environment without
locale variables does), whose `LC_CTYPE` decides how wide streams and
`%lc`/`%ls` convert: in "C" a wide stream writes `?` for a character beyond
ASCII and reads such a byte as `EILSEQ`, and in "C.UTF-8" both are UTF-8; a
stream keeps the conversion of the locale it was oriented in. A wide
stream has glibc's wide put area, as many wide characters as the byte
buffer holds bytes (a quarter as many in a `setvbuf` buffer), whose
write-outs convert and write all it holds, and glibc's wide get areas
with their pointers (`host/stdio/stream/wide_get.rs`):
`_IO_wfile_underflow` converts the byte buffer into a wide buffer of that
size, carrying an incomplete character's bytes over refills; `ungetwc`
steps back over the character just read and otherwise switches to a
backup buffer (`_IO_sputbackwc`, `_IO_wdefault_pbackfail`); and `ftell`,
`fflush`, `fseek` and `fclose` compute from those pointers as
`do_ftell_wide`, `_IO_wfile_sync` and `_IO_wfile_seekoff` do, by the
fixed width of the "C" locale's conversion or by reconverting UTF-8 from
the byte buffer's base, including glibc's abort of a `SEEK_CUR` seek
while the backup area is read. The `wscanf` family reads
whole characters, matches scansets by character and converts what `%c`,
`%s` and `%[` store with the current locale (`EILSEQ` when it cannot); a
`printf` or `wprintf` that meets a character it cannot convert keeps what
it wrote into the put area and discards its 128-unit staging area. The
`wscanf` family's field widths count the UTF-8 bytes of a character beyond
ASCII. It also provides string search and
concatenation, `strtol` and its relatives, the "C" locale's character classes
including the tables glibc's `<ctype.h>` reads through `__ctype_b_loc`, the
wide-string basics at the target's `wchar_t` width, and `conj`, `cproj`,
`cabs` and `carg` (which set `errno` as glibc's `hypot` and `atan2` do, in every precision). `qsort` and `bsearch` run in the machine: each comparison
pushes the comparison function's frame and steps until it returns, so its
instructions count against the step limit and a trap inside it names it.
`qsort` follows glibc's stable merge sort call for call, including its
indirect sort through pointers for elements over 32 bytes.

The interpreter runs one translation unit and links nothing else. A call
that reaches the external definition of an inline-only function, because
the always-inliner walk did not expand it (#109) or the function is plain
`inline`, stops with an undefined-function trap, matching the link failure
of that unit alone, rather than running the inline definition, which no
linked program would run there.

### Native back end

bcc's own x86-64 code generator is designed in
[docs/design/native-backend.md](docs/design/native-backend.md): a
macro-expansion instruction selector over the post-ABI IR, a machine IR over
virtual registers, linear-scan register allocation with fixed-register
ranges, frame layout with CFI and SEH unwind directives for System V and Win64,
and AT&T assembly, which the bundled clang assembles, or ELF and COFF
objects it encodes itself; the bundled clang links executables and, from
`-fpic` or `-fPIC` code, shared libraries (`-shared`). It compiles
integer, pointer, `i128`, `f32` and `f64` code, `f80` on the x87 unit,
`f128` through libgcc's soft-float routines (`isel/quad.rs`), `f16` and
`bf16` in SSE registers with libgcc's `__extendhfsf2`,
`__trunc{sf,df,xf,tf}hf2`, `__trunc{sf,df,xf,tf}bf2` and `__floattibf`
conversions, as GCC calls them without `-mf16c`, and a `bf16` widened by a
shift (`isel/half.rs`), variadic
definitions, dynamic stack allocation, computed `goto`, thread-local globals,
calls that may return twice, C11 atomics and the GNU symbol attributes, and
refuses everything else before writing any output.
`--backend=native` selects it for `-o`, `-c` and `-S`, and `--emit=asm` with
it prints its assembly.
For `-o` it encodes COFF objects directly on the Windows targets and has the
bundled clang assemble its listing on Linux; `--native-object` and
`--no-native-object` choose either path on any target, and the last of the
two wins. By default a listing the encoder refuses is assembled. With `-g` it
writes DWARF 5 on ELF ([Debug information](#debug-information-2026-11-06)).

## Source layout

New code follows the repository's [source layout](CONTRIBUTING.md#source-layout):

| Module | Entry file holds |
| --- | --- |
| `src/ir.rs`, `src/ir/` | the module and function types; entities, instructions, builder, printer, parser, verifier, dominators in submodules |
| `src/lowering.rs`, `src/lowering/` | the per-function lowering loop over the work stack |
| `src/optimizer.rs`, `src/optimizer/` | the pass pipeline; one file per pass |
| `src/abi.rs`, `src/abi/` | the ABI lowering pass; one file per target family |
| `src/backend.rs`, `src/backend/` | the back-end interface; `llvm.rs`, `interpreter.rs`, `native.rs`, `wasm.rs` |

Arenas: the module lives in an `'ir` arena created after semantic analysis; the
syntax tree (`'tu`) outlives it. Per-function scratch (lowering state, pass
analyses) lives in a scratch arena reset between functions.

## Command line

```text
bcc-rust x.c --emit=ir              print the bcc IR (after the optimizer, if it runs)
bcc-rust x.c --emit=ir-abi          print the bcc IR after ABI lowering
bcc-rust x.c --emit=llvm            print the LLVM IR
bcc-rust x.c --interpret            run main in the interpreter; exit with its status
    [--interpret-step-limit=N]      instruction limit; default 100000000, 0 unlimited
    [--interpret-allow-fs]          let the program open, create and remove host files
bcc-rust x.c -o x.exe [-c]          emit an object through LLVM-C; link with clang
    [-O0|-O1|-O2|-O3|-Os|-Oz|-Og] GCC optimization level; bare -O means -O1
    [--opt=none|bcc]                the bcc optimizer; none is the default
    [--passes=fold,dce,simplify-cfg] an explicit pass list, run once (implies bcc)
    [--opt-bisect-limit=N]          apply only the first N rewrites (implies bcc)
    [-f[no-]optimize-sibling-calls] mark calls in tail position as sibling calls
                                    (default: on with the bcc optimizer)
    [-f[no-]asynchronous-unwind-tables|-f[no-]unwind-tables]  unwind tables,
                                    on by default (see below)
    [--print-after-all]             each function after every pass, to stderr
    [--time-passes]                 per-pass runs, rewrites and times, to stderr
    [--llvm-opt=none|O0|O1|O2|O3|Os|Oz|Og]   LLVM pipeline and machine level; none means O0
    [--llvm-codegen-only]           skip LLVM IR passes; retain machine level
    [--backend=llvm|native]         code generator for -o; native refuses what it lacks
    [--native-object|--no-native-object]  native objects encoded in process (the
                                    Windows default) or assembled by clang (Linux)
    [-fpic|-fPIC|-fpie|-fPIE|-fno-pic]  relocation model; Linux defaults to -fPIE
    [-ftls-model=MODEL]             least specific ELF TLS model: global-dynamic,
                                    local-dynamic, initial-exec or local-exec
    [-shared|-pie|-no-pie]          link a shared library (needs -fpic or -fPIC),
                                    a position-independent executable (the Linux
                                    default) or a fixed-address one
bcc-rust x.c --emit=asm            print LLVM's assembly (the native back
                                    end's with --backend=native)
bcc-rust x.c --target=wasm32-wasip1 -o x.wasm   a WASI command module
    [--emit=wasm|--emit=wat]        the binary module or its text, to stdout
                                    (also --target=wasm32-unknown-unknown;
                                    see "WebAssembly back end" below)
bcc-rust -c x.c y.c                 compile each source to an object: x.o, y.o
bcc-rust -S x.c [-o x.s|-o -]       write the assembly to x.s, or stdout
bcc-rust x.c y.o -lm -o app         compile x.c to a temporary object and link
                                    it with y.o and -lm, in order
bcc-rust --print-default-passes     print the default pass list and exit
    [-g|-g0|-g1|-g2|-g3|-gdwarf-N]  debug information, read in order; also
                                    --debug-level=N and --dwarf-version=N
    [-gno-column-info]              line tables without columns
    [--ir-debug-locations]          with --emit=ir or --emit=ir-abi, print the
                                    debug tables and instruction locations
```

The driver runs one job per input in command-line order (`src/cli/driver.rs`):
`-S` and `-c` stop each C source at assembly or an object, named after the
source in the working directory unless `-o` names the only output; `-o`
alone links, after the driver has checked that the output is none of the
inputs. One C source alone links in one step as before; with several
inputs, or with `--sysroot`, each C source becomes a temporary object beside
the output and
assembly inputs are assembled by the bundled clang, which then links every
object, archive, library and `-l`, `-L`, `-Wl,`, `-Xlinker`, `-static`,
`-rdynamic` or `-pthread` option in order, adding `-latomic` when an object
needs it, against the `--sysroot` when one is given. No link runs after a
failed job. README lists the preprocessing
stages (`-E`, `-M`).

`-O0` disables optimization; the other `-O` levels enable bcc's pass
pipeline and select the corresponding LLVM pipeline (`-Og` uses `O1`).
The native back end uses the bcc pipeline. The last `-O` wins. Explicit
`--opt` and `--llvm-opt` override their respective settings from `-O`,
regardless of order. These selections also work during preprocessing and
semantic inspection: `__OPTIMIZE__` is 1 when either optimizer is enabled,
and `__OPTIMIZE_SIZE__` is 1 for an effective LLVM `Os` or `Oz` selection.
Both macros are ordinary predefined macros, so `-D` and `-U` can override
them. Explicit pass controls continue to imply the bcc optimizer.

The back-end modes exclude one another and the inspection views
(`--tokens`, `--syntax-tree`, `--raw-syntax`, `--semantic-types`); the other
options require a back-end mode, except `-O`, `--opt` and `--llvm-opt`. `--emit` and `--interpret` print to stdout and
the diagnostics, `--print-after-all` and interpreter traps to stderr.
`--emit=ir`, `--emit=ir-abi` and `--interpret` verify the module first, as the
LLVM back end does for `--emit=llvm` and `-o`, and report an internal error
instead of printing or running invalid IR. Each arm is one invocation:

| Arm | Flags |
| --- | --- |
| A0 | `--llvm-opt=O0` |
| N | `--llvm-opt=O2 --llvm-codegen-only` |
| A1 | `--opt=bcc --llvm-opt=O2 --llvm-codegen-only` |
| A2 | `--llvm-opt=O2` |
| A3 | `--opt=bcc --llvm-opt=O2` |
| B0 | `--backend=native` |
| B1 | `--opt=bcc --backend=native` |

Exit statuses: 0 on success; 1 after an error, a construct lowering or ABI
lowering does not support yet, or a clang failure; for `--interpret`, the status `main` returns
or `exit` receives, 70 when the interpreter stops the program (undefined
behaviour, an unsupported operation, a limit), and 134 on `abort`. The
interpreter's C library uses the `--target`'s type widths (`%ld` reads 32 bits
on Windows). `-o` links with the C library of `--target`, so it needs the host's
triple to produce a runnable program; `main` is called without arguments.
The relocation flags follow Clang: the last of `-fpic`, `-fPIC`, `-fpie`,
`-fPIE` and the `-fno-` spellings wins, defines `__PIC__`/`__pic__` (and
`__PIE__`/`__pie__` for an executable) with its level, and is ignored on
Windows GNU, where Clang forces position-independent code; the MSVC target
rejects the position-independent ones, as Clang does. As with Clang,
`-shared` does not imply `-fPIC`: linking executable code into a shared
library is left to the linker to reject.

Some options ask for what bcc's output already is, and the command line
takes them, under either identity and on every target, without changing the
module. bcc makes no type-based aliasing assumption: lowering emits no
access tags ("Memory facts"), the optimizer attempts no type-based aliasing
("The optimizer"), and the LLVM back end attaches no `!tbaa` metadata, so
`-fno-strict-aliasing` describes it exactly and `-fstrict-aliasing` grants a
permission nothing uses; LLVM's own passes see no type tags under either.
`-fno-ident` asks for no `.ident` directive, which bcc never writes
(`-fident`, which asks for one, is refused). The neighbours that change code
are implemented rather than ignored: `-fno-strict-overflow` is `-fwrapv`
plus `-fwrapv-pointer` (no `nsw` on signed arithmetic, no `inbounds` on
pointer arithmetic), as GCC documents it; `-fno-delete-null-pointer-checks`
marks every LLVM function `null_pointer_is_valid` (bcc's own optimizer
derives nothing from a dereference about a pointer's nullness); and
`-f[no-]common` decides whether a tentative definition becomes a common
symbol.

The unwind-table options are implemented, as GCC and Clang read them on
x86-64, where both write asynchronous tables by default
(`CodeOptions::omit_unwind_tables`). The tables are left out when the last
of `-fasynchronous-unwind-tables` and `-fno-asynchronous-unwind-tables` is
the `-fno-` form and no `-funwind-tables` is the last of its pair;
`-fno-unwind-tables` alone changes nothing, and `-funwind-tables` keeps the
tables (asynchronous ones, which meet the synchronous contract it asks
for). The personalities pass the four options on and then make bcc decide
as their driver does (`personality/unwind_tables.rs`, one computation for
the GCC, Clang, zig cc, icx and clang-cl personalities): Clang's level is
asynchronous by default on x86-64 unless the code is freestanding (the last
of `-ffreestanding` and `-fhosted`), so the Clang-based personalities leave
the tables out for `-ffreestanding` (clang-cl's `/clang:-ffreestanding`)
when no unwind-table option says otherwise, and GCC's ignores
freestanding; exceptions keep every function's table whatever the level:
`-fexceptions` (also GCC's renamed `-fhandle-exceptions`, with GCC's
warning), GCC's `-fnon-call-exceptions`, which implies it, and under
clang-cl `/EHs`, `/EHa` or `/GX` read as its driver
reads them (an invalid `/EH` value is refused as there). The TCC
personality passes on TCC's `-f[no-]asynchronous-unwind-tables`.
`-static` and `-fno-pic` change nothing under either. What a compilation
without tables contains, measured against GCC 13.3, GCC 14.2 and Clang
23.1.5 with `readelf` and `objdump`:

| Target | Without `-g` | With `-g` |
| --- | --- | --- |
| Linux | no `.eh_frame` | the same call-frame information in `.debug_frame` (DWARF 5 §6.4), for debuggers, since `DW_AT_frame_base` is `DW_OP_call_frame_cfa` |
| Windows GNU and MSVC | no `.pdata` or `.xdata`, as Clang leaves them out (MinGW GCC's SEH tables also follow `-funwind-tables`, by its source; not measured) | the same (bcc writes no CodeView) |
| WebAssembly | nothing changes: there are no unwind tables | nothing changes |

The LLVM back end marks every definition `nounwind` and no definition
`uwtable`, as Clang marks C functions under the option, and LLVM writes
neither `.eh_frame` FDEs nor SEH tables, and `.debug_frame` when the module
has debug information. The native back end leaves its `.cfi_*` and `.seh_*`
directives out (`emit::Unwind`), or after `.cfi_sections .debug_frame`
keeps the `.cfi_*` ones (the selector written once before the first
function, after file-scope assembly, as LLVM writes it, so the assembler's
last `.cfi_sections` is the compiler's), which the assembler and
`--native-object` turn
into `.debug_frame` (`object/unwind.rs` writes the CIE and FDEs as LLVM's
assembler does); the instructions are byte-identical either way. Without
tables a Win64 function cannot be unwound through, so `longjmp` out of a
deeper frame and exceptions through it fail there, as with Clang, and on
Linux glibc's `backtrace` stops at the first frame without one.

`-fshort-wchar` makes `wchar_t` `unsigned short` (`Configuration::layout`,
which every phase reads `wchar_t` from), with UTF-16 wide literals as on the
Windows targets and the predefined `__WCHAR_*__` macros GCC 14 and Clang 23
give it under the option; `-fno-short-wchar` keeps the target's own. As
GCC's manual warns, the C library's wide functions still take the target's
`wchar_t`. `-fstack-protector`, `-fstack-protector-strong` and
`-fstack-protector-all` and `-fstack-protector-explicit` guard frames on
the LLVM and native back ends, by GCC's rules for which functions and in
which order (see "Stack protector" below); `-fstack-clash-protection` and
`-fcf-protection` take effect with the LLVM back end on Linux. Where an
option would have no effect, the command line refuses it by name with the
target and the back end (`Cli::report_unprotected_code`): every
`-fstack-protector*`, `-fstack-clash-protection` and `-fcf-protection`
other than `=none` on the Windows and WebAssembly targets, and the last two
with the native back end, which writes no page probes, `endbr64` or
shadow-stack note: "'-fcf-protection' has no effect for target
'x86_64-unknown-linux-gnu' with the native back end: bcc emits control-flow
protection only on Linux targets, with the LLVM back end, so the program
would not be protected". A later `-fno-` option or `-fcf-protection=none`
withdraws the request. The interpreter, `--emit=ir` and the inspection
views write no machine code and take the options on any target. An assembly
input the preprocessor reads (`.S`, `.sx`, `-x assembler-with-cpp`) is
preprocessed with the identity's reading of `-fcf-protection` (Clang's last
option replaces the earlier ones, GCC 14's adds to them), which defines
`__CET__` (3, 1 or 2) as GCC and Clang do, so `<cet.h>` adds the IBT and
SHSTK property note and `_CET_ENDBR` its `endbr64`, whatever the back end,
the native one included; a `.s` input takes nothing from it, as in Clang.
GCC's `-fcf-protection=check`, which no later option takes back, adds 8 to
`__CET__` and otherwise asks only link-time optimization to check that the
objects agree, which bcc does not do; Clang refuses the value (`invalid
value 'check' in '-fcf-protection=check'`). With the LLVM back end a C function's entry,
an indirect jump's targets and a `setjmp` call's return point get `endbr64`
and a jump table's jump `notrack`, as Clang's do.
`-fsplit-stack` (`Hardening::split_stack`) gives every function a
stack-limit check on both back ends (see "Split stacks" below); it is
refused by name for every target but `x86_64-unknown-linux-gnu`
(`Cli::report_split_stack`: "'-fsplit-stack' is not supported for target
'x86_64-pc-windows-msvc': bcc's split stacks need glibc's stack limit in the
thread control block and libgcc's __morestack, which only
x86_64-unknown-linux-gnu has"), and beside `-fcf-protection` with the LLVM
back end; `-fno-split-stack` withdraws it. The interpreter and `--emit=ir`
take it on any target.

## Testing

- IR golden tests: C source → IR text, and IR text → pass → IR text.
- Verifier tests with deliberately broken IR.
- Interpreter tests: small C programs with known exit codes or output.
- End-to-end tests: compile through LLVM, run, compare with the interpreter.
  `src/pipeline/tests/middle_end.rs` runs every program of
  `src/lowering/tests/programs.rs` in the interpreter with and without the bcc
  pipeline, and compiles eight of them (two printing with `printf`) in arms
  A0-A3 for the host, running them side by side and comparing status and
  output with the interpreter. `tests/integration/code_generation_cli.rs`
  covers the command line.
  Native test programs run with captured stdout/stderr and a 120-second
  deadline; `BCC_TEST_TIMEOUT_MS` overrides it with a positive millisecond
  count. On timeout the shared runner kills the process tree (Windows) or
  process group (Unix), reaps the direct child and reports its command and
  captured output. Pipe readers get a 250-millisecond grace period, then are
  detached if an escaped descendant still holds a pipe open. The same deadline
  covers pipes left open after the direct child exits. Differential failures
  also include the seed, arm,
  rerun command and both bcc and LLVM IR. Object-only output needs no MinGW
  discovery; the CLI regression removes `MINGW_ROOT` and clears `PATH`.
- `benches/c` holds seventeen self-checking performance programs; their reduced
  workloads (`-DBENCH_REDUCED`) run in the interpreter, with and without the
  bcc optimizer, in `tests/integration/bench_corpus.rs`.
- Corpora: `scripts/run_gcc_torture_execute.py` surveys GCC c-torture
  `execute` through the interpreter and the native arms (README, "External
  torture corpus";
  [results](docs/research/gcc-torture-execute-results.md)), and
  `scripts/random_program_conformance.py` compares bcc's interpreter and
  native arms with Clang on Csmith and YARPGen programs
  ([results](docs/research/conformance-testing-2026-10-14.md)); the
  [2026-12-16 campaign](docs/research/conformance-testing-2026-12-16.md)
  repeated it on a Linux host with the LLVM test-suite's `SingleSource`
  programs, c-testsuite and a random ABI-exchange generator. These are
  surveys run by hand, not test gates. Embench and Polybench for performance
  are still to come (see the methodology note).

## Roadmap

| Stage | Content | Exit criterion |
| --- | --- | --- |
| 0 | Front-end prerequisites 1-6 | lowering can find every fact it needs in O(1) |
| 1 | IR core: entities, builder, printer, parser, verifier, dominators | golden IR round-trips; verifier rejects broken IR |
| 2 | Interpreter | hand-written IR programs run |
| 3 | Lowering for the prototype subset | C test programs interpret correctly |
| 4 | LLVM text back end and `-o` driver | the same programs compile, run and match the interpreter |
| 5 | Optimizer prototype: fold, DCE, CFG simplification; `--passes` | arms A0-A3 run on a small benchmark set |
| 6 | Floats, switch, globals with initializers, varargs, ABI lowering for x86-64 SysV and Win64 | GCC torture `execute` subset passes |
| 7 | SCCP, GVN, LICM, inlining, slot promotion; comparison harness | first optimizer-vs-LLVM report |
| 8 | Native back end: integer, variadic, dynamic-stack and float code (stages 1-3 of its design) | see [docs/design/native-backend.md](docs/design/native-backend.md), "Staged roadmap", which tracks each stage's status |

Stages 1 to 6 are implemented, and lowering reads the facts described under
"Retained semantic interfaces" above. Stage 4's back end no longer writes
LLVM IR as text: it builds the module through LLVM-C ("LLVM back end" above).
Stage 6's torture survey is recorded in
[gcc-torture-execute-results.md](docs/research/gcc-torture-execute-results.md).
Stage 8 is implemented as its design document records, and the WebAssembly
back end ("WebAssembly back end" below) was added outside this table.

Stage 7 status: promotion, SCCP, GVN, LICM and bottom-up inlining exist
(the prototype pipeline above). The comparison harness exists:
`scripts/compare_optimizers.py` runs arms A0-A3, N and R, with `--passes` ablation,
over the seventeen self-checking programs in `benches/c` and writes JSON Lines plus a
summary of per-benchmark medians, ratios to A2, a separate A1/N comparison,
and their geometric means with a bootstrap interval (README, "Optimizer
comparison harness"). What remains for the exit criterion is a run on native
Linux with CPU isolation, a larger corpus (Embench, Polybench) and the report
itself. Windows inliner measurements and validation are recorded in
`docs/research/inline-measurements.md`.

## Open questions

- Byte-offset `getelementptr i8` versus typed GEPs: measure LLVM's response on
  one benchmark before introducing typed GEP construction.
- Multi-result values versus a pair projection for post-ABI calls returning two
  registers: ABI lowering avoids both for now with return areas
  (`registers(...)`); revisit if the native back end wants the registers as
  values.
- Whether contiguous per-block instruction storage stays cheap once inlining and
  LICM move code; measure before switching to linked lists. Inlining no
  longer argues for them: it splits a block at all its calls in one pass
  (`inline::Splitting`), and 16,384 calls in one block expand in 1.5 s where
  copying the rest of the block for each call took 11 s (2026-12-10).
- The `returns_twice` rule for the in-house optimizer is tested from C99 §7.13
  (`optimizer::tests::inline`, `tests/fixtures/programs/setjmp.c`); it relies
  on every call being a memory barrier in `optimizer/memory.rs` and on
  volatile accesses never being promoted.


## GCC scalar intrinsics and GNU block expressions (2026-10-12)

The scalar intrinsic layer shares a name classifier between semantic analysis
and lowering. Fixed signatures retain target-dependent `long` and `size_t`
widths; bswap64 uses the target's uint64_t type (unsigned long on LP64,
unsigned long long on LLP64). Overloaded overflow operands retain their
individual integer types.
The call checker validates counts, pointer destinations, bool/enum exclusion,
read-only destinations, and constant control operands. All ordinary-call GNU
intrinsics use `Feature::GnuBuiltins` and `Context::report_extension`.

`clz`/`ctz` are unary integer instructions with a same-width count result and
poison on zero. `clz_defined`/`ctz_defined` return the operand width on zero;
`popcount` and `bswap` are total unary integer operations (`bswap` requires
16/32/64/128 bits). These map to LLVM `ctlz`, `cttz`, `ctpop`, and `bswap`;
parity, ffs, and redundant-sign counts use ordinary integer operations.
`uadd_overflow` and `umul_overflow` take two same-width integers and return
`i1`, using LLVM's unsigned overflow intrinsics. Generic and typed GCC
add/sub/mul overflow lower through unsigned 128-bit magnitudes and explicit
signs, preserving infinite-precision comparisons even for mixed signedness
and 128-bit extremes. Stores retain the wrapped result on overflow.
Predicate forms evaluate the third operand's effects and use its bit-field
precision without promoting it. The effect-only schedule discards unused
nonvolatile reads even beside calls/increments, retains volatile reads, and
branches only when needed to select effects. Constant predicates are integer constant
expressions when their evaluated operands are integer constant expressions.

`expect` and alignment assumptions return their first argument; probability
and alignment arguments are checked without introducing optimizer promises.
Prefetch evaluates its arguments and emits no memory access. `constant_p`
returns one only for a retained integer constant expression. An object-size
query semantic analysis cannot answer becomes `object_size`, answered after
inlining (see [Object sizes](#instructions)); outside a function, or with an
operand that has side effects, it returns `(size_t)-1` in modes 0/1 or zero in
modes 2/3 without evaluating the operand. `trap` is a side-effecting
nullary instruction mapping to LLVM `trap`, followed by `unreachable`;
`unreachable` itself ends control flow and is undefined when executed.

`dyn_alloca.i64 size` allocates dynamic stack storage.
It creates a fresh uninitialized byte object of the unsigned size on every
execution, including each loop iteration, with 16-byte alignment (the current
x86-64 targets' ordinary stack alignment). Its result is a pointer and its
storage remains live until a matching stack restore or this invocation returns. The interpreter adds the
object to the current frame's stack allocations and releases it on return;
LLVM emits `alloca i8, i64 size, align 16` at the point of execution. Poison
size is undefined; allocation/resource exhaustion is an interpreter failure.
Zero-size allocations produce an object whose bytes cannot be accessed.
Dynamic allocations are effectful, are neither moved nor merged, and callees
containing them are not inlined, preserving function lifetime. Fixed stack
slots keep their existing representation and size bound. Explicitly aligned
alloca variants remain deferred.

GNU omitted-middle conditionals test a saved first value before converting the
selected result, and evaluate that value once. Case ranges compare unsigned
`control - lower <= upper - lower`, so very wide ranges need constant space;
ordinary switch labels remain switch entries. Statement expressions execute
an explicit-stack block schedule and return the final expression statement's converted
value, including array/function decay; other endings yield void. Constant choose-expr
selections lower only their chosen operand. Scalar header varargs use existing
IR `va_start`, `va_arg`, `va_copy`, and `va_end`; aggregate fetches use
`va_arg_aggregate`.

Contracts: [GCC bit operations](https://gcc.gnu.org/onlinedocs/gcc/Bit-Operation-Builtins.html),
[GCC overflow builtins](https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html),
[GCC other builtins](https://gcc.gnu.org/onlinedocs/gcc/Other-Builtins.html),
[GCC object sizes](https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html),
[GCC stack allocation](https://gcc.gnu.org/onlinedocs/gcc/Stack-Allocation.html),
[GCC statement expressions](https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html),
[GCC case ranges](https://gcc.gnu.org/onlinedocs/gcc/Case-Ranges.html), and
[GCC omitted operands](https://gcc.gnu.org/onlinedocs/gcc/Conditionals.html).
C99 §6.5.2.2p2,7, pp. 71-72; PDF pp. 83-84 governs fixed call conversions;
§6.5.15p4, p. 90; PDF p. 102 governs conditional sequencing; §7.15.1,
pp. 249-251; PDF pp. 261-263 governs the header varargs contracts.

### PR #41 round-1 lowering corrections (2026-10-13)

Builtin dispatch and library-symbol aliasing consume semantic binding origin;
user calls retain their declared types and assembler labels. All user `alloca`
declarations use ordinary calls, including compatible unlabeled definitions.
Clang substitutes compatible unlabeled definitions even in strict mode by
default, so that particular native reference uses `-fno-builtin-alloca` to test
the requested ordinary-call contract. Incompatible definitions and assembler
labels compare against Clang's default behavior. Paired intrinsic/pointer
shadow programs cover all scalar, overflow, hint, expression-only varargs and
supported library name families through semantics, interpretation and native
O0/O2 comparisons.

### Scalar overflow execution coverage

Textual IR now executes both `uadd_overflow` and `umul_overflow` at i8, i16,
i32, i64 and i128. Each width has overflowing, adjacent non-overflowing and zero
boundary cases, exercised as both parameterized instructions and constant
instructions before/after the fold pass. LLVM emission must retain each width's
intrinsic in the parameterized function; native O0/O2 executions compare with
Clang-compiled C references. These checks passed without an overflow
implementation change. The IR has no signed overflow predicate opcodes;
separate C probes cover signed add/subtract/multiply destinations at 8, 16 and
32 bits, with literal overflow and wrapped-result expectations, through the
interpreter stages and native Clang comparisons. Contract:
[GCC Integer Overflow Builtins](https://gcc.gnu.org/onlinedocs/gcc/Integer-Overflow-Builtins.html).

## Aggregate varargs and runtime arrays (2026-10-13)

A call-site signature can retain typed arguments after its ellipsis, for example
`(i32, ..., ptr aggregate(size 16, align 8, [0: i64, 8: f64]))`.
`Signature::variadic_fixed` identifies the fixed prefix; only that prefix enters
LLVM's function type. Function declarations and definitions cannot carry typed
variadic tails. The tail describes argument ABI attributes and classification,
including `byval` on MEMORY arguments. Scalar-only calls keep the usual compact
signature. ABI projection materializes a described tail's inherited `noundef`
promises on the scalar and memory-pointer positions, leaving aggregate register
parts unmarked. Scalars appended beyond that description retain their inherited
promise through an extended projected call-site signature. The printer and parser preserve the ellipsis and every tail attribute.

`va_arg_aggregate list : (ptr aggregate(...))` returns the address of a fresh
copy of the next aggregate. Its signature is a layout descriptor with exactly
one aggregate parameter and no result or ellipsis. It is legal only before ABI
lowering. On System V, INTEGER and SSE eightbytes are reconstructed from the
register save area only when both register classes have room; otherwise the
whole object is fetched from the aligned overflow area. MEMORY aggregates use
the overflow area directly. Empty aggregates do not advance the cursor. Win64
reads aggregates of 1, 2, 4 or 8 bytes from a slot, and otherwise follows the slot's
pointer to a caller copy. The pre-ABI interpreter retains argument layouts; its
post-ABI model independently materializes target save and overflow areas.
Conformance exchanges cover mixed classes, exhausted registers, unions, arrays,
small and large objects, empty objects, and handwritten packed-layout IR.

Semantic array bounds retain an identity and the typed bound expression. Lowering
evaluates bounds on the explicit task stack, saves each extent in an SSA variable,
and uses it for allocation, runtime `sizeof`, and multidimensional strides.
Typedefs retain the declaration's extent. Parameter facts retain declared,
promoted and original types, so adjustment does not discard entry-time actions.
Prototype/body parameter binding pairs are retained by semantic analysis;
function entry visits only those pairs, without scanning unrelated bindings or
matching source positions.
C99 §6.7.5.2p5, p. 117; PDF p. 129; §6.5.3.4p2, p. 80;
PDF p. 92; §6.9.1p10, p. 142; PDF p. 154.

Each automatic VLA declaration saves the stack into an SSA variable keyed by
its semantic region. Lowering consumes retained normal-exit and jump transitions
and follows only cleanup links to emit restores, taking work proportional to the
number of released allocations. A backward goto to before a declaration therefore
reuses storage; a goto within a statement expression preserves enclosing VLA regions.
VM typedef/pointer regions protect entry without emitting stack operations.
Return expressions and aggregate statement-expression tail copies execute before
cleanup. For-init VLA normal exits and breaks meet after their separate restores.
Switch dispatch uses retained converted cases/default/no-match transitions and
resolved label identities. No semantic scope or case fact is reconstructed in IR.
C99 §6.2.4p6, p. 32; PDF p. 44; §6.8p3, p. 131; PDF p. 143;
§6.8.6.1p1, p. 137; PDF p. 149.

Function entry executes retained parameter-site typeof and new-bound actions in
source order after parameter initialization and alias installation. Saved bounds
remain SSA extents. A bound owned by an evaluated typeof operand is scheduled by
that operand's declaration, preventing premature reservation of its SSA variable.
Both ordinary expression lowering and effects-only overflow operands consume the
same normalized type-site actions, which a cast, a compound literal and, as in
GCC, a `va_arg` run for their type names (gcc.dg/vla-14.c). Effects-only operands interpret the retained M5
recipes. Allocation, sizeof and pointer/subscript/increment strides consume the
shared semantic size-formula DAG.

`stack_save` returns an opaque `ptr` token for the current dynamic stack position;
`stack_restore` takes such a token from the current invocation and releases later
dynamic objects. It leaves fixed slots and varargs backing storage live. These
operations are effectful and cannot be merged or moved across allocations.
Under Clang's rules a VLA restore also releases newer `__builtin_alloca`
storage. This follows Clang's emitted `llvm.stackrestore` placement and the
[GCC 4.2.1 Variable Length rule](https://gcc.gnu.org/onlinedocs/gcc-4.2.1/gcc/Variable-Length.html).
Reading that storage afterward is undefined in this model, and the interpreter
reports a dangling pointer. A native run returning the stored value does not
establish lifetime: optimization or unreused physical stack bytes can hide the
invalid access. Current GCC retains VLA storage when `alloca` occurs in its
scope ([current manual](https://gcc.gnu.org/onlinedocs/gcc/Variable-Length.html)),
and under GCC's rules (`alloca_scope_rules`) bcc does too (gcc.dg/vla-24.c):
after each `alloca`, every VLA stack token is saved again, below the new
block, so a later restore keeps the block and the arrays before it. Tokens
are SSA variables, so an exit that no `alloca` reached still restores the
original position. The regressions pin both policies before and after
optimization and ABI lowering.

The verifier checks their result and operand types. LLVM emission uses
`llvm.stacksave.p0` and `llvm.stackrestore.p0`; the interpreter validates activation
and position, frees later objects, and reuses their memory. Text round-trip tests
cover both operations and aggregate fetch descriptors; VLA execution tests cover
both optimization settings, native Clang comparisons, and bounded interpreter
memory across repeated allocations and jumps.

Nested loop-header `continue` and `break` also target the enclosing loop, as
specified by the [GCC statement-expression manual](https://gcc.gnu.org/onlinedocs/gcc/Statement-Exprs.html).
Their 1,000-iteration stage matrix checks both results and bounded storage.
Bundled Clang 23.1.1 at O0 on Win64 times out on the nested-header
`continue` source, so native Clang comparisons use an explicit outward `goto`
control. Every bcc arm and the available GCC reference retain the original
source; Clang's control is not evidence that Clang implements the header jump.

`dyn_alloca.i64 size, align N` retains the completed declaration's required
alignment through text, optimization, interpretation and LLVM allocation.
Legacy text without `align` and `__builtin_alloca` retain alignment 16.
VLA declarations retain their element and declaration alignment (C11
§6.7.5p6, p. 127; PDF p. 145). The aligned alloca builtin remains unsupported.
## 2026-10-13: Representation attributes and static constants

Packed member reads, writes and aggregate initializers use their guaranteed
alignment. GNU union casts materialize a temporary union and write the selected
member. Range initializers save each selected initializer expression once, including
aggregate values. The runtime and static paths share the same flattened
initializer leaves (since M8, replayed from the retained semantic plan).

Static file-scope compound literals are memoized as internal globals and filled
from an iterative queue. Constant pointer values emit bytes; addresses of compound
literals, array members, selected GNU/C11 expressions and `&*` forms emit the
existing global relocation representation. Interpreter and LLVM emission consume
the same constants. C99 §6.6p7-9 (printed pp. 95-96; PDF pp. 107-108) and §6.7.8
govern these static forms. Label addresses and differences use the label
relocations described below.

Floating queries/sign-copy lower through existing scalar operations and byte
accesses. Native x87 support is exercised without changing the interpreter's
existing f80/f128 limitation. Bounded formatting shares the existing interpreter
formatter, writes at most `n-1` characters plus a terminator, avoids the destination
for `n==0`, and returns the untruncated character count. See the dated torture
survey for corpus and focused execution results.

## GNU entity attributes (2026-10-14)

Semantic analysis retains validated GNU attributes as facts
([semantic-analysis.md](semantic-analysis.md#gnu-entity-attributes-and-cleanup-regions-2026-10-14));
lowering maps them without reading attribute tokens (`lowering/symbols.rs`,
`lowering/cleanup.rs`):

- **Textual form.** Function headers end in
  `linkage [align N] [returns_twice] [nothrow] [unprototyped] [noinline|alwaysinline] [inline_copy_of @name] [interrupt|preserve_registers|naked] [target "+f,-g,arch=cpu,tune=cpu"] [hidden|protected] [section "name"] [used] [alias @target]`,
  global headers in `linkage [thread_local] [constant] size N, align N
  [hidden|protected] [section "name"] [used] [alias @target]`. Module lines `constructor @f priority N` and
  `destructor @f priority N` follow the globals. The verifier checks alias
  targets (existing, same kind, defined, not an alias, thread-local exactly
  when the alias is), section names
  (nonempty, without quote, newline or NUL), default visibility on internal
  symbols (LLVM rejects any other for local linkage) and
  constructors/destructors (defined, no parameters).
- **Lowering.** An external entity with `weak` gets `weak` linkage, and a
  Microsoft `selectany` object this unit defines `selectany` linkage (LLVM
  `weak_odr` in its own comdat), a Microsoft inline body `selectany` or
  `linkonce` linkage (`weak_odr` or `linkonce_odr` in its own COMDAT), and
  a `dllimport` declaration or `dllexport` definition its DLL storage (the
  native back end reaches an import through `__imp_name` and lists exports
  in `.drectve`); every
  retained alias is declared, even if unused, and points at its target's
  symbol; section, used, visibility and function alignment go on the symbol
  when it is declared; constructors and destructors are registered in
  definition order. A cleanup region's exit calls its function with the
  variable's address (a stack slot; cleanup variables are address-taken),
  interleaved with VLA stack restores in the transition's inner-to-outer
  order, after return values and statement-expression tails are computed.
- **Optimizer.** `inline` refuses weak and `noinline` callees, whose body a
  strong definition may replace or the program asked to keep. GVN's alias check compares alias globals as their targets.
  Aliases have no body, so they are never inlined either.
- **Interpreter.** `run_main` (used by the CLI, the difftest oracle and the
  end-to-end tests) runs constructors before main and destructors after main
  returns or `exit` (unwinding main's frames first), not after `abort`.
  Aliases share their target's address and body, and a call through an alias
whose function type is compatible with its target's but spelled differently
(`int f()` for `int g(void)`) runs as an indirect call through that type
would (`Module::function_definition` resolves every alias); an undefined weak function or
  global has the null address unless the host provides the function, and
  calling it is undefined behavior.
- **LLVM.** Weak definitions are `weak`, weak declarations `extern_weak`,
  aliases LLVM global aliases (a thread-local one `thread_local`, which
  LLVM-C cannot set on an alias, so it is parsed from textual IR in a module
  of its own, linked in with `LLVMLinkModules2` and pointed at its target),
  and `llvm.global_ctors`, `llvm.global_dtors`
  and the retained-symbol array (`llvm.compiler.used` on ELF, `llvm.used` on
  COFF) are appending arrays, as bundled Clang emits them; sections, visibility and function alignment use the
  LLVM-C setters.

Evidence: `src/ir/tests/symbols.rs`, `src/backend/interpreter/tests/startup.rs`,
`backend::llvm::tests::golden::symbol_attributes_match_clang_spellings`, and
`src/pipeline/tests/middle_end/entity_attributes.rs`, which runs the issue #56
reproducers and cleanup/priority programs through the interpreter at every
stage, all four LLVM arms and bundled Clang on the host, and links weak/alias
units with Clang-compiled units natively for the host's target (Linux GNU or
Windows GNU) and, from Windows, under WSL (System V).

## Labels as values and computed goto (2026-10-14)

GNU labels as values (`&&label`, `goto *expression`, issue #51) run end to
end, the way Clang compiles them. Contract:
[GCC Labels as Values](https://gcc.gnu.org/onlinedocs/gcc/Labels-as-Values.html);
LLVM [`blockaddress`](https://llvm.org/docs/LangRef.html#addresses-of-basic-blocks)
and [`indirectbr`](https://llvm.org/docs/LangRef.html#indirectbr-instruction).

**IR.** A body has a label table: `label0 = block_label block3` names an
address-taken block. Labels, not block numbers, are what `block_addr label0`
and global relocations refer to, so renumbering passes and ABI lowering keep
them valid by remapping one table. `indirect_br addr, [block1(v2), block3]`
lists every possible target with its own arguments, so a labeled block may
have parameters; each edge becomes one phi entry in LLVM. Labels follow
LLVM's rules: not the entry block, one label per block, `indirect_br`
targets distinct and labeled. An address that names no listed block is
undefined behaviour, as for `indirectbr`. An unreachable labeled block stays
in the body, since its address may still be taken; it is never executed.
Relocations `blockaddress(@f, labelN)` and `labeldiff.TY(@f, labelA, labelB)`
put label addresses and differences into static data.

**Interpreter.** Each function with labels owns one label object: label `n`
is its byte `n`, so a label difference is a small integer and a label
address plus a difference names another label, as the position-independent
GCC idiom `goto *(&&base + offset)` requires. The object holds no data.
`indirect_br` traps with "computed goto to an address that is not a label of
the executing function" for any other pointer, including another function's
label, and as a poison branch for poison.

**LLVM.** `block_addr` is `LLVMBlockAddress`, `indirect_br` is
`LLVMBuildIndirectBr` plus `LLVMAddDestination`. Every labeled block exists
even when unreachable (holding only `unreachable`). Bodies are built before
global initializers, which may take block addresses; a label difference is
`trunc(sub(ptrtoint blockaddress, ptrtoint blockaddress))`, Clang's constant.
LLVM leaves equality between two block addresses undefined; only comparison
with null is meaningful. The interpreter compares them as distinct
addresses, so a program comparing two label addresses may differ natively.

**Optimizer.** No pass deletes, merges or threads through a labeled block,
and no pass redirects an `indirect_br` edge. `simplify-cfg` empties an
unreachable labeled block to an `unreachable` stub, once (`Draft::retire_block`),
skips labeled forwarders and select arms and never merges a labeled block
into its predecessor. SCCP marks every `indirect_br` edge executable. DCE,
promotion and GVN treat indirect edges like any other through the shared
edge iterators, so promotion passes slot values on them. LICM leaves a loop
whose header an `indirect_br` outside it enters, since no preheader can be
inserted on that edge, as LLVM does for loops without a preheader. The
inliner refuses a callee with labels or indirect branches, as LLVM refuses
`indirectbr` and address-taken blocks; callers with labels still inline
others (a split keeps the block's start, and so its label).

**Lowering.** Semantic analysis retains each function's address-taken labels
in first-`&&` order (`ControlFacts::address_taken`, `LabelFacts::address`),
the label each `&&label` names and the labels of each constant label
difference; lowering numbers IR labels by that order, so static initializers
lowered before the body refer to the right label. As in Clang, every
`goto *e` passes its `const void *` to one indirect-branch block per
function, whose `indirect_br` lists all address-taken labels, so `n` gotos
and `m` labels make `n + m` edges rather than `n * m`. A computed goto is a
jump with an empty transition: like Clang, it releases no VLA storage it
leaves before the function returns. GNU local labels lower as ordinary
labels; a nested function's jump to one is a non-local goto, and its
`&&label` of one reads the address from the record of the label's function
("GNU nested functions"). `void *` arithmetic steps by one byte with byte
alignment.

A label address in a static table names the function that holds the body
(`Unit::label_target`): for an `always_inline` inline definition that is the
private copy, not the external function it stands in for. A definition with
a label whose address is evaluated (`LabelFacts::evaluated`: one in an
operand of `sizeof` with a constant result is not, and leaves the definition
as it would be without it) is never an `available_externally` copy
(`Unit::addressed_labels`): the private copy of an `always_inline` one stays
an ordinary internal function that its direct calls call, and a plain
inline-only one is not lowered for LLVM's inliner, which expands no function
whose labels have addresses (GCC: "function can never be inlined because it
contains a computed goto"). The nested functions of a definition whose body
is not lowered are not lowered either, `used` ones included, as GCC emits
none: their static tables would name labels of no body (2026-12-10).

**Evidence.** The conformance reproducer `computed_goto_table.c` interprets
and runs natively in every arm. Of the 18 GCC 15.2.0 execute sources that use
labels as values, 10 now pass in the interpreter, the optimized interpreter,
A0 and A1 (none did before); the others need nested functions (4), inline
assembly (2), a global register variable (`pr51447.c`) or hosted headers
(`comp-goto-1.c`, which with MinGW headers interprets correctly but, like
Clang's own build, crashes natively because it assumes 64-bit `long`). The
whole survey (1,677 sources, `--jobs 6 --timeout 10`) has no source and arm
that passed before and fails now; 14 sources pass newly in all four arms,
four of them through `void *` arithmetic or local labels alone. Lua 5.4.9's
`lvm.c` compiles with its `LUA_USE_JUMPTABLE` dispatch table; a Lua built
from 29 bcc-compiled files (A0 and A1; `lua.c` and `loadlib.c` use MinGW
vector types) runs a test script identically to a Clang build.

## Returns-twice calls: setjmp and longjmp (2026-10-16)

Issue #50. One external-symbol contract, `builtins/external.rs`, classifies
the library functions that return twice (`setjmp`, `_setjmp`, `sigsetjmp`,
`__sigsetjmp`, `_setjmpex`, `_setjmp3`, `__mingw_setjmp`,
`__intrinsic_setjmp(ex)`; `vfork`, `getcontext`, `savectx`), restore an
environment (`longjmp`, `_longjmp`, `siglongjmp`, `__longjmp_chk`,
`__mingw_longjmp`) or return MinGW-w64's stack pointer (`mingw_getsp`). No
other phase matches these spellings.

- **Semantic analysis.** The finalized entity retains its effective contract:
  `EntityAttributes::returns_twice` for GNU `returns_twice` or a linked
  function whose C name the catalog lists (glibc declares `_setjmp` without
  the attribute), combined with cataloged assembler requests. An internal or
  local C function of that name alone is not marked.
- **IR.** `Function::returns_twice`, printed and parsed as the header keyword
  `returns_twice` after `align`. Lowering sets it from the retained entity
  contract, including cataloged assembler requests; the textual parser also
  sets it for an unmarked non-internal
  function the catalog lists. Calls are ordinary `call`s. Every safeguard
  asks `Module::returns_twice`, which adds an alias's canonical target's
  flag to its own, and `Module::returns_twice_escapes`, which says whether a
  returns-twice address reaches a value (`func_addr`) or a global
  relocation, so that any indirect call may return twice.
- **Optimizer.** `inline` refuses functions that are or call flagged
  functions or take their address, and their direct wrappers, as before
  but from the effective contract; in a module where such an address
  escapes, a function making an indirect call is refused too. Every call is a memory barrier, and volatile accesses
  stay, which is what C99 §7.13.2.1p3 needs; a non-volatile local changed
  between `setjmp` and `longjmp` is indeterminate, so promotion stays legal.
- **LLVM.** The declaration and every direct call get `returns_twice`, as
  does every indirect call in a module where such an address escapes; LLVM
  then treats the caller as exposing a second return (no stack-slot
  coloring, for example), as for Clang's output.
- **Native back end.** Direct calls to a flagged function or alias, and
  every indirect call where such an address escapes, are marked in machine
  IR. A second return finds the callee-saved registers as they were at the
  first, but memory as the program left it, so the allocator does not
  coalesce a register live across such a call: its spill slot then holds
  only its own value (`docs/design/native-backend.md`, "Calls"). Until
  2026-10-26 the back end refused these calls and addresses.
- **Interpreter.** `setjmp`-family calls store the frame's activation, depth,
  block, position and dynamic-allocation mark in the first 40 bytes of the
  `jmp_buf` (glibc's has 200, MinGW-w64's 256) and return 0. `longjmp`
  checks that frame is the same live activation and that the position
  follows an `i32` call, pops the newer frames and the dynamic objects
  allocated since, and resumes with `val`, or 1 for 0; otherwise it traps
  with `longjmp to an environment that no active setjmp invocation saved`.
  A corrupted record traps the same way. `setjmp` accepts the three x86-64
  shapes of the family, `(env)`, `(env, int savemask)` and MinGW-w64's
  `(env, frame)`, since one spelling (`_setjmp`) has different arities
  across C libraries; others are a signature mismatch. On Linux a call
  that saves the signal mask (`savemask` nonzero, or glibc's function
  `setjmp`) also stores it in bytes 72 to 79, and `longjmp` restores it
  (see the interpreter's signals).
  `mingw_getsp` returns the frame address. `vfork`, `getcontext`, `savectx`
  and attributed functions outside the catalog trap as unsupported.

Evidence: `tests/fixtures/programs/setjmp.c` (nested buffers, longjmp three
frames down, 0 delivered as 1, repeated returns, unchanged non-volatile
locals in a loop, a Lua-style handler chain, glibc `_setjmp` and `sigsetjmp`)
through the interpreter for Linux and, with MinGW-w64's declarations, for
Windows, and natively through LLVM at O0 and with `--opt=bcc` and O2
(`tests/integration/code_generation_cli.rs`); unit tests in `ir/tests/symbols.rs`,
`lowering/tests/extensions.rs`, `optimizer/tests/inline.rs`,
`backend/interpreter/tests/nonlocal.rs`, `backend/llvm/tests/golden.rs` and
`backend/native/tests/selection.rs`. The issue's `setjmp_linux.c`
interprets and runs natively. Lua 5.4.9 with `LUA_USE_LINUX` builds from 33
bcc-compiled units, `ldo.c` (`_setjmp`/`_longjmp`, marked `returns_twice` in
its LLVM IR) included, in A0, A1 and A2; the six corpus scripts and an
error-handling script (`pcall`, `error` objects, `xpcall`, coroutine errors,
20,000 protected calls, to-be-closed variables) print what a Clang -O0
build prints. Lua as one translation unit stops in the interpreter at the
missing `realloc` host function, an unrelated host gap. Windows native
execution (MSVCRT's `_setjmp` with a frame address and SEH unwinding) was
not run for this change.

Native back end (2026-10-26): `setjmp.c` builds with `--backend=native` at
`--opt=none` and `--opt=bcc` and exits 0 (`code_generation_cli.rs`). The
native end-to-end program `setjmp_and_longjmp` (`backend/native/tests/
programs.rs`: a `longjmp` three calls down, a jump back into a loop, ten
non-volatile locals live across the call, volatile ones changed in between,
and an unchanged local copied into a variable the first pass changes)
matches the interpreter with ordinary allocation and with every value in a
spill slot; without the coalescing rule the spilled runs print the changed
copy's value after the second return.

## GNU inline assembly (2026-10-26)

GNU `asm` statements inside functions compile end to end through the LLVM
back end, as Clang compiles them; the interpreter refuses to run them.
Contract: [GCC Extended Asm](https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html),
[Constraints for asm Operands](https://gcc.gnu.org/onlinedocs/gcc/Constraints.html)
and LLVM's [inline assembler expressions](https://llvm.org/docs/LangRef.html#inline-assembler-expressions).
C99 §J.5.10 (p. 514; PDF p. 526) lists `asm` as a common extension.

**Semantic analysis** (`semantic_analysis/assembly.rs`). The operand
expressions are typed by the ordinary expression work; then each constraint
is parsed (`assembly/constraints.rs`: `=`, `+`, `&`, `%`, `,`
alternatives, the generic `r` `m` `o` `V` `<` `>` `g` `X` `i` `n` `s` `p`
`E` `F`, the x86 registers `a` `b` `c` `d` `S` `D` `q` `Q` `R` `l` `U`
`x` `v`, the x87 stack classes `t` `u` `f`, the accepted but unlowered `A`
`y` `k` `Y…`, the ranged immediates `I` `J` `K` `L` `M` `N` `O` `e` `Z`, matching digits and
`[name]`, and `=@cc` flag outputs). Every operand lists the same number
of comma-separated alternatives; analysis takes the first alternative
column in which every operand has a location, as GCC chooses one
alternative for the whole statement, so `"=a,b"` and `"=b,a"` never share
a register. In that column each operand gets one location:

- an output is a modifiable lvalue; it takes a flag, a register when its
  constraint allows one and its type fits (an integer or pointer of at most
  64 bits, `float` or `double`; for an SSE register `x` or `v` also a value
  of 16 bytes, `__int128`, `__float128`, `_Decimal128` or a vector, and
  under GCC's rules any array, structure or union of 16 bytes, which Clang
  refuses), else its memory; an input is an rvalue, so an array or function
  is its address, which `x` holds as 64 bits, as in GCC and Clang;
- an input takes an immediate for a constant its constraint allows (`g`
  only when the value fits a sign-extended 32-bit field; `i`, `g` and `X`
  also take an address constant, but `g` prefers a register for one), else
  a register, else the lvalue's memory;
- a matching input names an earlier output in a register; integers and
  pointers may differ in width (the register holds the input widened or
  narrowed to the output's width, as in GCC), floating values may not.

Memory operands must be addressable (no bit-field, `register` object or
vector element). Clobbers (`assembly/registers.rs`) are any width of an
x86-64 register name with or without `%`, `memory`, `cc` and its LLVM
spellings; `st` and `st(N)` each name their own x87 register. A clobber of
the register an operand's constraint names alone is "impossible
constraints".

The x87 operands follow GCC's register-stack rules
([x86 Floating-Point asm Operands](https://gcc.gnu.org/onlinedocs/gcc/Extended-Asm.html#x86-Floating-Point-asm-Operands);
`X87Plan` in `ir/inline_asm/x87.rs`, which the native back end shares):
an input is popped by the template when it is tied to an output or its
register is clobbered, and never when it is `f`; the popped inputs are the
top of the stack and the other `t` and `u` inputs lie directly below them;
an output names one register (`=t`, `=u`) and the outputs are the top of
the stack afterwards; and an input that is not tied shares no register
with an output. Under the GCC identity a statement that breaks one is an
error with GCC's message, without GCC's operand number ("output constraint
must specify a single register", "output registers must be grouped at top
of stack", "implicitly popped registers must be grouped at top of stack",
"explicitly used registers must be grouped at top of stack", "output
operand must use '&' constraint", "asm operand has impossible
constraints"). Only the errors GCC 13.3 reports at every optimization level
are reported. Two rules are decided by GCC's allocator, so its verdict
changes with `-O`: inputs it proves equal share a register (`"t" (a), "t"
(a)` is an error at `-O0` and compiles at `-O2`), and an `f` input takes
whichever register is free (`"=t" (r) : "f" (x)` likewise). Neither is an
error here (`X87Fault::certain`); the LLVM back end takes them as before,
and the native one refuses what it cannot place. Clang's front end takes
each of these, so under the Clang identity they reach the back ends. The
rules also choose among constraint alternatives, under both identities: an
alternative whose x87 operands break a rule is passed over while another
fits, so `"=t,m" (s) : "t,t" (a) : "st"` stores through the memory output,
as in GCC and Clang, instead of putting the output in the clobbered `%st`
(an alternative that breaks only an allocator-decided rule ranks between;
with none that fits the first is taken and its error reported). The template (`assembly/template.rs`) resolves
`%N`, `%[name]`, the x86 modifiers, `%lN`/`%l[name]` goto labels, `%=`,
`%%`, `%{` `%|` `%}`, keeps only the AT&T alternative of each `{…|…}`
dialect group (the others are skipped unread, as GCC skips them in AT&T
syntax, so they are not checked), and rewrites each
`%z` to the AT&T suffix of the operand's own mode (its C type: `b` `w` `l`
`q` for integers and pointers, `s` `l` `t` for `float`, `double` and x87
`long double`, the byte size of an aggregate memory operand, `q` for a
symbol address), so lowering and the back ends never see `z`, which LLVM
lacks; `%z` on a numeric constant, a flag output or an object of another
size is an error, as in GCC; basic assembly
(no colon) substitutes nothing. Each fault is `SemanticErrorKind::InvalidAsm`
with GCC's or Clang's message. Every `asm goto` label is a jump of the
statement, checked as a `goto` is (an undefined label, or entering a
variably modified scope, is an error), and each has its own jump fact,
which `AsmFacts::jumps` lists in label order. Template numbering follows
GCC: the input each `+` output reads is numbered after the written inputs
(`%N` there names the output), and goto labels after those, so with one
`+r` output the first label is `%l2`. `AssemblyFacts` retains, by statement, the template
pieces, each operand's role and location, the clobbers and whether the
statement is volatile (written so, basic, without outputs, or `goto`).

**IR.** `asm` names a module-level `InlineAsm` descriptor (`ir/inline_asm.rs`):
an LLVM-syntax template (`$N`, `${N:m}`, `${:uid}`, `$$`, `$(` `$|` `$)`),
operands, clobbers, `sideeffect` and `goto` (the template may leave through
a goto label's stub, so an output may be unset). It has no result. Each operand is one
value: a register or flag output is the `ptr` its result is stored to after
the assembly runs, a memory operand the `ptr` it addresses (`bytes N` for an
aggregate), and an input its value; an immediate is an `iconst`,
`global_addr` or `func_addr`, and a tied input (`"0"`) names a register
output of its type. The textual form prints the descriptor inline, as in
`asm sideeffect "addl $1, $0" (out "r" i32 v1, in "i" i32 v2, in "0" i32 v0)
clobber(memory, flags, rcx)`; the verifier checks these rules and the
template's operand numbers. An x87 operand is `t`, `u` or `f` with an
`f32`, `f64` or `f80` value, and the x87 clobbers are kept register by
register (`st0`-`st7`), since a clobbered register that holds an input
says the template pops it. The verifier does not check the register-stack
rules: `InlineAsm::x87_plan` gives a back end the statement's stack or the
rule it breaks, with `t` or `u` inputs of one value sharing a register.

**Lowering** (`lowering/assembly.rs`). Operands are evaluated in order: an
output or memory operand as a place, an input as its converted value, a `+`
register operand as both (it becomes an output and a tied input; a `+`
memory operand becomes a memory output and a memory input of the same
address, Clang's `=*m,*m`, so the statement reads the object as well as
writing it). A register output passes a
fresh slot; its value is then assigned to the lvalue as an assignment
would, so SSA locals, bit-fields, volatile and atomic objects are written
correctly. A `float` in a general register, or an integer in an SSE
register, is reinterpreted with `bitcast`. An output and its matching
inputs share a register as wide as the widest of them, as GCC gives the
pair the wider mode: a narrower input is extended by its signedness, a
wider integer or pointer input keeps all its bits (so `%q2` reads all of
a 64-bit input tied to an `int` output), each unmodified reference to a
narrower operand gets the size modifier of its own width (`%0` stays
`%eax`), and the output takes the low bits when assigned. The shared
register keeps the output's class: an SSE output tied to a wider integer
is an `f64`, whose bits the `int` output truncates (`psrlq $32` on a
`long`, as GCC accepts). A flag output wider than 64 bits (`__int128`) is set from a
32-bit condition and zero-extended when assigned. Lowering checks each
descriptor against the IR's operand rules (`InlineAsm::check`, which the
verifier shares) and refuses one that breaks them, so no statement reaches
the verifier malformed. A local that is a memory operand lives in memory
(`address_taken.rs`). `asm goto` adds a selector output in a stack slot
(a memory operand, so a statement that clobbers every general register
still has room for it) that the template's appended code sets: 0 on
fall-through, and `N + 1` in a local stub
`.Lbcc_asm_goto${:uid}_N` that each `%lN` names; a `switch` on it takes each
label's jump with the cleanups that jump leaves. Outputs are therefore valid
on every path, and no IR terminator needs to know about assembly. Operands in
MMX or register-pair registers, `__int128` or aggregates in registers,
and symbolic immediates with an offset are refused as unsupported.

**Optimizer.** Every pass treats `asm` as a call: it is never removed,
duplicated or moved, it is a full memory barrier for GVN, its pointer
operands escape, and DCE keeps it whether or not it is volatile. The inliner
copies it with its operands; each copy gets its own `${:uid}`.

**LLVM.** `LLVMGetInlineAsm` with Clang's constraint string: register and
flag outputs are the call's results (`=r`, `={ax}`, `=&r`, `={@ccz}`),
stored to their output pointers after the call; memory operands are `=*m`
and `*m` with an `elementtype` attribute. A register set becomes the LLVM
constraint that allows exactly it: one register by Clang's name (`{ax}`,
`{r8}`), `r`, `Q` (`%rax`-`%rbx`) or `R` (the legacy registers); any other
set, such as `ab` or `U`, is refused rather than widened. Every x86
statement clobbers `~{dirflag},~{fpsr},~{flags}`, and `memory` adds
`~{memory}`. The x87 classes are Clang's `{st}`, `{st(1)}` and `f`, and
LLVM's stackifier applies its own form of the stack rules: a clobbered
register that holds an input is popped by the assembly, so each
`~{st(N)}` is passed as written. LLVM also requires the outputs and
clobbers together to be the top of the stack, which GCC's scratch
clobbers further down (`"st(7)"`) are not; such a set is widened to all
eight registers, as every x87 clobber was before 2026-12-10. LLVM then
takes every input as popped, so the template passed to it ends with a pop
of each input GCC's rules say the statement leaves (`fstp %st(N)` below
`N` outputs, `x87_widened_template`): `"t" (a), "u" (b) : "st(7)"` with a
template that keeps both gets two `fstp %st(0)`. Before 2026-12-10 those
inputs stayed on the stack and the eighth call returned a NaN. A statement
that breaks GCC's rules keeps its template. On this widened path two `t`
(or `u`) inputs of different values are refused ("not yet supported by the
LLVM back end: inline assembly with an x87 scratch clobber and x87 inputs
of different values in one register"): GCC gives them one register where
it proves them equal, LLVM loads both, and the number of registers the
template leaves is then unknown (`"t" (a), "t" (a * 1.0) : "st(7)"` leaked
one a call, the NaN again). The other rule GCC's allocator decides, an `f`
input left only an output's register (`"=t" (r) : "f" (x) : "st(7)"`), is
passed on as before: it runs correctly without LLVM optimization, and
LLVM's stackifier aborts on it from `-O1` ("Cannot pop empty stack!").
With goto labels LLVM pops the
x87 outputs on every path, as GCC 13 does, so a template that jumps before
pushing an output underflows the stack there; only the native back end
tests for it.

**Interpreter.** Executing an `asm` traps with "unsupported by the
interpreter: inline assembly, which only compiled code can run"; a program
that never reaches its assembly still runs. Differential tests do not
generate assembly.

**Native back end** (`backend/native/isel/asm.rs`). Selection fixes each
register operand to a physical register (the constraint's, or a free one
of its class, most constrained operand first with backtracking; never `%rsp`, `%rbp` or the spill scratch registers
`%r10`, `%r11`, `%xmm14` and `%xmm15`; a memory operand in a frame object or
at a defined symbol needs none), copies the inputs in, and emits one
`MInst::InlineAsm` that reads the input registers and writes the outputs
and clobbers, so the allocator and frame treat it as they treat a call. A
16-byte value in an SSE register (an `i128` or `f128` operand, which the
back end keeps in two general registers) goes in through a temporary that
`movups` loads, and an output of 16 bytes is stored from its register with
`movups`, as GCC moves it with `movdqa`; the LLVM back end passes `i128` and
`fp128` with the `x` constraint. The
listing writes the substituted template between `#APP` and `#NO_APP`; the
direct object encoder cannot read it, so such a module is assembled by the
bundled clang and `--native-object` refuses it. Operand modifiers outside `b h w k q V z a x t g`
(registers), `a H` (memory) and `c P p a n` (immediates) are refused, as is
a clobber of `%rsp` or `%rbp`; see
[docs/design/native-backend.md](docs/design/native-backend.md).

An x87 operand takes no allocated register, since the native back end
keeps the x87 stack empty between instructions. Selection pushes the
inputs from the scratch bytes in the order the statement's `X87Plan`
gives, deepest first (`flds`, `fldl` or `fldt` by type, so `float` and
`double` operands are widened exactly); the template names each operand by
its stack position, `%st` or `%st(N)`, an input by its place on entry and
an output by its place on exit; and after the statement each output is
popped into its object, top first (`fstps`, `fstpl`, `fstpt`, which round
to the operand's type), and then each input the template left is popped
(`fstp %st(0)`), so the stack is empty again. `f` inputs lie below the `t`
and `u` ones, a later operand above an earlier one as GCC loads them at
`-O0` and `-O1`; GCC's order changes with optimization, so a template
names them by `%N`. Inputs of one value in one register are pushed once.
Every path of an `asm goto` runs the pops, because its labels are stubs
inside the statement, so the template leaves the same stack on each exit,
as GCC's `reg-stack.cc` assumes: popped inputs popped, the others left, a
tied output in its input's place. (GCC 13 emits the pop of an input that
dies at the statement on the fall-through path only and leaks a register
on each jump; bcc pops on both.) Outputs pushed without an x87 input are
the exception, since the GCC manual lets a path that does not read an
output leave it unset: one such output is popped only when `%st` holds a
value (`fxam`), so both a template that jumps before `fld1` and one that
pushes on every path and reads the output at the label keep the stack
balanced (GCC 13 pops on every edge and underflows after the first). The
contract is that every exit leaves the output on the stack or leaves the
stack empty. Refused by name are two such outputs (a path may push either
one, which one test of `%st` cannot tell), such an output beside an x87
input (`fsincos` with a tied input and a second output) or beside a flag
output (`=@ccz`; the test writes the flags), and a statement
that breaks a stack rule under the Clang identity or one of the two rules
GCC's allocator decides. GCC's
`y` modifier (`%st(0)` for `%st`) is not accepted, as Clang does not
accept it.

Evidence: `semantic_analysis/tests/assembly.rs` (locations, template pieces,
clobbers, every fault, goto jumps), `ir/tests/inline_asm.rs` (round trip,
builder, verifier rules, template pieces), `lowering/tests/assembly.rs`, and
`tests/integration/inline_asm.rs`, which runs `rdtsc`, `cpuid`, `+r`,
named, immediate, memory, matching, widened matching, flag, SSE, `%h`,
register clobber, early clobber, global memory, `memory` barrier, `%=` and
`asm goto` operands through LLVM at O0, at O2 and after the bcc optimizer,
and through the native back end with and without the bcc optimizer;
`backend/native/tests/inline_asm.rs` checks register choice, template
substitution, saved registers, flag outputs, fully spilled functions and
the native refusals.

### Vector operands in `%ymm` and `%zmm` registers (2026-12-24)

GCC's `x` and `v` constraints (GCC manual, "Machine Constraints", x86
family: `x` any SSE register, `v` any EVEX-encodable one, `%xmm0`-`%xmm31`)
take a 32- or 64-byte vector into a `%ymm` or `%zmm` register, as an input,
an output, a `+` operand, a matching input (`"0"`) or the register
alternative of `xm` and `vm`; 16-byte operands keep the path above. The
function that holds the statement needs AVX for 32 bytes and AVX-512F for 64
(its `target` attribute or the command line's `-m` options,
`caller_vector_features`). Without it GCC's identity reports "impossible
constraint in 'asm'" and Clang's "invalid input size for constraint 'x'" or
"invalid output size for constraint '=x'" (`LoweringErrorKind::AsmVectorSize`,
an error at the operand). One deviation: GCC 13.3 drops a statement that
is not volatile and whose outputs are all dead before it checks them, at
`-O2` only, so such a statement compiles there; bcc reports it at every
level, as GCC does at `-O0` and for a volatile statement or a live output.
The template modifiers `%x`, `%t` and `%g` name the `%xmm`, `%ymm` and
`%zmm` register of an operand (GCC manual, "x86 Operand Modifiers"), and
clobbers name any width (`"ymm1"`, `"zmm16"`, `"k1"`, `registers.rs`).

The IR has no vector values, so a vector operand is
`AsmConstraint::Vector { bytes, extended }` (`x32`, `v64` in the text) whose
value is the `ptr` to its object: for an input the object holding its
value, for an output the object it is stored to, for a `+` operand both,
and a matching input names the output and passes its own address. The LLVM
back end loads each input as `<N x i64>` before the call, passes Clang's `x`
or `v`, and stores each result after it, so LLVM's register allocator
chooses among `%xmm0`-`%xmm15` for `x` and `%xmm0`-`%xmm31` for `v` (with
AVX-512) and reports "inline assembly requires more registers than
available" where none is left, as for Clang. The native back end gives the
operand a register of the SSE class (`%xmm0`-`%xmm13` in its allocation
order, then the spill scratch registers `%xmm14` and `%xmm15`, which hold
nothing between the vector's load and store unless another output of the
statement is copied out of an SSE register), loads each input with `vmovups`
right before the statement, stores each output right after it, and then
runs `vzeroupper`, which keeps every scalar in a low half, as GCC and Clang
clear the upper halves before returning. It keeps no `%xmm16`-`%xmm31`, so
`v` takes only the low sixteen there, and a statement that leaves none is
refused by name ("inline assembly with more register operands than free
registers"). On Win64, `%xmm6`-`%xmm15` are callee-saved in their low 128
bits only, which both back ends save when a statement's operand or clobber
lands there; the upper halves are the caller's to keep. The interpreter
refuses every `asm` statement, these included.

A GNU local register variable (`register v8 x asm("ymm3")`, GCC manual,
"Local Register Variables") places its operand in its register, as for a
general register: semantic analysis records its SSE register
(`RegisterVariable::Sse`, `%xmm3`, `%ymm3` and `%zmm3` being one hard
register), and lowering narrows `x` and `v` to it, for an input, an
output, a `+` operand, and an input tied to an output, which puts the
output in the variable's register too (as GCC does at `-O2`; a tied
output that is a variable of another register is refused by name), for
general registers as well
(`AsmConstraint::SseRegister` for a scalar or 16-byte value, `Vector {
register }` for a vector, printed `{xmm3}`, `{ymm3}`, `{zmm3}`). LLVM gets
Clang's `{ymm3}`, an `i128` there passing as `<2 x i64>`, which LLVM takes
in a named register; the native back end fixes the operand to the
register. A register outside the class is refused by name: an x87, MMX or
mask register, `%xmm16`-`%xmm31` for `x` or for a scalar or 16-byte value,
and, on the native back end, `%xmm16`-`%xmm31` at all and a scalar in its
spill scratch registers `%xmm14` and `%xmm15` (a vector or 16-byte value
may hold them, unless a scalar SSE output beside it is copied out). Under
GCC's rules the registers above `%xmm15` exist where the command line
enables AVX-512F, though a 16- or 32-byte value there needs AVX-512VL
("register specified for 'x' isn't suitable for data type"), and a clobber
of any width of the variable's register is GCC's "'asm' specifier for
variable 'x' conflicts with 'asm' clobber list" at the statement. Clang
checks only the general registers there ("asm-specifier for input or
output variable conflicts with asm clobber list", at the clobber) and
refuses a name of another width than the value's register (`%xmm3` for a
32-byte vector, `%ymm3` for a `double`: "register 'XMM3' allocated for
constraint '{xmm3}' does not match required type"), which GCC takes as the
whole register.

An input tied to a `+` output, which is an input already
(`"+r" (a) : "0" (b)`), is GCC's "inconsistent operand constraints in an
'asm'" and Clang's "invalid input constraint '0' in asm"; before
2026-12-24 it reached LLVM, which crashed on it. Under `-masm=intel` the
native back end refuses a module with inline assembly by name: lowering
picks the Intel alternative of each `{att|intel}` group, and the native
listing writes operands in AT&T syntax, which an Intel template would read
in the wrong order (the LLVM back end prints them in Intel syntax).
File-scope assembly, which has no operands, is written between
`.intel_syntax noprefix` and `.att_syntax` there, as LLVM writes it.

Evidence: `tests/integration/inline_asm_vectors.rs` checks the IR LLVM
receives, the native listing (loads, the template's register names under
each modifier, the store, `vzeroupper`), each width's feature in both
identities, the refusals, Win64's saved registers, and runs programs of
every operand form, register pressure, and each of the sixteen low
registers as the only one left, through both back ends at O0 and O2 where
the host has AVX2 or AVX-512F. A differential of 352 generated statements
(moves, integer and floating arithmetic, shuffles, blends, inputs, outputs,
`+` and matching operands, early clobbers, `xm`, modifiers, clobber sets
and the sixteen-register sweep, under `target` attributes and under
`-mavx2`/`-mavx512f`) compared every value with Clang 23 at O0: Clang and
GCC 13.3 at O0 and O2 and bcc's eight configurations (both identities, both
back ends, O0 and O2) agree on all 3,872 results. libdeflate 1.22, whose
`adler32_template.h` keeps up to twelve `%zmm` operands of `"+v"` in one
statement, builds and passes its tests under the GCC and Clang
personalities on both back ends.

## GCC's builtin setjmp and longjmp (2026-10-27)

GCC's `__builtin_setjmp (buf)` and `__builtin_longjmp (buf, 1)` ([Nonlocal
Gotos](https://gcc.gnu.org/onlinedocs/gcc/Nonlocal-Gotos.html)) are the
lightweight pair: a five-word buffer, no signal mask and no saved
registers, so the compiler keeps every value live across the setjmp where
the second return finds it. The buffer layout is LLVM's, which GCC shares on
x86-64: word 0 the frame address, word 1 the resume address, word 2 the
stack pointer.

- **Semantic analysis.** Both are GNU builtins (`builtins/scalar.rs`).
  GCC's prototypes type the buffer `void *`, so any object pointer converts
  (Clang's `void **` rejects `int[5]` and GCC's `pr60003.c`). The value must
  be an integer constant that is 1 after conversion to `int`
  (`ConstantConstraint::ConvertedIntegerValue`, diagnosed as
  `InvalidLongjmpValue`), as GCC and Clang require; one the conversion
  changes, such as `4294967297LL`, gets Clang's default-on
  `-Wconstant-conversion` warning (a new group, also controlled by
  `-W[no-]conversion`), as GCC warns with `-Woverflow`. Clang rejects the
  floating `1.0` that GCC converts, and so does bcc.
  `__builtin_longjmp` does not return, like Clang's builtin. Neither GCC 15
  nor Clang diagnoses a `__builtin_longjmp` in the function that called
  `__builtin_setjmp`, which the GCC manual forbids; it works on every bcc
  arm as with Clang (GCC -O2 crashes on it).
- **Lowering** emits what Clang emits: `frame_address` stored in word 0,
  `stack_save` stored in word 2, then `sjlj_setjmp buf`, an `i32`;
  `__builtin_longjmp` becomes `sjlj_longjmp buf` and `unreachable`.
- **Optimizer.** Both opcodes have side effects (`dce`) and are full memory
  barriers (`memory_write`). A function containing `sjlj_setjmp` has an
  unsafe frame, so `inline` refuses it and its direct wrappers; GCC never
  copies a function that receives a non-local goto and rejects
  `always_inline` on one, which LLVM inlines (the bcc pipeline then keeps
  the call, and a jump back into its returned frame is undefined). As for
  `setjmp`, promotion stays legal: a non-volatile local changed between the
  setjmp and the jump is indeterminate (C99 §7.13.2.1p3).
- **LLVM** gets `llvm.eh.sjlj.setjmp` and `llvm.eh.sjlj.longjmp`, which need
  no function attribute: the frame address keeps a frame pointer, and the
  X86 back end saves every callee-saved register of a function using them.
- **Native back end** (`isel/stack.rs`). The buffer goes in `%rdi`.
  `MInst::SjljSetjmp` stores a resume label in word 1 and sets `%eax` to 0;
  at the label `%eax` becomes 1, and a frame addressed from `%rbp` first
  derives `%rbp` from the frame address it arrives with. Its clobber set is
  every register but `%rsp` (and a frame pointer), so nothing stays in a
  register across it, the prologue saves every callee-saved register, and
  `Liveness::live_across_returns_twice` keeps the values live across it out
  of coalescing, as for a returns-twice call. `MInst::SjljLongjmp` is LLVM's
  `movq (%rdi), %rbp; movq 8(%rdi), %rax; movq 16(%rdi), %rsp; jmpq *%rax`.
- **Interpreter.** `sjlj_setjmp` keeps the record `setjmp` keeps in the
  three words the frame address and stack position leave free: word 1 the
  block and position after it, word 3 the activation, word 4 the depth and
  the dynamic-allocation mark. `sjlj_longjmp` checks it like `longjmp` (the
  position must follow an `sjlj_setjmp`), so a jump to a returned frame, an
  unfilled buffer or a library `setjmp` record traps.

Evidence: `tests/fixtures/programs/builtin_setjmp.c` (a jump three frames
down, integer, pointer and double values live across, the caller's
callee-saved registers, 1,000 repeated jumps, a setjmp in a loop body, VLAs
and `alloca` before and after the setjmp, a jump through a copied buffer,
nested handlers) prints what GCC 15 and Clang print at -O0 and -O2 in the
interpreter (with and without `--opt=bcc`), through LLVM at O0 and O2 and
through the native back end with and without the bcc optimizer
(`code_generation_cli.rs`), and matches the interpreter in the native
end-to-end programs with ordinary allocation and with every value spilled;
with the callee-saved registers left out of the clobber set the native run
prints wrong values and crashes. Unit tests: `ir/tests/stack.rs`,
`lowering/tests/extensions.rs`, `semantic_analysis/tests/scalar_builtins.rs`,
the `sema-builtin-setjmp` diagnostic golden, `optimizer/tests/{dce,inline}.rs`,
`backend/interpreter/tests/nonlocal.rs`, `backend/native/tests/selection.rs`
and `operands.rs`. GCC torture (Linux, six arms): `built-in-setjmp.c` and
`pr84521.c` pass on every arm, up from none; `pr64242.c` passes on the four
compiled arms and stops the interpreter at its subtraction of pointers to
distinct `alloca` blocks; `pr60003.c` reads a non-volatile local changed
after the setjmp, which C leaves indeterminate and bcc's SSA locals do not
keep, failing as Clang -O1 and -O2 do. The `builtins/*-chk.c` tests compile
and link on every compiled arm; at O0 their checks do not run, and at
`--opt=bcc` they stop before their first `__builtin_setjmp` on fortify
folding, as GCC -O2 does outside the DejaGnu harness.

## GCC's untyped calls: `__builtin_apply` (2026-12-10)

GCC's `__builtin_apply_args ()`, `__builtin_apply (fn, args, size)` and
`__builtin_return (result)` ([Constructing
Calls](https://gcc.gnu.org/onlinedocs/gcc/Constructing-Calls.html)) pass a
function's own arguments on to another function and return whatever that
returns, without either type: the first saves the argument registers and
the address of the stack arguments in a block, the second copies `size`
bytes of stack arguments, reloads the registers and calls, saving every
register a result may come back in, and the third reloads those and
returns. GCC's `pr47237.c` and nine `gcc.dg` run tests use them. They are
implemented for the GCC identity on System V x86-64, on every back end
but WebAssembly's.

**Blocks.** GCC documents both blocks as opaque. bcc lays them out as GCC
13 does on x86-64 (`apply_args_size` and `apply_result_size` in GCC's
`builtins.cc`, read off `gcc -S`), in `src/abi/apply.rs`, so that the
three operations agree in every back end:

```text
argument block, 192 bytes, aligned to 16
  0  the address of the stack arguments   48 .. 176  %xmm0 .. %xmm7
  8  %rax    16  %rdx    24  %rcx        176  %r8
 32  %rsi    40  %rdi                    184  %r9

result block, 96 bytes, aligned to 16
  0  %rax     8  %rdx    16  %rsi    24  %rdi
 32  %st(0)  48  %st(1)  64  %xmm0   80  %xmm1
```

- **Semantic analysis.** Three GNU builtins of GCC alone
  (`Feature::GccOnlyBuiltins`, `builtins/scalar.rs`), typed as GCC 14's
  `builtins.def` types them; see
  [semantic-analysis.md](semantic-analysis.md#retained-builtin-contracts-and-checked-instances).
  Clang has none, so its identities report the names as unknown.
- **IR.** `apply_args` (a `ptr`), `apply fn, args, size` (a `ptr`, with its
  own instruction format of three operands) and `apply_return block`, which
  leaves the function whatever its signature's result, so `unreachable`
  follows it, as after `sjlj_longjmp`. Every `apply_args` of one activation
  is the same block, filled on entry. A function with an `apply_args` whose
  C definition has no prototype (`f () { ... }` or an identifier list
  before C23) is marked `unprototyped`: a correct call may pass it
  arguments its signature does not name (C99 §6.5.2.2p6), which only the
  machine's registers show. ABI lowering passes the three through
  unchanged and refuses them, before anything changes, for every convention
  but System V's (`AbiErrorKind::ApplyConvention`); C lowering refuses the
  builtins by name on those targets first ("... on this target: only the
  System V x86-64 argument and result registers are implemented"). It also
  gives GCC's error for an emitted `always_inline` function that calls
  `__builtin_apply_args` or `__builtin_return` ("function 'g' can never be
  inlined because it uses '__builtin_return' or '__builtin_apply_args'",
  at the function's name): GCC reports it from its inliner, so not under
  `-fsyntax-only`, nor for an unused `static` function it drops, nor for
  `__builtin_apply` alone (probed with GCC 13.3 at `-O0` and `-O2`).
- **Optimizer.** `apply` and `apply_return` have side effects (`dce`) and
  are full memory barriers (`memory_write`): the callee is unknown. A
  function with any of the three has an unsafe frame, so `inline` and the
  always-inliner refuse it and its direct wrappers, as GCC never copies
  such a function. An address passed to `apply` escapes (`sroa`, `promote`,
  the native back end's slot sharing).
- **Native back end** (`isel/apply.rs`): the registers themselves, as GCC
  expands the builtins. A function with an `apply_args` stores the six
  general argument registers, `%rax`, the eight vector registers and the
  address of its stack arguments into a 192-byte frame slot before its
  entry sequence touches a register. `apply` lowers `%rsp` by `size`
  rounded up to 16 (so the frame is addressed from `%rbp`, as with a
  `dyn_alloca`), copies the bytes with `rep movsb`, reloads the argument
  registers, sets `%al` to 8 and calls; then it stores `%rax`, `%rdx`, both
  x87 results (two pops, as GCC emits them: the second pops an empty
  register when the callee returned at most one, which raises the x87
  invalid flag in GCC's code as well), `%xmm0` and `%xmm1` into a 96-byte
  slot of its own and restores `%rsp`. `apply_return` reloads `%rax`,
  `%rdx`, `%xmm0` and `%xmm1` whatever the function's type and pushes the
  x87 registers its own result uses, which is what GCC's register-stack
  pass leaves of its `fldt` pair.
- **LLVM back end** (`llvm/apply.rs`). Clang does not implement the
  builtins and LLVM has no intrinsic for them, so the choice was between
  inline assembly in the calling function and a routine of its own:
  - `apply` calls `__bcc_builtin_apply (fn, args, size, result)`, an
    assembly routine the module carries as `module asm` (hidden and weak,
    in a COMDAT group section of its own name, so that a link of several
    objects keeps one copy of its 170 bytes, as of a C++ inline function;
    appended at the first use): GCC's expansion,
    without its shadow-stack and stack-probe code. To LLVM it is an
    ordinary C function, so the caller's frame, stack alignment and red
    zone need no care, which inline assembly that moves `%rsp` and calls
    would. `--emit=llvm` shows the routine.
  - `apply_args` cannot read registers in LLVM IR. The entry block
    fills the block from what the function knows it received: each
    parameter the convention passes in a register goes to that register's
    word (`abi::apply::Assigner`, the System V assignment over the
    post-ABI signature; a narrow integer extended as it arrived), a
    variadic function copies its `va_list`'s register save area first,
    and the stack arguments are where the caller left them, 16 bytes above
    `llvm.frameaddress(0)`, which also keeps a frame pointer. An
    `unprototyped` function has no parameters to fill the block from, so
    it is refused by name ("not yet supported by the LLVM back end:
    __builtin_apply_args in a function without a prototype (@f) ...")
    rather than given a block of zeros.
  - `apply_return` is a `ret` of the function's own LLVM type, loaded
    from the result block words its registers are. A function returning
    `void` has no such type: LLVM would emit `ret void` and leave the
    caller whatever the code before it left in the registers, so it is
    refused by name too ("... __builtin_return in a function returning
    void (@f) ..."). A function returning a structure in memory returns
    its hidden pointer, which is what the block's `%rax` holds after a
    callee of the same type.
  - The function is `noinline`, has `"disable-tail-calls"`, and is listed
    in `llvm.compiler.used`, and each stack parameter gets an
    `llvm.fake.use`: the routine reads the stack behind LLVM's back, and
    without these LLVM's interprocedural passes fold constant arguments
    into an internal forwarder or call a stack parameter dead, and the
    callers then pass nothing (found with LLVM's `default<O2>`). A store
    to an `alloca` is no substitute for the fake use: LLVM's argument copy
    elision makes the incoming slot that `alloca`'s storage.
- **Interpreter** (`interpreter/apply.rs`). No registers either: it fills
  and reads the same blocks, byte for byte, as the convention places the
  values of a post-ABI signature. `apply_args` stores each parameter and
  variadic argument in its register's word or in an object standing for
  the stack arguments; `apply` reads each parameter of the callee's own
  signature back the same way and pushes its frame (a variadic callee's
  `va_list` areas are the block's register words and the rest of the stack
  object). That frame was entered with everything the block holds, so its
  own `apply_args` is a copy of the block, made at the call: a forwarder
  of a forwarder passes on every register and stack argument, the
  anonymous ones and those its signature does not name, any number of
  times. The frame's return fills a fresh result block, which
  `apply_return` reads by the returning function's signature. `size` is
  not used.

What differs from GCC (probed with a parameterless definition called with
two `long`s, a `void` function returning a `double`, and a forwarder of a
forwarder of a variadic function, all of which GCC and the native back
end serve). The LLVM back end refuses what it can tell it cannot forward;
what is left is a function whose own type does not say what it was
called with or what it returns:

| | GCC and native | LLVM | Interpreter |
| --- | --- | --- | --- |
| A function defined without a prototype (`f () { ... }`) taking its argument block | the registers its caller loaded | refused by name | stops at the call through the other type, as for any such call |
| `__builtin_return` in a function returning `void` | `%rax`, `%rdx`, `%xmm0`, `%xmm1` reloaded | refused by name, also for a `void` forwarder of a `void` function (write it without `__builtin_return`) | returns; a call through another type stops |
| A register that carried no parameter the prototype declares: a prototyped, non-variadic function called with more arguments than it names (through another type, or by `__builtin_apply` with a block of a function taking more) and forwarding them | what the caller left | zero: only the declared parameters, and all of a variadic function's, are forwarded | forwarded when entered by `__builtin_apply`; a call through another type stops |
| `__builtin_return` in a function whose declared result uses other registers than the block's callee did (`long f ()` forwarding a `double` function) | `%rax`, `%rdx`, `%xmm0`, `%xmm1` reloaded | only the declared result's registers are reloaded | the declared result's words of the block |
| A `size` larger than the stack arguments received | copies what is above them | the same | no copy; a callee reading past them stops |
| A callee the program does not define, or a nested function | called | called | refused |

Vectors in YMM registers are not in GCC's block either.
`__builtin_apply_args` is `void *(...)` as in GCC: arguments are evaluated
and their values ignored.

Evidence: `tests/fixtures/programs/builtin_apply.c` (27 lines of output:
integers and pointers in all six registers, `double` and `float` in the
vector registers, `long double` on the stack and in `%st(0)`, nine
integers and ten doubles, structures in INTEGER+SSE, two SSE, two INTEGER
registers and in memory with the hidden pointer, `__int128`, the three
complex results, a variadic callee reached from a variadic and from a
prototyped forwarder with 18 arguments, a variadic forwarder of a
prototyped callee, the block handed to another function, a forwarder of a
forwarder, variadic forwarders two and three deep, two calls from one
block, and `__builtin_return` in functions of ten result types) and `builtin_apply_frames.c` (100,000 calls from
one frame, a variable-length array and a `va_list` beside the call, a
function calling itself through its own block after changing a stack
argument in it, and 8 kB of stack arguments) print what GCC 13.3 prints at
`-O0` and `-O2` in the interpreter with and without `--opt=bcc`, through
LLVM at O0, with `default<O2>`, with O2 code generation alone, after
`--opt=bcc` with each, with `-fPIC` and with `-g`, and through the native
back end with and without the bcc optimizer and frame pointers
(`code_generation_cli.rs`). A second test there
(`untyped_call_forwarders_chain_and_refuse_what_llvm_cannot_forward`)
holds what an independent review found: the forwarder chain through a
wrapper that names one parameter (interpreter and native), the evaluated
arguments of `__builtin_apply_args`, a pointer as the byte count, the two
LLVM refusals with the native back end's answers (42 and 12.5, as GCC),
GCC's `always_inline` error, and two objects linking to one copy of the
routine. Unit tests:
`ir/tests/stack.rs` (text, verifier, the LLVM module), `abi/tests/
rewrite.rs`, `lowering/tests/extensions.rs`, `optimizer/tests/{inline,
dce}.rs`, `backend/interpreter/tests/nonlocal.rs`, `backend/native/tests/
selection.rs` and `semantic_analysis/tests/scalar_builtins.rs`. GCC
torture (Linux, six arms): `pr47237.c` passes on every arm, up from
lowering-unsupported on every arm. Of GCC 15.2's `gcc.dg` tests of the
builtins, the run tests `builtin-apply2.c`, `builtin-apply3.c`,
`builtin-apply4.c`, `builtin-return-1.c` and `torture/stackalign/
builtin-apply-{2,3,4}.c` exit 0 on the two interpreter arms, three LLVM
arms and two native arms, and the compile tests `builtin-apply1.c`,
`builtin-apply5.c`, `torture/stackalign/builtin-apply-1.c` and
`gcc.c-torture/compile/930623-1.c` compile on the five compiled arms;
`torture/stackalign/builtin-return-{1,2}.c` stop in semantic analysis at
their `__asm__ ("" : : "" (dummy))`, whose empty constraint bcc refuses,
before any of this. `i?86` and MMX tests (`gcc.target/i386/
builtin-apply-mmx.c`) and the `strub` ones do not apply.

Remaining: Win64 (GCC's MinGW port has the builtins, with other registers
and the home area; bcc refuses them there by name) and WebAssembly; the
LLVM refusals and differences in the table, which need the registers
themselves (an entry sequence LLVM IR cannot express); GCC's
`-Wattributes` warning "'always_inline' function might not be inlinable"
beside its error.

## WebAssembly back end (2026-10-27)

`--target=wasm32-wasip1` (also spelled `wasm32-wasi`) and
`--target=wasm32-unknown-unknown` select bcc's own WebAssembly code
generator (`src/backend/wasm`), which needs no LLVM, so the explorer's
in-browser compiler has it too.

**Target.** The data model is Clang's `WebAssembly32TargetInfo`
(`TargetLayout::ILP32_WASM`): ILP32 with 64-bit `long long`, 16-byte
aligned `__int128`, `long double` as IEEE binary128 (16 bytes, 16-aligned),
a `char *` `va_list`, signed `char`, and `int` for `wchar_t` and `wint_t`.
The predefined macros are frozen from the bundled Clang like the other
targets' (`scripts/update_target_macros.py`), including the
`__wasm_*__` feature macros Clang's default CPU claims. `_Float16` and
`__bf16` are refused as Clang refuses them there ("not supported on this
target"), with their `f16` and `bf16` constant suffixes and GCC's
`__FLT16_*`/`__BFLT16_*` macros, so complex halves do not arise either;
`_Float64x` does not exist. `__fp16` stays the storage type it is on
every Clang target: two bytes whose values compute in `float`, loaded
and stored as `i16`, and converted by compiler-rt's routines as LLVM's
code for Clang calls them (`__extendhfsf2`, then `f64.promote_f32` for a
`double`; `__extendhftf2`; and `__truncsfhf2`, `__truncdfhf2` and
`__trunctfhf2`, each one call that rounds once; integers convert through
`float`, as Clang's lowering does), which the bundled runtime defines and a
freestanding module imports; a single-element record of one travels as
its bits in an `i32`, as Clang passes it. A
`long double` constant is parsed and folded in binary128
(`FloatTokenType::LongDouble128`, `binary128_type`), so `1.0L / 3.0L`
and `LDBL_MAX` are exact; lowering gives `long double` the IR type `f128`.

**Pointers in memory.** The IR's `ptr` stays opaque and its SSA width is
the back end's business, but a pointer object is four bytes on wasm32.
Lowering (`lowering/emit.rs`, `narrow_pointer_access`) therefore accesses
pointer objects of an ILP32 module as `i32` with `ptrtoint`/`inttoptr`, so
every load and store the optimizer and the back end see has the object's
size, and records pointer members of small aggregates as `i32` scalars.
`Module::pointer_bytes` (4 for a `wasm32` triple) sizes address
relocations (`Relocation::size`). `ptr_add` offsets stay `i64`; the back
end wraps them to 32 bits. The interpreter and the LLVM back end refuse
wasm32 modules.

**ABI** (`abi/wasm.rs`): Clang's basic C ABI. Narrow integers are widened
with their signedness; a structure or union whose one scalar covers it
travels as that scalar both ways, an empty one not at all, any other
argument as a pointer to the caller's copy and any other result through
`sret`. Complex values are aggregates. Variadic arguments go to a buffer in
the caller's frame, each at its alignment in slots of at least four bytes
(aggregates other than single-element ones by address), whose address is
passed after the fixed parameters; `va_arg` walks a `char *` cursor. An
`i128` or `f128` result is returned through an address passed first, as
LLVM demotes it. Lowering decides single elements as Clang's
`isSingleElementStruct` does, from the C types, and records the verdict as
the aggregate flag `single_element` for this target only
(`TargetLayout::record_passing`): unnamed and zero-width bit-fields, empty
records and zero-length arrays are skipped, one-element arrays and nested
records are looked through, a lone named bit-field counts as its declared
type (`struct { int x : 3; }` travels as an `i32`), and two members, a
complex value or padding make the record indirect, so `union { int a; int
b; }` is passed by reference. `src/backend/wasm/tests/abi.rs` compares 27
shapes with the bundled Clang.

**Code generation.** Each SSA value gets a local (`i128` and `f128` two
`i64` locals); constants and addresses of globals, functions, slots and
labels are recomputed at each use. Values narrower than 32 bits live in
`i32` locals zero-extended. The stackifier (`stackify.rs`) is Ramsey's
"Beyond Relooper" translation along the dominator tree with an explicit
work stack; an irreducible graph (and nothing else) gets a dispatch loop
over all blocks with a label local. `switch` becomes `br_table` when its
cases are dense and a comparison chain otherwise, or always under
`-fno-jump-tables`, as in Clang (the option is the program's: the bundled
runtime keeps its tables, and so does the dispatch loop, which is not a
`switch`); `indirect_br` compares
the label values: `block_addr` of a label is the address of a byte of
linear memory the linker reserves for it after the data, one for each label
of every linked function (`Linked::label_address`), so a label's address is
not null, no object's, no function's (a table index, which the linker keeps
below the reserved bytes) and no other label's, in whichever function, as
GCC's are (2026-12-10; each function numbered its own from 1 before, and the
first label of one compared equal to the first of another and to the
function with table index 1).
Stack slots, call temporaries and the variadic buffer live in a frame on
the shadow stack below global 0, `__stack_pointer`, which is restored on
every return; `dyn_alloca` and `stack_save`/`stack_restore` move it.
Atomics are plain accesses (one thread). `i128` multiplication, division
and shifts, `f128` arithmetic, comparisons and conversions, and `frem`
call the compiler-rt routines Clang calls (`codegen/calls.rs`,
`Routine`); `sqrt`, `fabs`, `floor`, `ceil`, `trunc`, `rint`,
`nearbyint`, `copysign` and `memcpy`, `memmove`, `memset` become
instructions when library builtins are allowed. Features used beyond
WebAssembly 1.0: mutable globals, sign-extension operators, non-trapping
float-to-int conversions and bulk memory, all in WebAssembly 2.0. Inline
assembly whose template is empty (`asm ("" : "+r" (x))`, an optimization
barrier) runs nothing: a register output tied to an input takes the input's
value and any other output keeps its object's (`codegen/assembly.rs`,
2026-12-19). A call whose type is not that of the function it calls
(through a declaration without a prototype, or a converted pointer to a
known function, which lowering calls as `call_indirect` of `func_addr`)
calls the function directly as LLVM's `WebAssemblyFixFunctionBitcasts`
wrapper does, where `call_indirect` would trap on the signature: an
argument passes when its IR type and extension are the parameter's, extra
arguments are dropped or become a variadic definition's variadic ones,
missing ones and a missing result are zero, and any other difference traps
before the callee runs (`codegen/adapted_calls.rs`, 2026-12-19; the
research record's "Call adapter" compares each case with Clang). A direct
call the linker resolves to another unit's definition of another type goes
the same way, so the module stays valid. Refused with a diagnostic:
functions that return twice (`setjmp`; the bundled `<setjmp.h>` is an
error, as wasi-libc's is without the exception-handling proposal), GCC's
builtin setjmp, inline assembly with instructions in its template or
operands constrained to x86 registers, file-scope assembly,
`__builtin_return_address`, the time-stamp counter, `f16` conversions and
an atomic compare-exchange of an object without a lock-free size.
Semantic analysis takes only Clang's generic `asm` constraints on
WebAssembly and no register clobber but `memory` and `cc`, as Clang.
Of the tail-call proposal, `-mtail-call` enables `return_call` and
`return_call_indirect` (see "Sibling calls"); the module carries no
`target_features` section, which Clang's linked modules have.

**Linking** (`link.rs`). The program's module and, for WASI, the bundled
runtime's modules are linked by name, keeping only what `_start` (WASI) or
the program's external functions (freestanding) reach; a definition of
the program's replaces the runtime's of the same name, as one in an object
file replaces a C library archive's member (2026-12-19), with wasm-ld's
warning when its type differs ("function signature mismatch"); the runtime
is compiled as an interposable library
(`CompilerConfiguration::with_interposable_library`), whose external
functions the optimizer copies into no caller, so its own calls reach the
replacement. Linear memory is a
1 KiB guard, a 1 MiB shadow stack growing down (an overflow wraps out of
bounds), the data, and the heap from `__heap_base`. Table entry 0 is null.
A freestanding module imports every function it calls but does not define
from `env` and exports `memory` and its external functions; its
constructors run from the start section. Linker-provided names:
`__bcc_wasi_NAME` (the WASI import `NAME`), `__bcc_wasm_memory_size` and
`__bcc_wasm_memory_grow`, `__heap_base`/`__data_end`,
`__wasm_call_ctors`/`__wasm_call_dtors`, and `__bcc_main`, the adapter that
calls `main` with as many of `argc` and `argv` as it takes.

**Runtime** (`backend/wasm/runtime.rs`, `runtime/*.c`, headers in
`src/headers/wasi/`, found through the embedded `<wasi-libc>` directory in
the C library's place in the search). It is C compiled by bcc itself, once
per thread, and kept in an arena until the thread exits
(`runtime::with_modules`; its build takes none of the program's flags, so
the target is the whole key): startup and exit, `atexit`, `abort` (status 134),
`malloc`/`calloc`/`realloc`/`free`/`aligned_alloc`, `<string.h>`,
`<ctype.h>`, `<stdlib.h>` conversions, `qsort`, `bsearch`, `rand`,
buffered `<stdio.h>` on descriptors 0-2 (stdout line-buffered, stderr
unbuffered) with the whole `printf` family, whose floating conversions are
exact (big-integer expansion, ties to even, as glibc; precisions beyond its
digit buffer are padded, never copied), a small `scanf` that honours every
length modifier (`L` as `ll` for integers, as glibc), reads only the
longest valid prefix of a number, of any length, and fails when that
prefix is not a whole number (`0x`, `1e+`), `strtof`, `strtod` and
`strtold` correctly rounded to their own formats for subject sequences of
any length (`floatscan.c`: musl's `decfloat` scales the decimal digits in
base-10^9 words until their integer part is a 113-bit significand, which
integer code rounds once to `float`, `double` or binary128 `long double`;
glibc's end pointers and `ERANGE`, with tininess after rounding), so `%f`,
`%lf` and `%Lf` are too, the C23 `0b` prefix in `strtol` and `%i` under
the `__isoc23_*` names to which the headers redirect for `-std=c23`,
`gnu23` and `_GNU_SOURCE`, as glibc's do (other modes keep C17's
behaviour; `%b` reads binary in every mode, as in glibc 2.38 and later),
`<math.h>` (`sin`, `cos` and `tan` are FreeBSD's
fdlibm with Payne-Hanek argument reduction, translated from rust-lang/libm
under its MIT and Sun notices, so they give musl's results, which can
differ from glibc's by a few ulps; the float variants round the double
result; the other transcendental functions are accurate to about an ulp,
not correctly rounded; `nan`, `nanl`, `strtod` and `strtold` keep NaN
payloads, and `nextafter` and `nextafterl` set `ERANGE`, as glibc),
`<time.h>`, `<fenv.h>` as wasi-libc has it for floating point that rounds
to nearest and keeps no status flags (`FE_TONEAREST` alone, `FE_ALL_EXCEPT`
0, 2026-12-19), `posix_memalign`, and compiler-rt's `i128` and binary128 routines (the
floating-to-integer conversions with compiler-rt's exact saturation rules)
and its complex multiplication and division (`__mulsc3` to `__divtc3`, with
Annex G's recovery of infinities).
Allocation sizes that would wrap fail with `ENOMEM`, and the heap never
takes memory's last page, whose end would wrap to 0. Files cannot be
opened.

**Output.** `--emit=wasm` writes the binary module, `--emit=wat` (and
`--emit=asm`, `-S`) its text, and `-o x.wasm` the binary; `-c` and linking
several sources are refused. The binary has a `name` section and a
`bcc.sourcemap` custom section (`encode.rs` documents the format: entries
of code offset, function index, IR block, IR instruction, source line;
every function's code starts with an entry, line 0 for a prologue or a
function the linker made).
Lowering records each instruction's physical source line for wasm targets
(`Body::inst_line`, kept by ABI lowering, dropped by optimizer rebuilds), so
at `-O0` every IR instruction's entry has a line. The explorer returns the
binary, the text and the same table (`ExplorerOutput::wasm`). `scripts/wasm/run.mjs` runs a
WASI module under Node; `scripts/wasm/survey_torture.py` surveys GCC's
c-torture execute tests.

## GNU vector values (2026-10-29)

A `vector_size` vector has no IR type. Lowering (`lowering/vectors.rs`)
gives it `Repr::Aggregate`: it lives in memory, its lanes `stride` bytes
apart, and its value is the address of an object holding it, so objects,
members, arrays, assignment, calls, results, `?:` and atomics treat it as a
structure. Every operator is scalarized: it loads each lane of its operands
with the alignment the lane's offset leaves, computes the lane with the
scalar instruction of the lane type, and stores it into a fresh stack object,
the result. Integer lanes wrap (no `nsw`): GCC and Clang leave vector
overflow undefined and both unoptimized builds wrap. A comparison
sign-extends each `i1` into its mask lane; a scalar operand converted by
semantic analysis with an arithmetic conversion is converted once and
stored into every lane (a splat), and one converted by assignment is
reinterpreted (Clang's lax conversion of a scalar as large as the vector).
Casts reinterpret bytes. A subscript of a vector lvalue is a place inside
its object; of an rvalue, the lane's value. `__builtin_shufflevector` with
constant indices copies lanes; the run-time shuffles (GCC's
`__builtin_shuffle`, Clang's two-operand `__builtin_shufflevector`) copy
the inputs side by side and index that table by each mask lane modulo the
lane count; `__builtin_convertvector` converts each lane as a C conversion;
`__builtin_bit_cast` stores and reloads. The back ends see only scalar
code, so no back end needs vector types; LLVM's SLP vectorizer may put the
lanes back together at `-O2`.

**Calls.** `vectors::abi_layout` describes a vector parameter or result as
an `AggregateLayout` flagged `vector`, whose scalars are not its lanes but
the registers the claimed compiler uses, chosen at lowering because the
rules depend on the identity; no scalars means memory. System V
(`abi/sysv.rs`): 16 bytes in one SSE register (`f128` carries the bits), 8
in an SSE eightbyte (`f64`), 1, 2 or 4 in a general register; a 32-byte
result comes back in XMM0 and XMM1 for Clang (`f128, f128` at offsets 0
and 16) and through memory for GCC; larger ones and every larger argument
go to memory (`byval`, aligned as the vector). GCC passes one-lane `float`,
`double` and `long double` vectors in memory; Clang passes the `float` as
an integer, the `double` argument in memory with its result in XMM0, and
the `long double` as x87 data. With AVX (`-mavx`, `-march=x86-64-v3`), a
32-byte vector carries the layout flag `wide`, and so does a record of 32
bytes that `lowering/wide_vectors.rs` finds travels whole under the claimed
compiler's rules: `abi/sysv.rs` gives a named argument one vector register
(`ParamAbi::VectorRegister`, a pointer to the copy in the IR, which the LLVM
back end loads into a `<4 x i64>`) and a result `registers(f128, f128, offset
16, whole 32, ...)`, one `<4 x i64>` for the LLVM back end. An unnamed one goes
on the stack, as psABI §3.5.7 says, and when the eight vector registers are
used so does a named one. A call of a function without a prototype passes it
in YMM as well, as an ordinary call, as Clang's `isNoProtoCallVariadic` does.
A larger result is `whole N` for Clang where four of the function's widest
registers hold it (64 bytes in XMM0 to XMM3 without AVX or YMM0 and YMM1
with it, 128 bytes in YMM0 to YMM3, 256 bytes in ZMM0 to ZMM3 with AVX512F;
the native back end too, but for ZMM), which LLVM splits over them, and
memory beyond that and for GCC. On Win64 a named vector the function's
registers split travels whole (`ParamAbi::VectorRegister`) under either
identity, as Clang passes it: LLVM then passes one pointer for each XMM,
YMM or ZMM register's worth, which the native back end refuses by name; one
they hold whole is one pointer in both back ends; among the `...` it is one
pointer, as Clang's `va_arg` reads it, and a call whose caller would split
it is refused. `__int128` lanes stay in memory for both. A named
vector in a variadic function is on the stack for Clang, since LLVM's
`CC_X86_64_C` says `CCIfNotVarArg`, and in YMM for GCC, which bcc can't write,
so GCC's identity refuses it where another object could reach the function.
Under Clang's identity such a vector, or a record that would travel whole,
is memory for both back ends (the native back end used to take YMM0 for it),
in a stack slot aligned to the vector's size, 32 bytes, as LLVM places the
`<8 x i32>` Clang passes, even where a typedef or the record lowers the C
alignment. A
vector member of a structure classifies
as one unit (`f128` for 16 bytes, `f64` for 8, an integer for 1 to 4), as
Clang's `classify` treats a vector field; a one-lane `double` member puts
its record in memory for both compilers, and a one-lane `float` or `long
double` member for GCC (the layout flag `memory`). Microsoft x64 (`abi/win64.rs`),
as Clang passes GNU vectors: arguments by reference except a lone `float`
or `double` lane in its XMM register; results of up to 16 bytes in XMM0
(`i128`, which the LLVM back end types `<2 x i64>`) and of 32 bytes in XMM0
and XMM1; with AVX, of 32 bytes in YMM0 and of 64 in YMM0 and YMM1. WebAssembly
passes one-lane `float` and `double` vectors as
values and others by reference and `sret`, where wasi-sdk's Clang splits
them into lanes.

A function with a `target` attribute keeps the command line's convention,
although its code takes the attribute's features ("x86 `target` attributes"
below), unless the attribute turns AVX or AVX512F on, turns neither off, and
something other than this unit's calls can reach the function: then its
vectors travel as its own compiler passes them ("x86 intrinsics" below).
Where GCC or Clang would pass a vector otherwise (the attribute turns AVX off,
for 32 bytes or more, or AVX512F off, for 64; or an option bcc only warns
about), `check_foreign_vectors` refuses it for a function another object can
reach, and a call of one. `static` functions, whose callers are all bcc's,
stay as they are, unless the attribute turns AVX off under the command line's
AVX, where LLVM would give their vectors other registers. A direct call
whose vector travels in registers between functions of which only one has
AVX (32 bytes) or AVX512F (64 bytes) is refused, as Clang refuses it
(`check_call_features`, `docs/design/avx512.md`).

The native back end (`isel/calls.rs`) passes a `vector_register` argument
in the next YMM register, which it loads from the copy last before the call
(`vmovups`, any alignment) and the callee stores to a fresh copy aligned to
32 at its entry, and returns a `whole` result in YMM0, and a 64-byte one in
YMM0 and YMM1, loaded from the return area last before `ret` and stored to
the caller's right after the call. No virtual register holds the vector,
and a `vzeroupper` follows each store, as it follows a 32-byte named
instruction. It returns the `f128`/`i128`
pair in XMM0 and XMM1, and
passes a `byval` copy aligned above 16 bytes by realigning `%rsp` in the
prologue (`andq $-align, %rsp`) with a frame pointer, as a moving stack
does (`MFunction::outgoing_align`, `Frame::realign`), and again at each
such call, since a dynamic allocation may have moved `%rsp` since. Only the
native arms pass such a variadic argument correctly after a variable
length array: the LLVM back end misplaces it at `-O0` and `-O2`, as Clang
23's own builds do at `-O0`, `-O1` and `-O2`.

**Evidence.** `tests/integration/vector_types.rs` runs
`tests/fixtures/programs/vector_types.c` (every operator, conversion and
builtin) under both identities against the host GCC's and the bundled
Clang's builds, interpreted with and without the optimizer and built
through LLVM (`-O0`, `-O2`) and the native back end, and on wasm32 against
wasi-sdk's build; `vector_types_abi.c` links halves built by bcc's four
compiled arms and the claimed compiler in all 25 pairings per identity.
The GCC testsuite programs that use `vector_size` (c-torture execute,
`gcc.dg` and `gcc.dg/torture` run tests; 134 of 140 build and pass with
GCC 15.2 at `-O0`) pass 132 of those 134 with bcc's LLVM `-O0` and `-O2`
and native arms; the other two call `__builtin_assoc_barrier` and an
`__builtin_ia32_*` builtin. The interpreter passes 104: most of the rest
use inline assembly, which it does not run.

## `__builtin_call_with_static_chain` (2026-12-13)

`__builtin_call_with_static_chain (call, chain)`, which GCC and Clang both
have, makes the call its first operand writes with the pointer `chain` as
the static chain and has the call's type and value. Semantic analysis
(`builtins/static_chain.rs`) types it as the call and refuses other
operands in each compiler's words ("first argument to
'__builtin_call_with_static_chain' must be a call expression", "second
argument ... must be a pointer type"; Clang's "must be a non-member call
expression", "must be of pointer type", "must not be a builtin call"); GCC
takes the call in parentheses, which Clang refuses. Lowering evaluates the
chain, then the call, which it makes through the callee's address with the
chained signature (`nested.rs`'s `chained`), so the chain goes where a nested
function takes its own: `%r10` on x86-64, LLVM's `nest`. Each pending chain
is kept with the call expression it belongs to, which takes it when it is
lowered, so the builtins nest in any order (in an argument, the chain, the
callee, under `?:`, a comma or a statement expression), as in GCC and Clang.
The interpreter lets the callee of such a call take no chain and ignore it,
as compiled code does, and a call through a trampoline takes the
trampoline's chain instead of the explicit one, as GCC's trampolines
overwrite `%r10`. The WebAssembly back end refuses the call by name: a chain
is one more parameter there, which the callee's table entry need not have,
so `call_indirect` would trap (Clang: "WebAssembly hasn't implemented nest
arguments"). A call to a function using `__builtin_va_arg_pack`, or a
`musttail` one, is refused by name. GCC 13 and 14 pass no chain on a direct call to a
function that takes none, where Clang and bcc pass it; C cannot read it
there either way.

gcc.dg's `cwsc1` reads the chain through an uninitialized local register
variable (`register void *chain __asm__ ("%r10")`), which GCC reads from the
register and Clang and bcc do not: a local register variable is the register
only as an `asm` operand (GCC manual, "Local Register Variables"), so the
test still fails in bcc, as it does with Clang 23.

## GNU nested functions (2026-10-30)

Under GCC's identity a function defined in a block is a GNU nested function
(`lowering/nested.rs`), and `auto` declares one ahead of its definition.
Clang's, TCC's and MSVC's identities reject the definition when they parse
it, each with its compiler's message ("function definition is not allowed
here", "cannot use local functions", `cl`'s C2601 "local function
definitions are illegal"). Each nested function is an internal IR function
named as GCC names it (`name.0`) whose last fixed parameter is its static
chain: `Signature::chain` marks it, and the text form writes `chain` after
that parameter. The chain is the address of the chain record of the function
that defines it. A function with nested definitions builds its record on
entry, after its parameters:

- word 0 holds its own static chain (null at file scope);
- word 1 holds the address of its trampoline area (or null);
- each later word holds the address of one of its objects a nested function
  uses, a parameter where it arrived or was copied (structures passed in
  registers or in memory alike), any other object in its slot.

A use reaches an object any number of functions out by following word 0 of
each record. Definitions are lowered innermost first, so each record's
captures and trampolines are known, and the captured objects are marked
address-taken, before the function that owns them is lowered; each defining
function's captures and trampolines are linked lists of their own, so a unit
of many such functions builds its records in linear time.

A direct call passes the record as the chain, last among the fixed
arguments; a call through another type goes indirect with the chained
signature. GNU `noinline`, `noipa` (GCC's identity) and `always_inline` bind a nested
function as they bind any other: lowering copies them to its IR function,
whose calls bcc's inliner then keeps or expands, and LLVM's always-inliner
expands at every level, as GCC does with the calls it can inline (before
2026-12-07 they were dropped, and `--opt=bcc` expanded a `noinline` nested
function into its caller). At -O0 the native back end, the interpreter and
WebAssembly expand an `always_inline` nested function's calls too, as they
expand an ordinary internal one's (see [Inputs](#inputs)). One difference
remains: an
`always_inline` function that cannot be expanded, because it calls itself,
starts a variadic argument list or jumps to a label of its definer, keeps
its calls in bcc, as in LLVM, while GCC 13.3 refuses the program even at
-O0 (`inlining failed in call to 'always_inline'`, `can never be inlined
because it uses variable argument lists` or `non-local goto`). Taking a
nested function's address gives a trampoline in the
frame of the function that defines it, as GCC builds one, so it lives as long
as that frame even when a sibling returns it. A function inside the definer
uses the definer's trampoline area, which the definer fills on entry, once
per activation; the definer uses that one too, or, if nothing inside it takes
the address, a 32-byte, 16-aligned slot of its own made where it takes it.
`trampoline storage, func, chain` writes a trampoline and `adjust_trampoline
storage` is the pointer to call, which reads it. A nested function's address
is no address constant: a static initializer that takes it is the error
GCC's "initializer element is not constant" is.

| Back end | Chain | Trampoline |
|---|---|---|
| LLVM | `nest` parameter and argument (`r10` on x86-64) | `llvm.init.trampoline` and `llvm.adjust.trampoline`; LLVM marks the stack executable |
| Native | `r10`, taken first on entry and moved last before the `call` | `movabs $func, %r11; movabs $chain, %r10; jmp *%r11`, as GCC's; `.note.GNU-stack,"x"` |
| Interpreter | an ordinary argument | a table from the storage to the function and chain, which indirect calls, `qsort`/`bsearch` comparisons and exit handlers consult |
| WebAssembly | an ordinary argument | refused: WebAssembly cannot run code from memory |

An executable whose objects use trampolines links with `-z execstack`, which
LLD will not infer: the driver asks for it when it compiles such a source,
or when an input object's `.note.GNU-stack` is executable, as `ld.bfd` gives
GCC's executables an executable stack. On `x86_64-pc-windows-msvc`, whose
`__chkstk` clobbers `%r10` before the chain is read, lowering refuses nested
functions on every back end. On `x86_64-w64-windows-gnu` it refuses the
address of a nested function: Windows enforces DEP, and GCC's MinGW port
calls `__enable_execute_stack` for each trampoline, which bcc does not yet
do; direct calls need no trampoline and compile. An object archive (`.a`)
is not inspected for an executable `.note.GNU-stack`, so a trampoline in an
archive member needs `-Wl,-z,execstack`, which `ld.bfd` would add with a
warning; and the driver's `-z execstack` follows the user's linker options,
so it overrides a user's `-Wl,-z,noexecstack`, which GCC lets win.

A `goto` from a nested function to a `__label__` of a function around it
is GCC's non-local goto. The first nested function that jumps to a label of
a function gives that function a receiver, a 216-byte object its record
points to: the index of the label to resume at, then a `jmp_buf`. The
function calls the C library's `_setjmp` on the receiver just before each
call it makes (and each cleanup call) and, when that returns again, goes to
a dispatch block that switches on the index to the label; the jump stores
the label's index and calls `longjmp`. As with GCC's abnormal edge from
each call to the receiver, the function resumes with every value as it was
at the call, its objects in memory as the nested function left them, and
its stack position, so `alloca` storage and variable length arrays live at
the call stay; no cleanup runs, in the nested function or the definer, as
GCC runs none without `-fexceptions` (bcc runs none with it either: the jump
is a `longjmp`, not an unwind). A nested function that jumps out is
`noinline`: expanded into its caller, its writes would reach the label as
values the `longjmp` skips, which no edge shows. `_setjmp` is a
`returns_twice` call; LLVM's `llvm.eh.sjlj.setjmp`, which
`__builtin_setjmp` uses, would let x86-64 condition flags computed before
it live across its second return, which miscompiled
`gcc.c-torture/execute/nestfunc-5.c` at `-O2`. The jump is refused on
Windows targets, whose `longjmp` unwinds through structured exception
handling, and on WebAssembly, which cannot restore another function's
frame. The interpreter refuses a jump out of a `qsort` comparison
(`nestfunc-6.c`), as it refuses any `longjmp` out of one.

A nested function also uses the variably modified objects and types of
the functions around it. The record word of a captured VLA, or of an
object of GNU's records of variable size, holds the address its definer
stores when it allocates the object, since the object does not exist on
entry. A runtime bound a nested function needs and does not evaluate
itself is read from a record word too: semantic analysis retains the scope
each bound is written in (`RuntimeBound::scope`), which names the function
that evaluates it, or the function whose parameters write it; that function
stores the bound's value in its record word each time it evaluates it, so
a bound saved anew on each loop iteration is the current one. A nested
function whose own type is variably modified (`char (*f(void))[++n]`, or
one returning a record of the definer's of variable size) has its result's
and specifiers' bounds evaluated by its definer where the definition is, as
GCC evaluates them (`definition_bounds`), and read from the record inside
it. A result of variable size is returned in memory: the caller allocates
its run-time size and passes the address first, as GCC returns it, and the
callee copies its value there.

`&&label` in a nested function, for a `__label__` of a function around it,
is that label's address (2026-12-10), which the nested function may return
or store and the label's function may jump to with `goto *`. Semantic
analysis numbers such a label among the address-taken labels of the function
it belongs to, so that function's label table and the `indirect_br` of its
computed gotos list it even when the function itself never writes `&&`.
`block_addr` names a label of the function it is in, so that function
stores the `block_addr` of each such label in a word of its chain record on
entry, and the nested function reads it there through its static chain
(`FunctionLowerer::outer_label_address`); no back end needed a new form.
Nothing outside the function's code refers to the label, so there is no
object to keep with the code: a COMDAT copy of the function that the linker
discards (a Microsoft inline function on MinGW) leaves no reference behind,
and a function in a section of its own (`-ffunction-sections`, a `section`
attribute) is collected by `--gc-sections` with what it alone refers to. A
static table in the nested function (`static void *const t[] = { &&a, &&b
};`) and a difference of two such labels hold the `blockaddress(@f, labelN)`
relocations that static tables of the function itself hold, with the same
limits: such a table is an internal object outside the function's COMDAT or
section, as Clang's is. None of this depends on the target: it compiles
wherever nested functions do, MinGW and WebAssembly included, unlike the
non-local `goto`.

A `goto *` runs in the function it is written in and reaches that
function's labels only. GCC has no non-local computed goto: for a nested
function's `goto *p` with the address of its definer's label, GCC 13.3
emits a plain indirect jump that crashes at `-O0` and `-O2`, or stops with
an internal error (`goto *&&out;` at `-O0`). bcc compiles it as GCC does,
with undefined behaviour, and the interpreter stops with "computed goto to
an address that is not a label of the executing function". One difference
from GCC remains: the difference of a label of the nested function and a
label of its definer (`&&mine - &&outer`), which GCC accepts in a static
initializer and assembles as the distance between two functions, is not a
constant in bcc, whose `labeldiff` names one function.

The 11 GCC 13 survey tests that stopped at a nested function's use of a
variably modified object or type of its definer (`921017-1.c`,
`nested-func-9.c`, `nested-func-12.c` to `-17.c`, `nested-vla-1.c`,
`nested-vla-3.c`, `torture/pr8081.c`) pass on LLVM at `-O0` and `-O2`, on
the native back end and in the interpreter with and without bcc's
optimizer; `nested_variably_modified.c` prints what GCC 13 prints at
`-O0` and `-O2` on each. `gcc.dg/nested-vla-2.c`, whose `typeof` bound
GCC 13 evaluates wrongly (it aborts), passes as the test expects.

**Evidence.** Of the 44 GCC 15.2 survey tests that stopped at nested
functions, 29 pass on LLVM at `-O0` and `-O2` and on the native back end;
the rest need non-local gotos (9), variably modified types or captures (4)
or label addresses across functions (2). The 9 GCC 13 survey tests that
stopped at non-local gotos (`920428-2.c`, `920501-7.c`, `comp-goto-2.c`,
`nestfunc-5.c`, `nestfunc-6.c`, `pr24135.c`, `non-local-goto-1.c`,
`non-local-goto-2.c`, `pr85397-1.c`) pass on LLVM at `-O0` and `-O2` and on
the native back end, and all but `nestfunc-6.c` in the interpreter, with
and without bcc's optimizer; `nested_gotos.c` prints what GCC 13 prints at
`-O0` and `-O2` on every arm. The 2 that stopped at label addresses across
functions (`920415-1.c`, `920721-4.c`) pass in the interpreter with and
without bcc's optimizer, on LLVM at `-O0` and `-O2` and on the native back
end with and without it (2026-12-10); `nested_label_addresses.c` prints
what GCC 13 prints at `-O0` and `-O2` on every arm.

## GNU records with members of variable size (2026-11-02)

Under GCC's identity a block-scope structure or union may have a member of
variable size (`struct { int a; char b[n]; short c; }`), which GCC lays out
when the definition is reached (`variable_size` in `stor-layout.cc`).
Semantic analysis completes such a record with a `VariableRecord` instead
of a constant `Layout`: a structure is a run of segments, the first at
offset 0 and each later one at a base computed at run time from an earlier
one. A member of variable size starts a segment of its own, its base the
cursor rounded up to the member's alignment (at run time only when the
earlier base is not known to be aligned that far), and the next segment
starts at its end. That end is known to be aligned only as far as both
the member's start and its size are: an array's size is a multiple of its
element's, a record's of its own alignment, but `aligned` or `_Alignas` on
the member does not round its size, so after `char a[n]
__attribute__((aligned(32)))` a `long` is aligned to 8 at run time, as
GCC's `place_field` rounds a variable offset up to the field's alignment.
A member of constant size that needs more alignment than its segment's
base is known to have starts a segment rounded up at run time; any other
member is at a constant offset in its segment. A zero-width bit-field
keeps its declared type's alignment (a typedef's included) and its own
`aligned` there, even in a packed record or under `#pragma pack`. A
bit-field after a member of variable size takes the next bits, whatever
unit they straddle, since GCC checks the straddle only at a constant
offset (`struct { char a[n]; int b : 3; int c : 7; char d; }` puts `d` at
`n + 2`), but its own `aligned`, capped by `#pragma pack` and not by
packing, still rounds its start up (at run time when the segment's base
is not known to be aligned that far), named or not: `struct { char a[n];
int b : 3 __attribute__((aligned(8))); char c; }` puts `c` at 9 for one
element. A named one aligns the record to its declared type and its
`aligned`, capped by `#pragma pack`, which wins over packing. A union's
members all start at 0, and a bit-field in one occupies its width in
whole bytes, as at a constant offset. GCC 13's offsets, sizes,
alignments and bit placement agree on the probes for every rule above
(packed and `aligned` records, nested records, zero-width bit-fields and
unions included). A generated matrix of 1,792 records (sixteen leading
members of variable size, `aligned`, packed and nested ones among them,
times fourteen kinds of following members, including bit-fields, a second
member of variable size and nested records, in plain, packed,
`#pragma pack(1)`, `(2)` and `(4)`, `aligned(64)` and `ms_struct`
structures and in unions) prints what GCC 13.3 and GCC 14.2 print on every
back end; the `ms_struct` ones are refused by name. A second family of
2,295 records puts bit-fields with explicit alignment after fifteen kinds
of member of variable size (seventeen tails: `aligned` on named, unnamed,
packed and 64-bit bit-fields, on the declared type through a typedef that
raises or lowers it, zero-width ones, and runs of several) in plain,
packed, `#pragma pack(1)`, `(2)` and `(4)`, packed under `#pragma pack(4)`,
`aligned` and packed-`aligned` structures and in unions, and prints what
both GCCs print too. Not modeled at any offset: GCC gives a bit-field
whose width is that of an integer mode the mode's alignment when the
cursor is known to have it, which shows only when a typedef lowers the
declared type's alignment (with `typedef long L2
__attribute__((aligned(2)))`, `struct { L2 b : 32; }` is aligned to 4 by
GCC and to 2 by bcc).

The size formula DAG (`facts/sizes.rs`) gains `Sum`, `AlignUp` and `Max`
nodes; each segment's base and each such record's size are formulas over
its members' sizes, and arrays of the record multiply them as for a VLA.
Formulas are built on demand with an explicit stack, since a record may be
interned before the member types it needs. The bounds in a record's member
list are evaluated by the declaration or type name that defines it, once
for all its declarators, as GCC does, before the bounds of any declarator
around the record and in the order they are written (`sizeof (struct { char
a[f ()]; }[g ()])` calls `f` first): a type name where its expression is
evaluated (a compound literal or cast in a `sizeof` operand too, and a
`sizeof` of the record's type), and a parameter's type on entry to its
function, with the parameter, rather than by the function definition's
definer (GCC 15; GCC 13 stops with an internal error for a nested
function's, PR c/106465). A type name in a member's type is part of the
record's layout where that type has variable size (`struct { typeof
(char[f ()]) a; }`), as GCC has it; `typeof (char (*)[f ()])` there is not.
Where no evaluation reaches the record's definition, in the operand of a
constant `sizeof`, of `_Alignof`, of a `typeof` that is not variably modified,
in `offsetof`'s type name, or in a prototype's parameter, GCC still lays it
out, as a statement before the statement or declaration it is written in
(`finish_struct` adds a `DECL_EXPR`), and so does bcc (`RecordLayouts`):
`sizeof (struct { char a[f ()]; } *)` calls `f`, `(g (), offsetof (struct {
char a[f ()]; char b; }, b))` calls `f` before `g`, and `void g (struct {
char a[f ()]; } (*)[h ()]);` calls `f` but not `h`. The same holds in an
operand code generation omits, a constant `&&`'s or `||`'s other operand,
either arm of a constant `?:`, an arm `__builtin_choose_expr` does not
select or an unselected `_Generic` association, where even a cast's, a
compound literal's or a variably modified `sizeof`'s record is laid out
before the statement, since that evaluation never runs
(`variable_record_omitted_operands.c`); a tag such an operand defines has
its size for the rest of its scope (`variable_record_late_layouts.c`). A
record is laid out once, for the innermost statement around it: one in a
statement expression waits for that statement, and nothing in a statement
expression inside `sizeof` is laid out for the statement around the
`sizeof`, as in GCC. Code that is never reached (`if (0)`, after `return`)
lays nothing out, as in GCC. Where bcc cannot run the bounds when and as
often as GCC does, it refuses the record by name ("a structure or union with
a member of variable size defined ... ", `LayoutRefusal`) rather than
approximate: in a `for` statement's clauses, which GCC lays out after the
initializer; in a `case` label, which GCC lays out where only a fall through
from the case before reaches; in a declaration of several declarators, which
GCC lays out between them; where a bound reads a prototype's parameter or an
object declared earlier in the same statement, which has no value before it;
where a bound runs a statement expression; where a bound in an omitted
operand evaluates a type of variable size; and where a size is read that
nothing laid out, as after a label that follows a `return` (GCC reads an
indeterminate size). `tests/integration/record_layout_sweep.rs` runs 1,135
generated programs (16 contexts, 15 operand forms, 5 kinds of bound) on the
interpreter and in native code: none stops the compiler, 741 print what GCC
13.3 prints, 251 are refused by name, 20 are rejected as GCC rejects them,
and 123 show the differences below. Known differences: the bounds of one
declarator's dimensions are evaluated outermost first, where GCC evaluates
the innermost first (`sizeof (struct { char a[f (1)]; }[f (2)][f (3)])`
calls 1, 2, 3 in bcc and 1, 3, 2 in GCC; C leaves the order unspecified), and
the moved layouts run in the order their bounds are written, where GCC lays
out a nested record before the one around it (`offsetof (struct { char a[f
(1)]; struct { char y[f (2)]; } s; }, s.y)` calls 1, 2 in bcc and 2, 1 in
GCC). GCC lays out a record in operands bcc never lays out: an unselected
`_Generic` association (`_Generic (0, int: 1, default: sizeof (struct {
char a[f ()]; }))` calls `f` once in GCC), a `__builtin_constant_p` operand,
a `_Static_assert`, a `__builtin_types_compatible_p` operand, and a cast or
compound literal in an `if` or `switch` condition bcc folds (`if ((struct {
char a[f ()]; } *)0 != 0)`); bcc also rejects `offsetof` of such a record in
a `case` label as no integer constant expression, which GCC accepts. And a
record defined in an expression that is evaluated (here, a `sizeof` of
variable size, a cast or a compound literal) is laid out where that
evaluation happens, where GCC 13 lays every record an expression defines out
once before the statement, at `-O0` and `-O2` alike: `while ((puts ("test"),
i++ < 2 && sizeof (struct { char a[f ()]; })))` calls `f` once before the
loop in GCC and at each test that reaches it in bcc, the same holds for a
`do` condition and a `for` step, and `(g (), sizeof (struct { char a[f ()];
}))` or `_Generic (0, int: (g (), sizeof (struct { char a[f ()]; })))` calls
`f` before `g` in GCC and after it in bcc; a dimension outside the member
list (`[h ()]` in `sizeof (struct {...}[h ()])`) stays where it is in both.
Matching GCC means taking the member bounds out of every evaluated `sizeof`
and `typeof` of variable size and laying them out before the statement.

Lowering follows the formulas: an automatic object of such a type is a
dynamic allocation released like a VLA's, a member's address adds its
segment's base (`segment_address`), a copy copies the run-time size, and
`sizeof`, pointer arithmetic and strides use the record's formula. A
run-time `offsetof` (a non-constant index, a member after one of variable
size, or an element of variable size) evaluates its indices in order and
sums the bases, offsets and products. Such a record passed by value travels
by invisible reference, as GCC passes it: the caller copies it to the
stack and passes the copy's address, which `va_arg` of its type reads too.
A statement expression whose value has variable size snapshots it above
the block's arrays, which then stay until an enclosing scope or the
function releases them, since the snapshot is newer than they are.
A function result of such a type is returned in memory (see "GNU nested
functions", the only functions that can have one). Refused by name: a
volatile copy, an
`asm` operand of it, and, on the Windows targets, whose Microsoft record
layout has no run-time form here, the record itself.

**Evidence.** The 14 GCC 13 survey tests that stopped at these records
pass on LLVM at `-O0` and `-O2`, on the native back end and in the
interpreter with and without bcc's optimizer;
`tests/fixtures/programs/variable_records.c` prints what GCC 13 prints at
`-O0` and `-O2` on each of them (`variable_records.rs`).

## GNU complex integer types (2026-10-30)

A complex integer value is a `Repr::Complex` pair whose component is the IR
integer type of its real type (`i8` to `i64`). `lowering/complex.rs`
converts part by part through `part_from` (an integer part extends or
wraps, a floating part truncates with `fptosi`/`fptoui`), and
`complex_integer_binary` lowers `+`, `-` and `*` to wrapping `iadd`,
`isub` and `imul` of the parts, `==` and `!=` to two `icmp`s, and `/`
to `sdiv` or `udiv` by the identity's formula: Clang's
`(ac + bd) / (cc + dd)`, or GCC's (`gcc_integer_quotient`), which selects
between its two ratios with `select` and divides an unused ratio by 1, so
only a zero divisor traps. Unary `-` and `~` (the conjugate) negate parts
with `isub` from zero; a condition is `or` of two `icmp ne`. Folded
constants and static initializers write the exact parts from the floating
carrier, wrapped to the part's width.

ABI: a complex integer's layout is `AggregateFlags::COMPLEX` with two
integer leaves (the verifier accepts integer leaves as well as floating
ones), which the System V classification passes as GCC and Clang pass a
structure of the two parts: `_Complex char`, `short` and `int` in one
register, `_Complex long` in two or on the stack whole. The Microsoft x64
and WebAssembly conventions classify the same layout; only calls within
one wasm32 module were run.

**Evidence.** `complex_integers.c` prints what GCC 15 and Clang 23 print
under each identity on all six arms (`identity_programs.rs`), and what
wasi-sdk's Clang prints on wasm32 (`complex_integers.rs`);
`complex_integers_abi.c` passes in all 16 caller/callee pairings of GCC,
Clang and bcc's LLVM and native back ends, and interpreted.

## GCC library and scalar builtins (2026-10-30)

The library aliases added after the GCC testsuite survey (see
`language-standards.md`) lower as calls of their C library function, with
the external signature the interpreter checks. The interpreter's host now
implements `mempcpy`, `stpncpy`, `bcopy`, `bzero`, `bcmp`, `index`,
`rindex`, `strcasecmp`, `strncasecmp`, `labs`, `llabs` and `aligned_alloc`
(a heap object at the requested power-of-two alignment); the WASI runtime's
`string.c` adds `stpcpy`, `stpncpy`, `mempcpy`, `bcopy`, `bzero`, `bcmp`,
`index` and `rindex`, weak (with `strcasecmp` and `strncasecmp`), since a
program may define those identifiers itself (`int index;`). The aliases
`__builtin_bcopy`, `__builtin_bzero` and `__builtin_mempcpy` do not call
them: they lower to the IR's `copy` (overlapping for `bcopy`) and `fill`,
LLVM's `llvm.memmove`, `llvm.memset` and `llvm.memcpy`, as Clang lowers them
on every target, so the Microsoft C runtime, which lacks the three, needs
no such symbol (`BuiltinOperation::Memory`).

The scalar builtins lower in `lowering/builtins.rs` to existing IR:
`__builtin_addc`/`__builtin_subc` add or subtract twice and `or` the two
unsigned carries (`ult`/`ugt` against the previous partial result);
`__builtin_alloca_with_align` is a `dyn_alloca` with the operand's
alignment; `__builtin___clear_cache` and `__builtin_assoc_barrier` emit
nothing beyond their operands; `__builtin_creal`, `__builtin_cimag` and
`__builtin_conj` take or negate a component of the complex pair; and
`__builtin_bswap128` swaps each 64-bit half and exchanges them, so no back
end needs an `i128` `bswap`. `FloatOperation::Fabs` clears the sign byte
through the same stored-object path as `copysign`, for every real format
(`f16`, `f32`, `f64`, x87 and binary128).

A call of an unregistered `__builtin_` name, whose result type semantic
analysis could not analyze, is refused as
`LoweringErrorKind::UnsupportedBuiltin`, naming the builtin when
`crate::builtins::unimplemented` lists it as one GCC has.

**Evidence.** `tests/fixtures/programs/gnu_builtins.c` runs under both
identities against the host GCC's and the bundled Clang's builds,
interpreted with and without the optimizer and built through LLVM (`-O0`,
`-O2`) and the native back end (`identity_programs.rs`). The library and
scalar parts also print GCC's output on wasm32 (`--target=wasm32-wasip1`,
`-O0` and `-O2`, run with `scripts/wasm/run.mjs`), apart from `unsigned
long` being 32 bits there; `_Float16`, `__bf16` and `__float128` do not
exist on wasm32.

## Debug information (2026-11-06)

`-g` writes DWARF through the LLVM back end. Each defined function has a
`DISubprogram` and each instruction with a source position a `DILocation`, so
`addr2line` and a debugger's `bt` and `break file:line` work at every
optimization level. At `-g` and above the variables, types and block scopes are
described too, so at `-O0` a debugger reads `info locals`, `print s.member` and
`ptype` as with GCC and Clang.

**Options.** `src/cli/arguments.rs` reads the options in order, as measured
against GCC 14.2 and Clang 23: `-g0` turns debug information off; `-gN` sets the
level; `-g`, `-ggdb` and `-gdwarf[-N]` turn it on at level 2 and keep a level
already asked for; `-gtoggle` (GCC) flips the result last. So `-gdwarf-4 -g0`
writes none and `-g0 -gdwarf-4` writes DWARF 4. Options that only shape the
output (`-gsplit-dwarf`, `-gz`, `-gstrict-dwarf`, `-grecord-gcc-switches`,
`-gcodeview`) do not ask for debug information alone, in GCC or Clang, and bcc
ignores them. The default is DWARF 5, as in both. `-g3` writes what `-g2` does:
no `.debug_macro`.

**The tables.** `src/ir/debug_info.rs` holds the unit, files, scopes (one
subprogram per function) and interned locations on the module. A body maps an
instruction to a location in a side table that stays empty without `-g`, so the
instruction record does not grow and a compilation without it pays nothing but
a few empty tables. The configuration leaves `debug_info` unset when the back
end would not use it, so lowering records nothing for the native back end on
Windows, the WebAssembly back end or the interpreter. The explorer is the exception: it asks
for the `-g1` tables with physical lines (`DebugOptions::physical`), so that
every view links to the source line by line, and has the native back end follow
each machine instruction to the IR instruction it was selected for
(`native::emit_assembly_listing`). Neither changes a line of the code.

**Locals in memory.** GCC and Clang keep every named local in memory at `-O0`,
which is what lets a debugger read and set one at any line. bcc keeps a scalar
local whose address is not taken in SSA values, whose location changes from one
instruction to the next and ends at its last use. `-g` must not change the
code, so moving the locals only under `-g` is no answer. The hidden option
`--stack-locals` therefore moves them whether or not `-g` is given, when no
optimizer runs (`CodeGeneration::stack_locals_apply`), and running under the GCC,
Clang, `cl` or TCC personality implies it, so their `-O0` code has the same shape
as those compilers', a little slower than before, and `-O1` and above are
unchanged. Lowering then records the scope of each variable's stack slot
(`ir::SlotScope`, a side table of the body that inlining and the ABI rewrite
keep), and the native back end shares a slot between two variables only if
their scopes are disjoint, as those of sibling blocks are and as GCC does at
`-O0`: a variable's entry places it in its slot wherever it is in scope, so
two variables of one scope at one offset showed the later one's value for
both. Variables of nested blocks keep a slot each, as do a variable of an
inlined copy and one of the function around it (the block that holds the
call is not recorded), and a temporary shares only with temporaries. Without
the option slots are shared by use alone, and a variable kept in memory there
(an array, a structure) can read as its slot's next tenant after its last
use. A
register variable (`register int r asm("r12")`) stays out of memory. bcc's own
command line does not set it, so its goldens and `--emit=ir` keep their SSA form,
and there a local without its address taken is described without a place.

**Variables and types.** `Unit::debug_type` reduces semantic analysis's types to
the IR's own table (`DebugTypeData`), so the IR does not depend on semantic
analysis: base types, pointers, qualifiers including `_Atomic`, arrays, GNU
vectors, structures and unions with member offsets and bit-fields, enumerations,
function types and typedefs. A type enters the table when something names it, so
an unused one takes no space, as with GCC's and Clang's defaults. A retained type
has seen through its typedefs, so `Unit::note_typedef_use` reads which typedef a
declaration's specifiers name and describes the binding's type with that typedef
in place, under the declarator's pointers and arrays. The parser is unchanged.
Enumerators are the one thing semantic analysis keeps only for this
(`SemanticTranslationUnit::enumerators`), and only with `-g`, since their bindings
do not name their tag.

`describe_local` makes a `Variable` for each automatic object and parameter, and
`describe_global` a `GlobalVariable` for each global and static local. A body
records where it keeps a variable in a side table (`DeclaredVariable`), not an
instruction, which would count against the inliner's budget and so change the
code. Passes keep the table: a slot or value that does not survive drops the
place and the description stays, so a debugger says `<optimized out>`, and an
inlined copy gets its callee's variable with the call as `at`. A compound
statement that declares names has a `DILexicalBlock`, and so does a `for` with a
declaration; a function's outermost block shares its scope with the parameters,
as C99 §6.2.1p4 says.

**Locations in lowering.** `FunctionLowerer::track_line` already kept the
current statement's physical line for the WebAssembly source map; it also keeps
the debug location. `SourceVector` holds the logical file and line `#line` and
`#include` give the token, and `Context::file_vector` the outermost invocation
inside a macro expansion, which is what GCC and Clang report. A task with no
syntax keeps the location before it. The implicit return is the closing brace.
Entry code before the first statement has no location, so it is reported at the
function's scope line, the line of its `{`, as Clang and GCC do.

**The passes.** A draft keeps a location for each instruction and terminator;
lowering it writes them back. The rules follow LLVM's "how to update debug
info":

- An instruction a pass adds takes the location of the code it goes before: a
  select formed at a branch takes the branch's.
- An instruction moved to another block loses its location (`licm`, and the
  arms `simplify-cfg` speculates): it now runs where its line would not, and a
  debugger would step to that line on a path that never reaches it.
- Inlining gives a copy its callee location with the call's as `at`
  (`DebugInfo::inlined`). The module's tables are out of reach while passes
  borrow the module, so `inline.rs` hands out provisional ids that
  `Draft::lower` turns into interned ones. An inlined frame comes out as
  `DW_TAG_inlined_subroutine`, which `addr2line -i` walks, from the LLVM
  back end and the native one alike.
- ABI lowering copies each instruction's location to what it expands to.

**LLVM.** `DebugEmitter` builds the unit (`DW_AT_producer` is `bcc-rust` and its
version, whatever personality's options it read; `DW_AT_language` is C89, C99 or
C11, the codes GCC 14.2 and Clang 23 write for the standards), a `DIFile` per
file, a `DISubprogram` per scope, and every `DILocation`. A location whose file
is not its scope's file goes through a `DILexicalBlockFile`, since a
`DILocation` has no file of its own. A phi takes its block's first location, so
its copies are not line 0 between statements. LLVM requires a location on a
call between two functions with subprograms, so a call without one gets line 0.
`-g1` uses LLVM's line-tables-only emission kind, as Clang's does, so a function
without inlined calls has no `DW_TAG_subprogram` of its own, where GCC's `-g1`
keeps one; `addr2line -f` then reads its name from the symbol table.

`-g` does not change the machine code: only the back end reads locations, and
LLVM's passes and code generator ignore debug metadata. A test compares
`objdump -d` with and without `-g` at each optimization level. CFI is another
matter: a function without `uwtable` gets `.debug_frame` from `-g`, which is not
code.

**Windows.** Debug information on an MSVC target is CodeView, Clang's default
there, through LLVM's own writer behind the `CodeView` module flag; `-gdwarf-N`
selects DWARF instead. MinGW gets DWARF, as with Clang and GCC. `/Zi`, `/Z7` and
`/ZI` all put CodeView in the object, as clang-cl does, and a link passes `-g`
to the bundled clang, which asks `lld-link` for `-debug`. This has been checked
by the object's sections (`.debug$S`, `.debug_info`) from Linux and not run on
Windows.

**Native back end.** On ELF `--backend=native` writes DWARF 5 itself
(`src/backend/native/debug_info.rs`, designed in
[docs/design/native-backend.md](docs/design/native-backend.md)), into the
listing `-S` prints and into its direct objects alike: a `.loc` row before each
instruction whose position changes, with the prologue at the scope line, unless
the prologue is empty, and `prologue_end` and `is_stmt` where LLVM puts them; a
compile unit, a subprogram per described function with `DW_OP_call_frame_cfa`
as its frame base, lexical blocks bounded by the runs of their code, the types,
the globals at `DW_OP_addr`, and the variables in stack slots at `DW_OP_fbreg`.
A call expanded into its caller, by the -O0 walk for `always_inline` or by
bcc's inliner, is a `DW_TAG_inlined_subroutine` in the scope of the call, with
`DW_AT_call_file`, `DW_AT_call_line` and `DW_AT_call_column`, the ranges of the
code copied for it, and the copy's own parameters, locals, blocks and inlined
calls; it names the function's abstract instance (`DW_AT_inline`), which the
function's own code names too if the listing has it, as LLVM writes them.
The abstract instance has the symbol's name where an assembler label gives
another, and the static locals, a block's in a `DW_TAG_lexical_block` that
each block with code names by `DW_AT_abstract_origin`, in a copy and in the
function's own code, which is how a debugger finds them from either.
`llvm-symbolizer --inlines` reports the same frames and call lines from both
back ends, and at -O0 each copy's variables are at their slots (before
2026-12-10 an inlined copy's rows had the callee's lines but no frame and no
variables, with `--opt=bcc` as well).
Since it describes variables, `--stack-locals` and the personalities keep the
`-O0` locals in memory with it too. The direct object's `.debug_line` matches
what the bundled clang assembles from the same listing byte for byte. Its line
tables agree with the LLVM back end's on the probes compared, except that a
`do` or `while` whose branch falls through has no instruction and so no row,
as with GCC. What it does not write, compared with the LLVM back end:

- Two calls of one function expanded at one line and column (a macro's
  expansion reports its outermost invocation) share a location, so they are
  one `DW_TAG_inlined_subroutine` with both ranges, where LLVM keeps two.
- An unreferenced internal function that bcc's inliner expanded everywhere
  still has its code and a subprogram, where LLVM deletes it, unless it is
  `always_inline`.
- A variable in a register, or one in a slot aligned beyond 16 bytes, has no
  location, so at `-O1` and above most locals are optimized out, where LLVM's
  passes follow some of them.
- A variable kept at an address in a value (a variable-length array, or a
  parameter its caller copied) has no location.
- No `.debug_aranges`, `.debug_str` (strings are inline, `DW_FORM_string`),
  MD5 checksums, `DW_AT_call_*` call sites, or location lists.
- Only DWARF 5: `-gdwarf-2` to `-gdwarf-4` are ignored with a warning. A header
  whose name is the main file's is attributed to it, since the assembler tells
  the two apart only by their checksums.
- Nothing for Windows targets, which warn that they ignore `-g`: no CodeView,
  and no DWARF in COFF.

**Other back ends.** The WebAssembly back end warns that it writes no debug
information and ignores `-g`. The interpreter ignores it silently, as it
writes no output a debugger could read. Assembly inputs get `-g` when clang
assembles them, as GCC and Clang pass it on.

**Compared with GCC 14.2 and Clang 23.** On the programs in
`tests/integration/debug_info.rs` the file and line of each row at `-O2` match
Clang's, the inlined subroutines too. What differs:

- At `-O1` and above bcc's own passes promote locals to SSA values and do not
  say where they went, so `info locals` shows most as `<optimized out>`, where
  GCC and Clang track them through the optimizer. A local that stays in a slot
  through bcc's passes is followed through LLVM's.
- bcc's own command line (no personality) keeps scalar locals in SSA values at
  `-O0` too, unless `--stack-locals` is given, so its lines that only initialize
  a local have no row and its reloads appear as line 0.
- A variable-length array's bound is not described: `print vla` shows its address
  and `sizeof vla` is unavailable. Clang and GCC describe the bound.
- A typedef of a typedef names its final type, and so does a member of a record:
  `whatis` shows `int` for a `my_t` member. Both compilers keep the typedef.
- A tag's line is its first member's, since nothing retains the tag's own.
- A base type uses bcc's spelling (`unsigned long`, Clang's), where GCC writes
  `long unsigned int`.
- GCC and Clang give `}` a row where several returns share one, so `next` stops
  there in a recursive `return n * f(n - 1);`; bcc returns from the statement.
- A location is the position of the first token of its expression, where GCC and
  Clang use the operator of a binary expression. This changes columns, and the
  line of a binary expression written over several lines. As in
  `Context::file_vector`, a macro invoked within another macro's argument
  reports the outermost invocation.
- GCC gives a closing brace a row after a `return`; bcc and Clang do not.
- `-g3` writes no macros, `-gsplit-dwarf` writes no `.dwo`, `-gz` compresses
  nothing and `-fdebug-prefix-map=` maps nothing.
- A compiled `.i` names the `.i` in `DW_AT_name`, where GCC names the file of
  its first line marker.

## UndefinedBehaviorSanitizer (2026-11-07)

`-fsanitize=undefined` (`target/sanitizers.rs` for the options,
`lowering/sanitizer.rs` and `sanitizer/` for the checks) is written by lowering,
as Clang's front end writes it, rather than by an LLVM pass: every check is
ordinary IR, so the optimizer, the LLVM back end, the native back end and the
interpreter all run the same checks, and nothing depends on a back end noticing
an option. A check is a condition that the operation would be undefined, a
`brif` on it, and on the failing edge either `trap; unreachable`
(`-fsanitize-trap`) or a call of the run-time library's
`__ubsan_handle_<check>` (or `_abort`) with a pointer to the check's static
data and the operands, after which the block jumps back (the default, recovery)
or ends in `unreachable`. The operation itself is computed so that its
undefined case stays defined in the IR: a checked signed `+`, `-`, `*` and
`++`/`--` has no `nsw`, and a checked pointer offset no `nsw` on its scaling;
the overflow condition is the one `-ftrapv` uses (`overflow_condition`).
`check_undefined` writes one check; `check_together` combines the conditions
one report covers (a shift's count and base, a pointer's `null`, `alignment`
and Clang's `object-size`) into one branch when the options treat them alike,
as both compilers do.

The static data are internal writable globals (`.ubsan.data`), since the
library marks a location it has reported: a `SourceLocation` (a relocation to
the file name, line, column), then the check's fields, in the layout of
compiler-rt's `ubsan_handlers.h`, which GCC's `libubsan` shares. Type
descriptors (`.ubsan.type`) are shared constants: kind, information (an
integer's `log2(bits) << 1 | signed`, a floating type's bits) and the quoted
name. An operand is passed as a `ValueHandle`: its bits zero-extended to `i64`
when it has at most 64, else the address of a stack copy (`value_handle`).

**Following the compiler.** The checks, their operands and their places follow
the compiler bcc answers as (`gcc_reports`), measured against GCC 13.3 and Clang
23.1 on the corpus in `docs/design/driver-modes.md`, "UndefinedBehaviorSanitizer":

- Locations (`sanitizer/sites.rs`). Clang's are `Expr::getExprLoc`. GCC's
  depend on where it instruments: front-end checks (shifts, division, bounds,
  conversions, variable length array bounds) at the operator; the others after
  gimplification, at the statement an operation's value belongs to when it is
  computed straight into a register, a call's argument, or a name, and at the
  operator otherwise. Lowering records those statements (`note_statement_site`)
  as it schedules an assignment, an initializer or a call, before the operand is
  lowered.
- Type names (`data.rs`): Clang's diagnostic spelling; GCC's three
  `ubsan_print_style`s.
- Which accesses are checked (`sanitizer/memory.rs`). An address that lowering
  placed (a stack slot, a global, a dynamic allocation, or a known offset from
  one) is known not to be null, and as aligned as its offsets keep it
  (`FunctionSanitizer::known`, kept by `note_storage` as `inst` emits); others
  are checked against the alignment of the access's C type, or of its member,
  whatever lowering knows of the pointer's provenance (a `(int *)(buf + 1)`
  load is `align 1` in the IR but still a misaligned `int` access). Clang checks
  converted lvalues, assignment targets and member access bases; GCC every load
  and store, and one through a member of a record a pointer points to as a
  member access with the record's type (`FunctionSanitizer::members`).
- `object-size` asks `object_size dynamic ptr, 0` (see "Object sizes"), which
  `resolve_object_sizes` answers at every level before ABI lowering; Clang
  asks only when optimizing and GCC at `-O0` only of placed objects, as each
  compiler's own answers are available only then.

**Back ends.** The LLVM and native back ends compile the checks and link the
library through `Hardening::link_flags`: the bundled clang's `-fsanitize=`
driver flag for Clang's library, or `-lubsan` (as GCC links it, not as needed)
for GCC's. The interpreter has no library: it refuses a module whose checks
report through it, before running anything, and runs trapping checks. The
WebAssembly, musl and Windows targets are refused by the personalities, as for
the other sanitizers.

**Not checked.** Clang's `function` (it needs a type hash before each
function), `local-bounds`, `implicit-conversion` and the other checks outside
`undefined`; a `_BitInt` of a non-standard width, a GNU complex integer, a
vector, a 16-bit floating type, and a floating conversion to a 128-bit integer.

## Stack protector (2026-12-12, revised 2026-12-13)

`-fstack-protector`, `-fstack-protector-strong`, `-fstack-protector-all`
and GCC's `-fstack-protector-explicit` (`Hardening::stack_protector`, Linux
targets only, as the command line reads them; `-fno-stack-protector` turns
them off) guard a function's frame with a copy of the C library's canary,
which glibc and musl keep at `%fs:40` in the thread's control block,
checked before each return; a changed copy calls `__stack_chk_fail`, which
does not return (GCC manual, "Instrumentation Options").

**Which functions** (`ir::stack_protection`), as GCC's `expand_used_vars`
picks them, on both back ends alike:

- `-fstack-protector-all`: every function;
- `-fstack-protector-strong`: one with GCC's `stack_protect`, a dynamic
  allocation (`alloca`, a variable length array), or a local that holds an
  array or whose address the program takes;
- `-fstack-protector`: one with `stack_protect`, a dynamic allocation, or a
  character array of 8 bytes or more (`--param ssp-buffer-size`), also
  inside a structure or union;
- `-fstack-protector-explicit`: one with `stack_protect`;
- never one with `no_stack_protector`, and, bcc's own rule, never a
  handler, a naked function or one that preserves every register (GCC and
  Clang guard a handler under `-all`).

Lowering gives each stack slot of a declared local GCC's classification of
its type (`lowering/stack_protection.rs`, after GCC's
`stack_protect_classify_type`): a large or small character array (of
`char`, `signed char`, `unsigned char`), any array, a structure or union,
each through a record's members but not an array's elements, and whether
its address is taken; the IR text writes it as `, guard N` after the
slot's alignment (`ir::SlotGuard`). Lowering's own temporaries and slots
the optimizer makes have none. Over a generated set of 29 functions at the
four levels, the native and LLVM back ends guard exactly the functions GCC
13 and GCC 14 guard (116 of 116; Clang 18 differs on a union holding a
character array and does not know `stack_protect`). Under the Clang
identity `stack_protect` is an unknown attribute, with Clang's warning.

**Frame order.** A guarded frame puts, from the guard down, the character
arrays (under `-fstack-protector`, those of 8 bytes or more), then under
the other levels the other objects holding an array (GCC's
`stack_protect_decl_phase`), then other objects whose address is taken,
then the rest; spill slots and outgoing arguments stay below. The object
nearest the guard ends where the guard begins, so a write one past it
reaches the guard. `char buffer[8]; long scalar;` puts `buffer` right below
the guard and `scalar` below it in either declaration order, as GCC and
Clang do.

- *LLVM.* A guarded function is `sspreq`, and LLVM places the guard and the
  checks. LLVM's stack protector places the allocas it reads as arrays right
  below its guard and reads every byte array as a character array, so in a
  guarded function a slot below the arrays' rank is a packed structure of
  `i64` and `i8` members of the same size (up to 512 bytes; a larger one
  stays bytes and may be placed among the arrays).
- *Native.* The guard is an 8-byte slot right below the callee-saved
  pushes, the slots below it by rank (`frame.rs`; slots share an offset
  only within one rank). The frame keeps 16-byte alignment and leaves the
  red zone, since the check may call. The prologue copies the canary
  through `%r11` (no argument is passed in it, psABI §3.2.3); each
  epilogue, before the frame is released, compares it with `xorq %fs:40,
  %r11` and calls `__stack_chk_fail@PLT` when they differ.
  `-fcf-protection` and `-fstack-clash-protection` are refused by name
  here, since this back end writes no `endbr64`, no shadow-stack note and
  no page probes; the LLVM back end implements them.
- *Interpreter.* An overflow is undefined behaviour it stops by itself.
- *Other targets* (a known gap): bcc guards frames on its Linux targets
  only. bcc's own command line refuses every `-fstack-protector*` option,
  `-fstack-clash-protection` and `-fcf-protection` for the Windows and
  WebAssembly targets by name, with the target and the back end, when it
  writes code (`Cli::report_unprotected_code`). On Windows the GCC and
  Clang personalities still ignore them with a warning that says the
  program is not protected ("'-fstack-protector-strong' is ignored: bcc
  emits stack protectors only on Linux; the program is NOT protected"),
  since build systems pass them by default, and GCC's identity ignores
  `stack_protect` with its attribute-ignored warning. MinGW's GCC 14
  guards frames through libssp's `__stack_chk_guard`, and Clang 23 for
  both Windows targets accepts `-fstack-protector*` (`__security_cookie`
  on windows-msvc, `__stack_chk_guard` on MinGW) and `-fcf-protection`, and
  warns that `-fstack-clash-protection` is unused, since Windows code
  probes large frames through `__chkstk` anyway; bcc implements none of
  these schemes.

GCC's `ssp-1`, `ssp-2` and `stackprotectexplicit1` pass on both back ends.
A write one past a local `char` array ends with `SIGABRT` from
`__stack_chk_fail` at each level that guards the function and not at one
that does not, as with GCC 13 (`gcc_dg_regressions`,
`a_write_past_an_array_reaches_the_guard`). Not modeled: GCC's guard for a
call whose aggregate result is returned in memory under `-strong` (bcc's
slot for it is a temporary; the 29-function set agrees because its result
is a declared local), and `--param ssp-buffer-size` other than 8.

## Split stacks (2026-12-16)

`-fsplit-stack` (`Hardening::split_stack`) lets a program run with a small
initial stack that grows in segments as calls need it: each function's
prologue compares the stack pointer, less its frame, with the limit glibc
keeps for the thread in its control block (`%fs:0x70`, `tcbhead_t`'s
`__private_ss`, glibc `sysdeps/x86_64/nptl/tls.h`), and calls libgcc's
`__morestack` with the frame's size in `%r10` and the bytes of stack
arguments in `%r11` when it would not fit. `__morestack` allocates a
segment, copies the stack arguments to it, and calls the code after the
`retq` that follows its call; when the function returns there,
`__morestack` releases the segment and returns to that `retq` (libgcc
`config/i386/morestack.S`; GCC wiki, "SplitStacks"; GCC manual, "Code Gen
Options"). The link passes `-fsplit-stack` to the bundled clang, which adds
`--wrap=pthread_create` as GCC's and Clang's drivers do, so libgcc sets each
new thread's limit; `__morestack` comes from `-lgcc`. bcc links with LLD,
which, like gold, finds the check at the start of a function that calls
code without split stacks (another object without `.note.GNU-split-stack`,
or a shared library's function, such as `qsort` or `pthread_exit`) and
widens it, sending its `__morestack` call to `__morestack_non_split`, which
asks for a megabyte more (LLD `X86_64::adjustPrologueForCrossSplitStack`);
GCC's own builds, linked by ld.bfd, have no such adjustment.

**Which functions** (`ir::split_stack`, on both back ends): every
definition, except one with GNU `no_split_stack` (`Function::no_split_stack`,
`no_split_stack` in the IR text), a naked one, whose assembly body runs on
whatever stack it is entered on, as LLVM writes it, and the resolver of a
GNU `ifunc` (`ir::ifunc_resolvers`): in a static executable glibc runs
`IRELATIVE` resolvers before it sets up the thread pointer, so reading
`%fs:0x70` would fault, as it does in GCC 13's static builds. Each counts
as code without split stacks, so the unit carries
`.note.GNU-no-split-stack`. Refused by name, on both
back ends: an interrupt handler and a `no_caller_saved_registers` function,
whose `%r10` and `%r11` the check changes before the prologue could save
them (GCC 13 and LLVM 23 both write the check there anyway), and a function
that calls `__builtin_apply`, whose stack arguments must be at the stack
pointer the call runs with. GCC's `split-*` tests also declare
`no_split_stack` functions that switch contexts (`split-5`).

- *LLVM.* A checked definition gets Clang's `"split-stack"` attribute, and
  LLVM writes the check and the notes. LLVM 23 stops with a fatal error for
  a variadic function ("Segmented stacks do not support vararg functions"),
  and places a dynamic allocation aligned above 16 bytes at the unrounded
  address `__morestack_allocate_stack_space` returns when the segment is
  full, so `symbols::split_stack` refuses both by name ("@down: -fsplit-stack
  cannot be given to a variadic function, which LLVM 23 cannot give a
  stack-limit check with the LLVM back end"). LLVM compares `%rsp` less the
  frame through a 32-bit displacement, which wraps for a frame of 2 GiB or
  more (the pinned Clang writes `lea 0x3fffffe8(%rsp),%r11` for a 3 GiB
  frame, a check that never fires; GCC uses `movabsq`). bcc cannot know
  LLVM's final frame when it builds the IR, so it refuses a function whose
  stack objects alone take 1 GiB or more (`ir::LARGE_FRAME`), leaving LLVM's
  spills and saves the other gigabyte. The native back end refuses any
  frame of 2 GiB or more, split stacks or not. `-fcf-protection` beside it is
  refused on the command line: LLVM writes no `endbr64` where `__morestack`
  calls back into the function, where GCC does, and LLD cannot find a check
  behind `endbr64` to adjust it.
- *Native.* The check is GCC's sequence before the prologue (see
  `docs/design/native-backend.md`, "Split stacks"), including the variadic
  form `__morestack_non_split` recognizes and a nested function's static
  chain kept in `%rax`; a nested function that reads variable arguments,
  whose `%al` also needs `%rax`, is refused by name. A dynamic allocation
  compares the lowered stack pointer with the limit and takes a block from
  `__morestack_allocate_stack_space` when the segment is full, as GCC's and
  LLVM's do; such a block lives as long as the segment (on the initial
  stack, as long as the thread), so `stack_restore` releases only what the
  segment held. `-fcf-protection` is refused here anyway.
- *Interpreter.* Accepted on any target: each call's frame is an object of
  the interpreter's memory, not a machine stack, so a program never runs
  out of stack bytes there, which is what split stacks promise; the
  interpreter's limit of a million frames is the same with and without the
  option. libgcc's `__splitstack_*` routines are not in its host.
- *Other targets* are refused by name: musl's thread control block has no
  such slot, Windows has no `__morestack` (Clang 23 writes the check against
  `%gs:40` there with nothing to call), and WebAssembly has no machine
  stack to check (Clang 23 ignores the option).

What the run time gives, the same for GCC 13 and bcc (each reproduced with
both):

- A `longjmp` out of deeper segments back to the first works, but the limit
  stays the deepest segment's, so a program that then grows the stack again
  overflows the first one.
- libgcc assumes 16,000 bytes below a new thread's first frame
  (`__stack_split_initialize`), so a thread created at `PTHREAD_STACK_MIN`
  (16 KiB) can overflow before its first check fires.
- A `-static` executable that creates threads crashes, and signal handlers
  that run during a recursion crossing segments can overflow the segment
  they interrupt.
- Inside a shared library under lazy binding, the dynamic loader's resolver
  runs on whatever room is left below the limit and can overflow it where a
  recursion crosses segments (`-Wl,-z,now` avoids it).
- A dynamic allocation in a loop that does not fit the segment takes a
  fresh block from `__morestack_allocate_stack_space` each iteration, kept
  until the segment is released (with LLD; gold widens such a function's
  check, since it calls the libgcc routine, so the allocation fits).

`tests/integration/split_stack.rs` runs `tests/fixtures/programs/
split_stack_growth.c` (large frames, stack arguments, memory results,
variable arguments, `alloca` and VLAs, an allocation aligned to 64 bytes,
sibling calls, nested functions, `longjmp`, `qsort` calling back, and
`pthread_exit`'s forced unwind running cleanups across segments, each in a
64 KiB thread; each kind counts the calls that entered it on a fresh
segment, from the limit at the call and at the entry, and must count at
least one) on the LLVM back end and on the native one with both object
writers, without and with bcc's optimizer, `-fstack-protector-all` and
`-fPIC`; GCC 13's `-fsplit-stack` build of it passes with gold or LLD and,
linked by ld.bfd, crashes in `pthread_exit`'s unwinder, which then runs on a
small segment. GCC 15.2's `split-1`, `split-2` and `split-5` pass on all
four arms and `split-3` on the native ones; `pr85388-1` to `-3` add
`-fcf-protection`, which both back ends refuse beside it.

## Function instrumentation (2026-12-17)

`-finstrument-functions` (`Hardening::instrument_functions`) makes each
function a unit defines call `__cyg_profile_func_enter (this_fn,
call_site)` as it starts and `__cyg_profile_func_exit (this_fn,
call_site)` before each return, with the function's address and the
address it returns to (GCC manual, "Instrumentation Options"). Lowering
writes the calls (`lowering/instrumentation.rs`), as GCC instruments before
it inlines, so the LLVM and native back ends and the interpreter run the
same IR, and a body bcc's optimizer later inlines into its caller still
reports its entry and exit; the entry block computes `func_addr` and
`return_address` once and every return passes the two values on:

```text
v0 = func_addr @f
v1 = return_address
call @__cyg_profile_func_enter(v0, v1)
...
call @__cyg_profile_func_exit(v0, v1)
ret v2
```

The exit call follows the cleanups a `return` runs, and a `musttail` call
comes after it, once its arguments are evaluated, as Clang places it. A
`longjmp` out of the function, a call that does not return, and an
exception unwinding the frame under `-fexceptions` call no exit routine, as
in Clang's code (GCC calls it from a finally clause while an exception
unwinds). A copy of a function made for one call's
`__builtin_va_arg_pack ()` reports the function it copies. GNU
`no_instrument_function` leaves a function alone, as do `naked` functions,
whose body may hold nothing but assembly, and an inline definition that
supplies no external definition (C99's inline-only definition, GNU `extern
inline`, `always_inline` or not): GCC 13.3, GCC 14.2 and Clang 23 call no
routine from such a body at `-O0` or `-O2`, and its private copy
(`f.always_inline`) names no external symbol, so a program that links
without the option links with it. A static function, `inline` or
`always_inline`, is instrumented wherever its body is expanded, with its own
address, as in both compilers. A weak inline definition, which bcc emits
as a weak definition, is instrumented as Clang instruments it, except
under GCC's rules when it is GNU `extern inline` or `always_inline`, which
GCC 13.3 and 14.2 leave without calls (GCC instruments only a plain C99
weak inline definition). The `always_inline` functions of bcc's embedded
headers (the intrinsic headers, `<ia32intrin.h>` and the like, and
`<tgmath.h>`'s overloads) get no calls under GCC's rules: the intrinsic
headers stand in for GCC's, which declare every such function GNU `extern
inline` (`__gnu_inline__, __always_inline__, __artificial__`), so GCC 13.3
calls no routine for `_mm_add_ps`, and GCC's `<tgmath.h>` (the C
library's) has no such functions. The source manager marks the files
header search takes from the embedded set, so a user file whose path only
looks like one keeps its calls; bcc
declares them `static`, as Clang's headers do, and under Clang's rules they
are instrumented as Clang instruments its own. A user's `always_inline`
function, in a system header or not, is instrumented under both, as GCC
does. One limit both compilers share: the hooks make a
static function's address observable, so its body is kept even where
every call is expanded, and a call in that body to a function no unit
defines, which inlining would have proved dead (`return x ? missing () :
0` called with 0), fails to link with the option and links without it, in
GCC, Clang and bcc alike. An interrupt handler, which the
processor enters without a return address, and every function on
WebAssembly, whose code has none (Clang's WebAssembly back end cannot lower
`llvm.returnaddress` either), are refused by name. The two routines are
called by name (`runtime_calls.rs`): the program defines them, with
`no_instrument_function`, or links a library that does. GCC's
`-finstrument-functions-exclude-function-list=`, `-exclude-file-list=` and
`-finstrument-functions-once` and Clang's
`-finstrument-functions-after-inlining` and
`-finstrument-function-entry-bare` are refused by name. Without the option,
nothing changes.

## x86 `target` attributes (2026-11-08)

A function's `target("...")` attribute, read in semantic analysis
(`language-standards.md`, "Attribute status"), gives the IR function its x86
features where they differ from the command line's: `Function::target` holds a
`target::CodeFeatures`, the features on and those explicitly off and the processors
of `arch=` and `tune=`. The text form writes it after the entry keyword, as `target
"+avx,+avx2,-sse4a,arch=haswell,tune=znver3"`, in feature-table order; the parser
reads it back. Functions without the attribute have none, and the module's
processor and features stay those of the target machine.

**Lowering.** `lowering/target_features.rs` refuses, in emitted code: a direct call
of an `always_inline` function whose features the caller lacks when either has the
attribute, in Clang's or GCC's words; a call of an `__builtin_ia32_*` builtin whose
measured feature the caller lacks; a function turning off x87, MMX, FXSR, SSE or SSE2,
or asking for general registers only; and a `static` function whose vectors would
move registers (above).

**Optimizer.** The inliner expands a callee only into a caller whose features include
the callee's, as LLVM's `areInlineCompatible` compares subtargets, except for an
`always_inline` callee, which LLVM's always-inliner expands whatever the features and
whose calls lowering has checked. A callee and caller of which only one has the
attribute stay apart, which costs only speed: LLVM's inliner, at -O2, compares them
exactly.

**LLVM back end.** A defined function gets `"target-cpu"` for `arch=` (`x86-64` for a
processor only GCC knows, whose features the list completes), `"tune-cpu"` for a
`tune=` LLVM knows, and `"target-features"` listing every feature it has and every one
it turns off, as Clang writes them, since LLVM reads a function's list in place of the
target machine's. `-mgeneral-regs-only` and `-muintr` add their entries to the same
list.

**Native back end and interpreter.** Neither has instructions beyond the baseline, and
a feature only permits instructions, so both run a `target` function's code as any
other: the native back end writes baseline code for it, which is correct on every
processor that has the features, and the interpreter computes it. What the features
would change otherwise is the calling convention, which ABI lowering decides from the
attribute and both back ends follow, the native one with YMM registers where the
convention has them. The named x86 instructions are the other exception: the native back end emits
each as the instruction itself, in its VEX form in a function with AVX ("x86 intrinsics"
below).

**Evidence.** `src/target/x86_features/tests.rs` covers each compiler's reading;
`tests/integration/target_attribute.rs` the diagnostics (against the pinned Clang
live), the refused calls, the LLVM attributes, redeclarations and the inliner; and
`tests/fixtures/programs/target_attribute.c` calls AVX2 and BMI2 functions where
`__builtin_cpu_supports` finds the features, under both identities, interpreted, at
-O0 and -O2 and through the native back end, against the host GCC's build. zstd 1.5.6
builds under `--gcc-mode` and `--clang-mode` without warnings about `target`; its
`*_bmi2` functions use `shrx`, `shlx` and `tzcnt` and run on a BMI2 processor, and
`tests/playTests.sh` passes.

## Outer frame addresses (2026-11-08)

GCC's `__builtin_frame_address (N)` and `__builtin_return_address (N)` for
N > 0 ([Return Address](https://gcc.gnu.org/onlinedocs/gcc/Return-Address.html))
walk the frame-pointer chain: on x86-64 each frame address holds the
caller's, and the return address is the word above it. The manual calls the
outer levels unpredictable, and they are right only where every frame on the
way keeps a frame pointer. TinyCC's `tests/tcctest.c` relies on them
(`builtin_frame_address_test`, built with `-O0 -fno-omit-frame-pointer`).

- **Lowering** (`lowering/builtins.rs`). Level 0 is `frame_address` or
  `return_address`. On Linux, levels 1 to 65535 are `frame_address` and N
  `load.ptr`s, and the return address one more load 8 bytes above the frame
  reached. Clang takes the same levels and its back end unrolls the walk the
  same way; LLVM test-suite `20030323-1.c` asks for levels up to 100, past
  the 64 bcc stopped at before (2026-11-23). Under the Clang identity a
  level above 65535 (after its conversion to `unsigned int`, so -1 is
  4294967295) is Clang's error, "argument value 65536 is outside the valid
  range [0, 65535]". GCC takes any level and unrolls the walk however long
  it is; bcc refuses one above 65535 by name ("not yet supported by
  lowering: __builtin_frame_address and __builtin_return_address above
  level 65535"). Any outer level on Windows (Win64 unwinds through tables,
  and a Win64 `%rbp` points into its frame, so no chain exists) and an
  outer `__builtin_return_address` on WebAssembly (whose return addresses
  are not in memory; Clang refuses `__builtin_return_address` there at
  every level) are refused by name as well: "... above level 0 on this
  target, whose frames no frame-pointer chain links". An outer
  `__builtin_frame_address` on WebAssembly is a null pointer, as Clang's
  WebAssembly back end makes it (`i32.const 0`).
- **Frame pointers.** `-fno-omit-frame-pointer` (`Hardening::
  keep_frame_pointer`) gives the LLVM back end `"frame-pointer"="all"` and
  now the native back end GCC's System V frames, `%rbp` pushed first and set
  to its own slot (see [docs/design/native-backend.md](docs/design/native-backend.md),
  "Frame pointers"). As in GCC, which turns `-fomit-frame-pointer` on from
  `-O1`, and Clang, a compilation without `__OPTIMIZE__` keeps them by
  default on Linux, the only targets the command line passes the option to;
  `-fomit-frame-pointer` drops them (`Hardening::initial`, used by the
  command line and the explorer). Measured on lz4 1.10.0 at `-O0`, kept frame
  pointers grow the native back end's text by 2.0% (198,047 to 201,991 bytes)
  and shrink LLVM's by 8.5% (544,268 to 497,890, as `%rbp`-relative operands
  need no SIB byte); compressing and decompressing an 88 MB file took the
  same time either way, within run-to-run noise.
- **Without frame pointers** (optimized, or `-fomit-frame-pointer`) bcc does
  what GCC does rather than refuse: the walk reads whatever each frame's
  `%rbp` slot holds. A System V function that takes its frame address keeps
  a frame pointer linked to its caller's at every optimization level, in
  the LLVM and native back ends, as GCC's and Clang's do (the native one
  since 2026-11-24; before, it pushed `%rbp` without setting it, which
  broke the chain at each such frame). So the walk is right through every
  frame that keeps a frame pointer, and only a frame that omits one breaks
  it: the levels past such a frame may be any value, and following one may
  fault. Optimization also changes which frames exist: inlined functions
  have none and sibling calls replace theirs. TinyCC's test prints
  different lines with GCC 13 at `-O2 -fno-omit-frame-pointer` and crashes
  with Clang 18 at `-O1` and `-O2`; bcc's `--opt=bcc` inlines its `bfa`
  functions in the same way, so the command-line test marks them
  `noinline`.
- **Interpreter.** Its frames link no machine frames, so a load through a
  frame address (or the word above it) stops the program as unsupported: "a
  frame or return address of an outer frame (__builtin_frame_address or
  __builtin_return_address above level 0); compile it with -o instead",
  where it reported undefined behaviour through a pointer that names no
  object before.
- **`__builtin_longjmp` through LLVM.** The X86 back end reloads the frame
  pointer from word 0 of the buffer before words 1 and 2, so a buffer in a
  frame addressed from the frame pointer was read through the new one; with
  frame pointers kept, `builtin_setjmp.c` crashed (as Clang 18 at `-O2
  -fno-omit-frame-pointer` does). An empty `asm` now passes the buffer's
  address in a register.

Evidence: `code_generation_cli.rs` runs TinyCC's test and a return address
check through LLVM and the native back end, with and without `--opt=bcc` and
through the direct ELF writer, and at the unoptimized default, against what
`gcc -O0 -fno-omit-frame-pointer` prints, and checks which options keep the
frame pointer; `builtin_setjmp_and_longjmp_match_gcc_on_every_back_end` adds
LLVM at `-O2 -fno-omit-frame-pointer`; `lowering/tests/extensions.rs` pins
the chain loads, the bound and the Windows refusal; the native frame-layout
tests are in `backend/native/tests/selection.rs`, and
`programs_keeping_frame_pointers_match_the_interpreter` runs every native
end-to-end program with frame pointers kept. `tests/fixtures/x86_interrupt/
iret.c` read the flags with a `pushfq` into its leaf's red zone, which
`gcc -O0` builds crashed on; it now steps over the red zone first.

Remaining differences: GCC's `-Wframe-address` warning (in `-Wall`) is not
implemented; outer levels stay refused on Windows and in the interpreter;
the native back end addresses a fixed-size frame from `%rsp` where GCC's
`-O0` code uses `%rbp`, which no program observes.

## x86 intrinsics (2026-11-16)

bcc's `<immintrin.h>` headers write most SSE intrinsics in C over GNU vectors,
but their AVX, AVX2, AES-NI and PCLMULQDQ intrinsics call `__builtin_ia32_*`
builtins (234 spellings) and Clang's elementwise, non-temporal and
`__builtin_nondeterministic_value` builtins, which lowering refused. All of
them lower now. The registry's family operation is `Family(X86)` or
`Family(Vector)` (`builtins/contract.rs`); `lowering::x86::expands` lists the
x86 builtins lowering expands, and the other x86 descriptors (those no header
calls, such as `__builtin_ia32_crc32si`) keep their refusal by name.

**Lane code.** A vector lives in memory (see "GNU vector values" above), so
`lowering/x86.rs` expands each builtin into scalar code over the lanes of its
operands' objects, as Clang's `CGBuiltin.cpp` expands many into generic LLVM
IR: shuffles, blends, alignments, byte shifts, inserts and extracts by
immediate (`x86/permutes.rs`, which copies lanes as integers so every NaN bit
survives); permutes by a vector of indices, which load the lane at a computed
offset; packs, horizontal and alternating sums, the multiplications that keep
the high half or widen, averages, sums of absolute differences, sign transfer,
the shifts (a count past the width clears the lane or fills it with the sign),
the dot products in the order Intel's SDM sums them, minimum and maximum with
x86's NaN rule, and ADCX/SBB carry chains (`x86/arithmetic.rs`); comparisons by
all 32 `CMPPS` predicates, sign-bit masks, `PTEST`/`VTESTPS`, blends by mask,
and the masked loads, stores and gathers, whose lanes each run in a guarded
block so a masked-off lane's memory is never touched (`x86/masks.rs`).
`lowering/elementwise.rs` applies `abs`, `min`, `max` (LLVM's `minnum` and
`maxnum` for floating lanes), `add_sat`, `sub_sat` and `sqrt` to a scalar or to
each lane, except that the square root of a whole 16- or 32-byte `float` or
`double` vector is one `SQRTPS`/`SQRTPD` instruction; the non-temporal accesses are ordinary ones, and a
nondeterministic value is zero. A signed saturating sum or difference
detects overflow in the operands' own width, which `__int128` needs, and a
`long double`'s `abs` clears the sign byte in memory as `fabsl` does, since
x87's 80 bits have no integer of their width. Every back end runs this code.

**Named instructions.** What no generic code computes exactly, or only at great
length, is one `intrinsic` instruction (`ir/intrinsics.rs`), which names the
instruction and the LLVM intrinsic Clang calls for it: the AES rounds and key
assist, `PCLMULQDQ`, `ROUNDPS` and its kin, `CVTPS2DQ`/`CVTPD2DQ`,
`CVTSS2SI`/`CVTSD2SI` and their 32-byte, 64-bit and truncating forms (in
MXCSR's mode, with the integer indefinite for NaN and out-of-range lanes,
raising the instructions' exceptions), `VRCPPS`, `VRSQRTPS`, `VZEROUPPER`,
`VZEROALL`, the SSE4.2 string comparisons, the square roots behind
`__builtin_elementwise_sqrt` (`SQRTSS`/`SQRTSD`, and `SQRTPS`/`SQRTPD` on a
whole vector) and behind GCC's `__builtin_ia32_sqrt{ps,pd,ss,sd}` (which
the headers call as `__bcc_builtin_ia32_sqrtps` and kin), and
`XGETBV` behind `_xgetbv`. `<xmmintrin.h>` and `<emmintrin.h>` reach the
conversions and square roots through these, so `_mm_sqrt_ps` of a negative
lane leaves `errno` alone and raises `FE_INVALID` even when that lane goes
unused, and `_mm_cvtps_epi32` of a NaN raises `FE_INVALID`, as with GCC.
Its vector operands are `ptr` values to their bytes and a vector result goes
through a destination `ptr`, its first operand; a scalar result is its value,
and an immediate is part of the record. The verifier checks the operands
against the signature. The optimizer treats it as a call: it reads and
writes memory it does not name, and it is never removed.

- The LLVM back end loads each vector operand as an LLVM vector (alignment 1,
  since a vector object may sit in a packed record), calls the LLVM intrinsic,
  and stores a vector result. GCC's square roots (`x86.sqrtps_strict` and its
  kin, behind `__builtin_ia32_sqrtps` and so `_mm_sqrt_ps`) are the
  instruction as assembly with side effects on inaccessible memory, in its VEX
  form where the function has AVX: LLVM would delete an `llvm.sqrt` whose
  lanes go unused, and with it the exceptions GCC keeps, and its constrained
  `llvm.experimental.constrained.sqrt` is allowed only in a `strictfp`
  function whose floating operations are all constrained (LangRef,
  "Constrained Floating-Point Intrinsics"). Outside `-fsignaling-nans` each
  is a call of an internal `alwaysinline` helper (`__bcc_sqrtps`, `__bcc_vsqrtps`
  and kin, `backend/llvm/square_roots.rs`; LLVM renames one whose name a C
  function's assembler label holds, and the back end defines the helpers
  by the handles it created, never by name) that takes `llvm.sqrt` instead
  where `llvm.is.constant` finds every rooted lane constant, non-negative
  and not NaN, so that LLVM folds them as Clang's `llvm.sqrt`; it drops an
  inexact constant root's precision exception, as Clang does. Any other
  operand runs the instruction for every lane, as GCC does, and so does
  every operand under `-fsignaling-nans`. Under `-fsignaling-nans` the
  conversions to integers are assembly too, and the square roots of
  `__builtin_elementwise_sqrt` are constrained, like the function's other
  floating operations.
- The interpreter (`backend/interpreter/intrinsics.rs`) computes AES from
  FIPS 197, the carry-less product, the rounding modes, the conversions (in
  MXCSR's default mode, to nearest even, without the exception flags, which
  it does not model), the square roots and the string comparisons (Intel
  SDM Vol. 1, §12.10) from the operand bytes,
  and stops on `VRCPPS` and `VRSQRTPS`, whose results each processor
  approximates its own way, as unsupported. `XGETBV` of XCR0 reads the
  modeled processor's: x87, SSE and AVX state, the registers whose
  instructions the interpreter computes; another register stops the run.
- The native back end (`backend/native/isel/vector.rs`) emits the
  instruction itself: it loads each vector operand into a precolored
  `%xmm0`/`%xmm1` (`movups`, any alignment), runs the instruction and stores
  the result, so no virtual register holds a vector; a string comparison
  takes `%xmm1`/`%xmm2`, with its lengths in `%eax`/`%edx` and its index in
  `%ecx` or mask in `%xmm0`, and `XGETBV` reads `%ecx` and writes
  `%edx:%eax`; a scalar conversion reads lane 0 of `%xmm0` into an integer
  register. A function whose features (its `target` attribute, else the
  command line's) include AVX gets the VEX forms, as GCC and Clang emit
  there; without AVX, a 32-byte square root is two `SQRTPS` on its halves.
  A 32-byte instruction, which needs VEX, is followed by `VZEROUPPER`, since nothing else keeps a value in the upper halves and the
  SSE code after it would pay for the transition. The in-process encoder
  writes the VEX prefixes (`object/encoder/vector.rs`).
- The WebAssembly back end refuses the instruction by name.

**A function whose `target` attribute turns AVX on.** Such a function, when
another object can call it (it is external, or its designator is used other
than as a direct callee), passes its own 32-byte vectors as its own compiler
does (`Unit::function_vectors`), where it was refused before. GCC classifies
by the function's own instruction set, so the arguments and the result travel
in YMM registers; Clang classifies the arguments by the unit's features, in
memory, and returns the vector whole, which LLVM returns in YMM0 for a
function with AVX, but a record holding one in memory, as the unit's features
classify it (`getIndirectReturnResult` returns only a non-aggregate
directly). Under GCC's convention a variadic such function with a named
32-byte vector stays refused, as under `-mavx`: GCC passes it in YMM0, and
LLVM keeps a variadic function's named vectors on the stack. A direct call from bcc uses the callee's convention; a
caller without AVX cannot pass a vector in a YMM register through LLVM and is
refused (`Construct::AvxCallee`, GCC's "AVX vector argument without AVX
enabled changes the ABI"). A call through a pointer from a function whose
attribute turns AVX on uses that convention too, as both compilers classify
by the calling function. An internal function whose address nothing takes
keeps the command line's convention, and so do its calls. An attribute that
turns AVX512F on is followed the same way (GCC passes 64-byte vectors in ZMM
by the function's features; Clang classifies the arguments by the unit's and
returns the vector whole); one that turns AVX or AVX512F off stays refused,
and so does a direct call from a function with AVX to an external one without
it, which GCC passes in YMM registers and Clang refuses.

**Evidence.** `tests/fixtures/programs/x86_intrinsics_avx2.c` runs every AVX,
AVX2, AES-NI and PCLMULQDQ intrinsic of bcc's headers that calls these
builtins (functions and macros, every `_mm256_cmp_ps` predicate, shift counts
from 0 past the width, gathers with masks) on six generated input sets of
random bytes, special `float` and `double` values and boundary integers, and
`tests/fixtures/programs/x86_named_instructions.c` runs the 16-byte named
instructions (AES-NI, PCLMULQDQ, the roundings and every string comparison,
called as the builtins both compilers share) in a function without AVX and
one with it, and `_xgetbv`. `tests/integration/x86_intrinsics.rs` compares
their output under both identities through LLVM at `-O0` and `-O2`, the
interpreter (without the approximations) and the native back end, with and
without bcc's optimizer and as a direct object, with the builds of the host
GCC and the pinned Clang; the second is skipped where `/proc/cpuinfo` lacks
AES, PCLMULQDQ, SSE4.2, AVX or XSAVE. `backend/difftest/named.rs` generates
programs of the instructions on random and special vectors, which the LLVM
(A0, A1) and native (B0, B1) oracles check against the interpreter.
`lowering/tests/x86.rs` pins the lane code and the named instructions,
`ir/tests/intrinsics.rs` the textual form and the verifier, and the native
back end's `tests/operands.rs` each instruction's registers and
`tests/object.rs` its encodings, byte for byte against the pinned
assembler. xz 5.6.3's CLMUL CRC32 and CRC64 and zlib-ng 2.2.2's SSE4.2 and
PCLMULQDQ paths build with the native back end and pass their test suites,
and so do zlib-ng's AVX2 paths since the native back end passes vectors in
YMM registers: its `-mavx2` probe passes, and its functable picks the AVX2
`adler32`, `compare256`, `longest_match`, `slide_hash` and
`chunkmemset_safe`, which agree with the C ones and the system zlib.
`tests/fixtures/programs/avx_vector_abi.c`, built with `-mavx2`, puts 32-byte
vectors in every place the psABI gives them, and
`tests/integration/x86_intrinsics.rs` links each half, built by bcc through
LLVM or the native back end, with the claimed compiler's build of the
other, as it does the `target("avx")` fixtures; the named-instruction
programs of `backend/difftest/named.rs` call helpers that pass vectors in
YMM registers, and `native/tests/selection.rs` pins the instructions at
each boundary.

### Random numbers, fused multiply-adds and F16C (2026-12-17)

`__builtin_ia32_rdrand{16,32,64}_step` and `__builtin_ia32_rdseed{16,32,64}_step`
are one `intrinsic` each (`x86.rdrand32` and kin), whose one operand is the
`ptr` the number is stored through and whose `i32` result is the carry
flag: `v1 = intrinsic x86.rdrand64 v0`. The LLVM back end calls
`llvm.x86.rdrand.64`, stores the first member of the pair it returns and
gives the second, as Clang does; the native back end emits `rdrand` into a
general register, takes CF with `setb` and stores the register (`MInst::Random`,
`0F C7 /6` and `/7` in the object writer, with `66` or `REX.W` for 16 and 64
bits). The interpreter's modeled processor has no random number generator
(`backend/interpreter/intrinsics.rs` describes the modeled processor), so a
step stops the run by name; WebAssembly refuses them by name. The
difference tests leave them out.

`__bcc_builtin_elementwise_fma` (Clang's `__builtin_elementwise_fma` for a
scalar or each lane of a vector, `float` or `double`, under a spelling
`__has_builtin` does not report) lowers to `fma.f32` or `fma.f64`, which
LLVM gets as `llvm.fma`, or as `llvm.experimental.constrained.fma` in the
program's rounding mode where the floating environment is observable (LLVM
folds `llvm.fma` of constants to nearest even even at `-O0`); the native
back end emits `vfmadd213ss`/`vfmadd213sd` (`MInst::Fma`,
`VEX.LIG.66.0F38.W0/W1 A9`) where the function has FMA and calls `fmaf` or
`fma` elsewhere, as LLVM does there; the interpreter rounds `x * y + z`
once to nearest (`mul_add`) and refuses another mode. `<fmaintrin.h>` is
built on it.

F16C's conversions are named instructions too: `x86.vcvtps2ph` and
`x86.vcvtps2ph256` (the rounding immediate, `llvm.x86.vcvtps2ph.128/256`)
and `x86.vcvtph2ps` and `x86.vcvtph2ps256`, which LLVM gets as an extension
of `half` lanes (it has no intrinsic for them; a constrained extension
where the environment is observable). The native back end emits
`vcvtps2ph`/`vcvtph2ps` (VEX only; `vcvtps2ph` names its destination in
ModRM's r/m field), so MXCSR's DAZ, mode and flags apply; the interpreter
converts exactly, with the immediate's mode or its modeled MXCSR's (to
nearest), and refuses a program that then reads the flags, naming the
instruction.

LLVM's x86 intrinsics are pure to its optimizer, which drops a
`llvm.x86.vcvtps2ph.128` whose result goes unused and merges two of one
operand across a change of the rounding mode. Where the floating
environment is observable (a module whose functions are `strictfp`; see "The optimizer"),
the back end emits narrowing as an assembly statement (`vcvtps2ph`, with
the immediate in its template, constraints `=x,x` and
`memory(inaccessiblemem: readwrite)`, the access LLVM gives a constrained
operation's environment), and widening as
`llvm.experimental.constrained.fpext` with strict exceptions; elsewhere it
keeps the intrinsic and LLVM's freedom, which Clang's builtins have too.
bcc's own optimizer never removes, merges or moves an `intrinsic`
instruction: GVN takes none as pure and dead-code elimination takes every
one as having an effect.

**Evidence.** `tests/fixtures/programs/x86_random.c` runs every step on
the compiled arms against the pinned Clang's build, and the interpreter's
refusal; `x86_f16c_environment.c` checks unused conversions' flags and
conversions on either side of a rounding change under `FENV_ACCESS` on
every compiled arm, LLVM `-O2` included, against the instructions' own
results; `x86_mxcsr_effects.c` and `x86_fma_rounding.c` compare F16C under
DAZ and its flags, an alternating FMA's flags, FXRSTOR's clobbers and FMA
of constants under `FE_UPWARD` with Clang's build;
`tests/integration/x86_intrinsics.rs` checks the feature diagnostics and
that `__has_builtin` reports only builtins that lower;
`lowering/tests/x86.rs` and `ir/tests/intrinsics.rs` pin the instructions,
and the native back end's `tests/object.rs` the encodings against the
bundled assembler. `scripts/x86_intrinsics_differential.py` checks every
intrinsic of the new headers on every arm against the pinned Clang
(`docs/research/x86-intrinsics-audit-2026-12-17.md`).

## GNU global register variables (2026-12-10)

`register long x asm("r15");` at file scope makes `x` the register `%r15`
in every function of the translation unit (GCC manual, "Global Register
Variables"). The variable has no storage, no address and no initializer; a
function compiled with the declaration never keeps anything else in the
register and never saves or restores it, so an assignment in a callee is
what its caller reads afterwards. Interpreters and kernels use it (`register
struct thread_info *current asm("r13")`), and GCC's `pr51447.c` needs it.

**What each compiler takes** (host GCC 13.3 at `-O0` and `-O2`, bundled Clang
23.1.5; `semantic_analysis/facts/global_registers.rs` follows each under its
identity):

| | GCC | Clang |
| --- | --- | --- |
| `%rbx`, `%r12`-`%r15` | accepted | error: "register unsuitable for global register variables on this target" (accepted for `%r8`-`%r15` only under `-ffixed-rN`, which bcc does not have) |
| a register a call may change (`%rax`, `%rdi`, `%r10`, `%xmm15`), or a type wider than the register | accepted with a warning: "call-clobbered register used for global register variable" | the same error |
| `%rsp`; `%rbp` | accepted (a function that needs a frame pointer then fails: "frame pointer required, but reserved") | accepted as `rsp`, `esp`, `rbp`, `ebp` for an integer or a pointer of the register's size; else "unsupported type" or "size of register does not match variable size" |
| an initializer | error | ignored |
| `&x`, an `m` operand | error | error |
| a later `extern long x;` or `long x;` | the same variable, read from the register; `&x` through it is an internal compiler error | n/a |
| the variable as an `asm` operand (`"r"`, `"=r"`, `"+r"`) | the operand is the register | n/a |
| that operand, or an input tied to an output (`"0"`), beside a clobber of the register | error: "'asm' specifier for variable 'x' conflicts with 'asm' clobber list", also when the declaration that names the register follows the statement | n/a |
| the variable as two inputs (`"r" (x), "r" (x)`) | both are the register | n/a |
| a constraint that names the register for another value (`"b"` with a variable in `%rbx`) | the variable keeps its value over the statement (`-O0` saves and restores the register); with goto labels GCC 13.3 never finishes compiling | n/a |
| a local register variable in the same register | shares the register (bcc refuses the local variable) | n/a |
| a clobber of the register alone | accepted; `-O0` reads what the template left, `-O2` may read the value from before | n/a |
| two variables in one register | warning, and they share it | (unsuitable) |
| a later `register long x;` without a label | the same variable | error (illegal storage class) |
| `static register`, `extern register`, `_Thread_local` | parser errors in both | |
| x87 stack registers, flags, unknown names | errors, as for a local register variable | unsuitable; unknown names as for a local one |

The declaration applies to the whole unit in GCC, not from the declaration
on: a function defined before it does not use the register either (GCC
compiles functions after it has read the unit), and no diagnostic says so.
bcc does the same. `setjmp` saves the registers a call preserves, so
`longjmp` gives the variable the value it had at the `setjmp`, as the manual
says for most machines; a jump to a label of an enclosing function
(`pr51447.c`) keeps what the jumping function assigned.

**Semantic analysis.** `Analyzer::global_register_variable` checks a
file-scope `register` object declaration and records the register by the
variable's name; `EntityFacts::global_register` answers for any binding of
that linked name, a block-scope `extern` declaration included. The variable
gets no tentative definition and no symbol request. An identifier of any of
its declarations is a `register` object (`Analyzer::global_register_of`), so
`&x` and a memory operand are the existing errors through `extern long x;`
too, and an `asm` operand in its register conflicts with a clobber of the
register as a local register variable's does, as does an input tied to an
output under the GCC identity (Clang 18 accepts that for a local register
variable). The declaration that names the register may follow the
expression. The clobber conflict is then decided when the unit ends
(`Analyzer::check_late_register_clobbers`, from the operands recorded for
linked objects without a register). An address or a memory operand cannot
be rejected before the declaration is seen; lowering refuses it ("the
address of a global register variable, taken before the declaration that
names its register"), so no global or relocation stands in for the
register. GCC's two warnings are reported when the unit ends, since
a diagnostic inside a declaration discards its occurrence.

**IR.** A module lists the registers it fixes, and two intrinsics read and
write one, whole, by its hardware encoding:

```text
fixed registers rbx, r12

function @bump(i64) -> i64 external {
block0(v0: i64):
    v1 = intrinsic x86.read_register 3
    v2 = iadd.i64 nsw v1, v0
    intrinsic x86.write_register 3, v2
    return v2
}
```

The verifier requires an access to name a register the module fixes, except
a read of the stack pointer (`x86.read_register 4`), which any module may
contain: a register variable in `%rsp`, local or global, reads it, and in a
naked function gets the value the function was entered with, as before. The
optimizer already treats every `intrinsic` as an instruction with side
effects and as a barrier to memory forwarding (`dce::has_side_effects`,
`memory::memory_write`), so it neither removes, merges nor moves a register
access: a read after a call is a new read, which is what a variable any
callee may assign needs. Inlining keeps them as they are, since the set is
the module's and not a function's.

**Lowering** (`lowering/global_registers.rs`) fixes the register of every
declared variable, used or not, and makes an identifier of one a
`Place::Register`: a read truncates the register to the variable's type (or
converts it to a pointer), a write extends by the type's signedness. It
implements integers, `_Bool` and pointers of at most 64 bits in `%rbx` and
`%r12`-`%r15`, and reads of `%rsp` as `x86.read_register 4`, as for a local
register variable (`stack_save` is a saved stack state, which the
interpreter numbers from zero; WebAssembly keeps it); everything else GCC or Clang accepts is refused at the declaration
("a global register variable other than an integer or a pointer in %rbx or
%r12 to %r15 on x86-64, or one read from %rsp"): registers a call may change,
which every function of the program would have to leave alone, `%rbp`, SSE
registers, floating and aggregate types, an assignment to `%rsp`, and any
such variable on WebAssembly. A non-local goto is a `longjmp` ("GNU nested
functions"), which would restore the registers: the jump saves each fixed
register in a word after the receiver's `jmp_buf` and the dispatch block
writes them back.

**Assembly statements** (`lowering/assembly.rs`, `FunctionLowerer::pinned`).
A global register variable that is an operand is its register, decided
from the unit's completed facts so that a declaration after the statement
binds the operand too: the
operand's constraint becomes that register alone, for an input, an output
and both, so `asm ("movq $11, %0; movq %%r12, %1" : "+&r" (x), "=r" (out))`
gives `out` 11. A constraint that excludes the register (`"a"`) takes a copy
in and out, as GCC does, and so does an output whose tied input is another
value while a further input is the variable (`"=r" (x) : "r" (x), "0" (y)`):
the tied input needs the output's register, which the variable's input
holds, so the output takes a free register and is assigned afterwards
(`displaced_outputs`). A fixed register that a constraint names for
another value is borrowed: the statement is preceded by a read of the
register and followed by a write of that value, before the outputs are
assigned, so the variable keeps its value as in GCC and an output that is
the variable still gets the statement's. `b` is the only such constraint,
since `%r12`-`%r15` have no letter. bcc does the same with goto labels,
where the selector makes the statement fall through. A clobber is the
template's own assignment and nothing is restored: the variable reads what
the template left, as at GCC's `-O0`. Inputs that are the variable more
than once (`"r" (x), "r" (x)`) are one value in the register, which the
native selector accepts for one value only.

**Local register variables in a fixed register** are not implemented. GCC
keeps a local register variable and the global one in the same register,
so each reads what the other was assigned, a byte-sized local one changes
only the register's low byte, and a nested function reads the local one
from the register. A local variable in bcc is a value of its own, and
treating it as the register produced wrong code in those cases, so
`Unit::fix_global_registers` refuses every local register variable that
names a register a global register variable of the unit fixes, at its
declaration and under every back end: "a local register variable in the
register of a global register variable". A local register variable in
any other register is unchanged.

**Back ends.**

- *Native* (`docs/design/native-backend.md`, "Register allocation"): the
  registers leave the allocator's order, the prologue's saves and the `asm`
  operand choice of every function, in both conventions; an access is a
  `mov`. An `asm` operand whose constraint names a fixed register alone is
  placed there: lowering names one only for the variable itself or between
  a saving read and a restoring write.
- *LLVM*: a register is the program's only if LLVM never allocates it, and
  x86-64 has target features to reserve `%r8`-`%r15` alone (`+reserve-r12`,
  what Clang's `-ffixed-r12` sets). Every defined function gets them in its
  `target-features`, after the command line's features, which a function's
  own list replaces. An access is a `mov` in assembly with side effects
  (`asm sideeffect "movq %r12, $0"`), which LLVM keeps in place. Clang calls
  `llvm.read_register` and `llvm.write_register` instead, and those are not
  sound above `-O0`: LLVM's coalescer joins the copy from a reserved
  register with the value read, so `long a = x; bump(); return a;` returns
  what `bump` assigned (bcc did so through them, and `clang -ffixed-r12 -O2`
  does). A module that fixes `%rbx` is refused ("a global register variable
  in %rbx, which LLVM cannot reserve on x86-64"), never compiled with the
  register allocatable.
- *Interpreter*: a cell per register in the machine, zero at the start;
  which register it is cannot be observed. A read of `%rsp` gives an
  address no object has, from the top of the machine's own address range:
  never null, aligned to 16 bytes and 4096 bytes lower in each deeper frame
  (`Machine::stack_pointer`). It cannot be dereferenced, and it does not
  move with `alloca`. `setjmp` saves the fixed
  registers in words 10 and up of the `jmp_buf` and `longjmp` restores them,
  as the C library's do for the registers a call preserves;
  `__builtin_longjmp` restores nothing, as GCC's.
- *WebAssembly*: refused by lowering.

**Not done.** GCC's error for an early-clobber output and an input that are
both the variable ("invalid hard register usage between earlyclobber operand
and input operand"): the native back end refuses the statement ("operands
that need the same register") and LLVM compiles it. Registers a call may change (GCC accepts them with a warning;
the native back end and the C library use each of them), `%rbp`, SSE
registers and non-integer types; writes to `%rsp`; `%rbx` through LLVM;
Clang's `-ffixed-rN`, without which the Clang identity can declare only the
stack and frame pointers; GCC's warning for a second, conflicting label on
one variable (the first register is kept, as in GCC); debug information for
the variables. A variable narrower than 64 bits is written by extending it
to the whole register; GCC leaves the bits above it unspecified (`movl %edi,
%r12d` for an `unsigned char` at `-O2`), and both read only the variable's
own bits.

**Evidence.** `tests/fixtures/programs/global_register.c` defines a function
before the declarations, assigns a variable in a callee, reads one on both
sides of a call, saves and restores one in a `qsort` callback, and crosses
`longjmp` and a non-local goto; it
prints what `gcc -O0` and `gcc -O2` print in the interpreter, through LLVM
and through the native back end, with and without each optimizer
(`tests/integration/global_register_variables.rs`), and in `%rbx` in the
interpreter and natively. `global_register_asm.c` uses a variable as each
kind of `asm` operand, twice as an input among them,
through LLVM and natively, and with `-DBORROW` borrows `%rbx` through `b`,
natively; its expected output is GCC's at both levels. The same test file
runs the statements GCC does not settle (goto labels, a clobber) and reads
`%rsp` on every arm, the interpreter's included. With `global_register_other.c` a second unit
assigns the variables: both by bcc, and each compiled by the host GCC with
the other by bcc. `pr51447.c` under the GCC identity went from a front-end
error on all six arms to a pass on `interpret`, `interpret-bcc`, B0 and B1,
and a named refusal on A0 and A1 (which `scripts/run_gcc_torture_execute.py`
counts as a link error). Unit tests pin the diagnostics of both
identities (`semantic_analysis/tests/assembly.rs`), the IR and its refusals
(`lowering/tests/extensions.rs`), the textual form and the verifier
(`ir/tests/intrinsics.rs`), and the allocator's pools, the prologue and the
allocation checker with all five registers fixed
(`backend/native/tests/allocation.rs`).

## GCC scalar storage order (2026-12-10)

A record that GCC's `scalar_storage_order` attribute, pragma or
`-fsso-struct` puts in big-endian order stores its integer, `_Bool`,
enumeration, floating and complex scalars with their bytes reversed
(`semantic-analysis.md`, "GCC scalar storage order", says which expressions
designate such storage; `language-standards.md`, "Scalar storage order", has
GCC's rules). Lowering makes the reversal explicit at each access
(`lowering/storage_order.rs`), so no memory fact, optimizer pass or back end
knows of it:

- **Places.** A member access or subscript whose expression record says
  `ReverseStorage::Scalar` yields `Place::Reversed(address)` instead of
  `Place::Memory`, or a `Place::BitField` whose `reverse` is set. A
  `Place::Reversed` is only ever read or written: semantic analysis refuses
  `&` of it, so no pointer to reversed storage exists, and a `__real__` or
  `__imag__` of a reversed complex place is the reversed place of that part.
- **Reads and writes.** A read is `load` of the integer type of the
  scalar's size (`i16`, `i32`, `i64`, `i128`), `bswap` (two 64-bit swaps
  exchanged for `i128`), and `bitcast` to `f16`, `f32`, `f64` or `f128` for
  a floating scalar; a write is the inverse. A complex scalar reverses each
  part on its own. The access keeps the place's alignment and `volatile`, so
  a volatile scalar is still one load or one store. Compound assignment and
  increment read and write through the same place, so each side swaps once.
  `_Bool` and `char` are one byte and unchanged. Pointers and vectors are
  never reversed. The x87 `f80` has no integer of its size; GCC does not
  implement it and semantic analysis reports the access.
- **Bit-fields.** GCC numbers a reverse record's bits from the most
  significant bit of each byte, so a field that the native layout puts
  `shift` bits into its `span` bytes sits `8 * span - shift - width` bits
  from the bottom of the big-endian integer those bytes make.
  `reverse_bit_field` mirrors the shift, and `bit_fields.rs` then runs its
  ordinary algorithm on the same bytes in mirrored order: the piece at
  `position` is loaded from `span - position - size` and byte-swapped
  (`piece_offset`, `load_piece`, `store_piece`). The accesses stay inside
  the field's own bytes, and a write still loads only the bytes it covers in
  part, exactly as for a native field.
- **Whole records.** Copies, argument passing, `va_arg` and returns move
  bytes and need nothing. A cast to a reverse union and a transparent union
  argument store the member through `union_member_place`.
- **Initializers.** `InitOperation::Store::reverse` becomes
  `Leaf::Scalar::reverse`. An automatic object's leaf stores through
  `Place::Reversed` or a reverse `BitField`. A static object's leaf
  (`static_reversed_scalar`) writes the native bytes into a scratch buffer
  and copies them back last to first, each part of a complex scalar on its
  own; for a bit-field it first mirrors the bytes already there, merges the
  field at the mirrored offset, and mirrors them back. An x87 `long double`
  is reversed over all sixteen bytes there, as GCC emits it. A relocation in
  a reversed scalar is refused (semantic analysis reports it first). String
  leaves are stored in the target's order, as GCC stores them.

The optimizer sees ordinary instructions. SROA splits a record with reverse
members by the integer loads and stores of their bytes; store-to-load
forwarding forwards the swapped integer, and `bswap (bswap x)` folds; a load
from a constant global folds from its bytes and the `bswap` of the constant
folds after it. Each back end already implements `bswap` for
`__builtin_bswap16/32/64`, so the interpreter, LLVM, the native x86-64
selector and WebAssembly need no change.

Refused by lowering (`Construct::ReverseStorageOrder`): a `_BitInt` of more
than 128 bits or a packed bit-field touching seventeen bytes in a reverse
record, a reverse bit-field under `-fstrict-volatile-bitfields`, and an
automatic x87 `long double` initializer in a reverse record.

## Decimal floating types (2026-12-11)

A `_Decimal32`, `_Decimal64` or `_Decimal128` value is its BID encoding
carried in the binary floating IR type of its width, `f32`, `f64` or `f128`
(`Repr::Decimal` in `lowering/types.rs`). No floating instruction applies
to it except `fneg`, which is the sign flip GCC emits for `-x`; everything
else calls libgcc's routines (`lowering/decimal.rs`), as GCC's code does:

| Operation | Routine (`_Decimal64`; `sd` and `td` for the others) |
| --- | --- |
| `+ - * /` | `__bid_adddd3`, `__bid_subdd3`, `__bid_muldd3`, `__bid_divdd3` |
| `== != < <= > >=` | `__bid_eqdd2` ... `__bid_gedd2`, a `long` tested against 0 |
| truth value, `!`, `(_Bool)` | `__bid_nedd2(x, 0)` |
| between decimal formats | `__bid_extendsddd2`, `__bid_truncddsd2`, ... |
| to `int`, `unsigned`, `long`, `unsigned long` | `__bid_fixddsi`, `__bid_fixunsddsi`, `__bid_fixdddi`, `__bid_fixunsdddi` |
| from them | `__bid_floatsidd`, `__bid_floatunssidd`, `__bid_floatdidd`, `__bid_floatunsdidd` |
| to and from `_Float16`, `float`, `double`, `long double`, `__float128` | `__bid_truncddhf` ... `__bid_extendddtf`, `__bid_extendhfdd` ... `__bid_trunctfdd` |

A narrower integer converts through `int`, as GCC's code does, and
`__int128` through the `ti` routines GCC names, which libgcc does not
define. Constant operands fold: an integer constant converts exactly (where
libgcc's `__bid_floatsidd` mistakes `INT_MIN`), and a binary floating
constant converts to GCC's folded cohort member. The interpreter's host
runs every routine through `crate::decimal_float` (`host/decimal.rs`).

libgcc keeps a decimal rounding mode and exception flags for these
routines, which programs reach through `__dfp_set_round`, `__dfp_get_round`,
`__dfp_clear_except`, `__dfp_test_except` and `__dfp_raise_except` (GCC's
`gcc.dg/dfp` tests do). The interpreter's host keeps the same state
(2026-12-11): each routine rounds in the stored mode and raises libgcc's
flags (`decimal_float::Environment`), and a test compares every routine,
result and flags, with the host's libgcc in all five modes. A mode number
libgcc does not define is stored and read back, as libgcc does, and a
routine that would round in it stops the program by name, since libgcc's
would read past its tables. The routine calls are opaque to the bcc
optimizer, which keeps them where and as often as the program makes them,
so no rounding moves across a mode change; operations on constants fold in
the default mode, as GCC folds them. `<fenv.h>`'s binary environment
(`fesetround`, `fetestexcept`, …) is a separate one, which the interpreter
keeps beside the decimal one since 2026-12-14 (a program may change both);
C23's `fe_dec_setround` and `fe_dec_getround`, which glibc does not
define, are refused by name.

Every truth test of a decimal value (`!`, conditions, `?:`, `&&`, `||`,
`_Bool`) goes through `FunctionLowerer::truth`, which calls `__bid_ne*2`
against 0E0. A `_Float16` excess converts to a decimal type from its
`float` value, as GCC converts it, and a GNU complex integer through its
real part. A cast between a binary and a decimal floating type whose value
converts on is dropped where GCC's folder drops it
(`note_dropped_casts`; language-standards.md, "Decimal floating types").
Because a carrier is an ordinary binary floating IR type, a path that forgot
to ask `FunctionLowerer::decimal` would build a binary floating instruction
that verifies and computes the wrong value; debug builds record every
decimal operand's value (`decimal_carriers`) and `fcmp`, `fadd` through
`frem`, `fpext`, `fptrunc`, `fptosi` and `fptoui` panic on one.

GCC's decimal builtins (2026-12-11; `lowering/builtins/decimal.rs`) read
the encoding: the value is stored and the word holding the sign and the
combination field loaded (the high word of a `_Decimal128`), and the six
bits below the sign tell an infinity (`11110x`), a quiet NaN (`111110`) and
a signaling one (`111111`). `isnan`, `isinf`, `isinf_sign`, `isfinite`,
`issignaling`, `signbit` and `fabs` are bit operations on it; GCC 13 calls
`__bid_unordsd2` for `isnan` and libgcc's `isinfd32` for
`__builtin_isinfd32`, which give the same answers. `isnormal` and
`fpclassify`, which GCC 13 cannot compile for a decimal operand, read the
zero and least-normal tests from the coefficient and exponent fields too,
where libgcc's comparisons would raise the invalid exception for a
signaling NaN (C23 §F.3 paragraph 6): a non-canonical coefficient reads as
zero, and `c × 10^(E - bias)` is below `10^emin` when `c < 10^(p - 1 - E)`. `signbit` gives what GCC's code gives: the sign bit in place for
a `_Decimal32` (`INT_MIN`), 1 for the wider formats.

A `__builtin_tgmath` call reaches lowering as a call of the function it
selected, with the arguments past the functions (`CallFacts::selected`): an
ordinary call, or a selected builtin's own lowering; the call's own operand
count is that of its retained arguments, not its syntax.

The carrier types make the calling convention GCC's without ABI changes:
the x86-64 psABI classes `_Decimal32` and `_Decimal64` SSE and `_Decimal128`
SSE then SSEUP, as it classes `float`, `double` and `__float128` (§3.2.3),
in registers, records, results and `va_arg`, so ABI lowering classifies the
carriers and every back end passes them as GCC does. An ABI test links
gcc-compiled and bcc-compiled halves of a program that pass decimal values,
records holding them (in SSE registers, mixed with `float`, and in memory)
and variadic decimal arguments both ways, on the LLVM and native back ends.

## GCC hardbool types (2026-12-12)

A value of a GCC `hardbool` type (`semantic-analysis.md`, "GCC hardbool
types") is lowered as the integer pattern of its compatible integer type
(`Repr::Int`), which is what its object stores (`lowering/hardbool.rs`):

- **Reads.** Semantic analysis converts every hardbool operand's value to
  `_Bool`, and every reader that reads a place itself (GNU `?:`, a C2y
  selection header object, a variable length array's bound, a member of a
  structure value) goes through `hardbool_truth` too. The conversion compares the pattern with the type's true and
  false patterns (`icmp eq`), traps when neither matches (`trap_if`: a
  branch to a block of its own that holds `trap` and ends `unreachable`),
  and yields the comparison with the true pattern as a truth. A bit-field
  read compares with the patterns cut to the field's width and extended as
  the read extends it. The load itself carries no range assumption, so no
  pass deduces a value before the check.
- **Writes.** A conversion to a hardbool type takes its operand's truth and
  selects the true or false pattern (`select`, or a constant for a constant
  truth); a bit-field store keeps the low bits as for any integer. A folded
  constant of a hardbool type is its truth, which lowering, static
  initializers and `initializers/bss.rs` turn into the pattern.
- **Optimizer.** The check is ordinary IR: `trap` has an effect no pass
  removes, and the compare-and-branch folds only when the pattern is known,
  as after a store of a selected pattern. `--emit=ir --opt=bcc` keeps the
  trap of a function that reads a hardbool object through a pointer
  (`tests/integration/hardbool.rs`).

## Signaling floating comparisons (2026-12-12)

IEC 60559 has two kinds of comparison: a signaling one raises the invalid
exception for any NaN operand, a quiet one only for a signaling NaN. C's
relational operators `<`, `<=`, `>` and `>=` are the signaling ones, and
`==`, `!=` and the comparison macros (`isless`, `isgreater`, …,
`isunordered`) the quiet ones (C99 §7.12.14p1, p. 240; §F.3p1, p. 446;
IEEE 754-2008 §5.11). An `fcmp` with the `signaling` flag
(`InstFlags::SIGNALING`, `fcmp.f64 signaling olt v0, v1`) is a signaling
comparison; its result is the same as the quiet one's.

**Who signals.** Lowering (`FunctionLowerer::operator_fcmp`) sets the flag on
a relational operator's comparison, of a scalar or a GNU vector lane, where
`Unit::signaling_compares` (`lowering/module_items.rs`) holds:

- under the GCC identity always, as GCC compiles `<` to `comiss`/`comisd`,
  x87 `fcomip` or `__lttf2` at every level, also under `-fno-trapping-math`
  and `-ffast-math`, and `==`, `!=` and the macros to `ucomis*`, `fucomip`,
  `__eqtf2` and `__unordtf2` (GCC 13.3 at `-O0` and `-O2` on `float`,
  `double`, `long double`, `__float128` and `_Float16`, which it compares in
  `float`). C23's `iseqsig` is a signaling `oeq` there too;
- under the Clang identity (the default), clang-cl, MSVC and TCC only in a
  module whose floating environment is observable (`#pragma STDC FENV_ACCESS
  ON`, `-ftrapping-math` given, `-fsignaling-nans`), where Clang's strict
  exception behavior emits `llvm.experimental.constrained.fcmps` for `<`.
  Elsewhere Clang emits a plain, quiet `fcmp`, and so does bcc.

A comparison folded at translation time (a static initializer, a constant
expression, a comparison semantic analysis decides) raises nothing, as in
GCC and Clang. The decimal types compare through libgcc's routines, which
keep their own environment, unchanged.

**Optimizer.** Without `FENV_ACCESS`, the program cannot count on the flags
(C99 §7.6.1p2), and GCC under its default `-ftrapping-math` treats an
ordered comparison only as an operation that may trap: it removes an unused
one, folds one with constant or NaN operands, merges two equal ones and
combines `x < y || x > y` into one signaling `ltgt`, but runs none where the
program did not. bcc's passes follow the same rule:

- `dce` removes an unused signaling comparison, `combine` decides one from
  constants, `gvn` merges two equal ones (the key includes the flag, so a
  quiet and a signaling comparison stay apart), and `combine`'s pair rule
  gives the comparison that replaces two the flag if either had it (both
  ran); `!(x < y)` is a signaling `uge`.
- `licm` does not hoist a signaling comparison out of a loop that may not
  run it, and `simplify-cfg` neither forms a select nor merges a branch arm
  (`FoldBranchToCommonDest`) that would evaluate one on a path that skipped
  it (`Draft::raises_where_moved`), unless the branch condition is itself a
  signaling comparison of each of its operands that is not a constant
  number, computed in the branching block with no call, inline assembly,
  intrinsic or other effect but a load or store after it, which has
  already raised the exception for a NaN that nothing can have cleared
  (`Draft::signals_for`; a `feclearexcept` between them would otherwise see
  an exception raised after it that the program never raised): `x < y && x > y` still folds to `false` and
  `x < y || x > y` to one signaling `one`, as in GCC, and
  `x < 0.24 || x > 0.26` becomes a select, while `b && x < 1.0` keeps its
  branch, as GCC's code does.
- `known-bits` makes a signaling comparison quiet where neither operand
  can be a NaN (`known_bits::quiet`), and the other passes then fold,
  speculate and merge it like any quiet one: `isunordered (x, y) || x >= y
  || x < y` folds to true and `isunordered (x, y) || x < y` becomes one
  quiet `ult`, as in GCC. See "Ordered operands" below.
- Under `-fno-trapping-math` or `-ffinite-math-only`
  (`Module::signaling_compares_trap`), a signaling comparison moves freely,
  as GCC's does, though the flag stays and the native back end still emits
  `comisd`.
- In a module whose floating environment is observable, every comparison
  stays pinned as before ([The floating environment](#the-optimizer)).

**Ordered operands.** A signaling comparison differs from the quiet one
of the same condition only in raising the invalid exception when an
operand is a quiet NaN; for operands that are both numbers (finite or
infinite) neither raises anything and both give the same result (IEEE
754-2008 §5.11; C99 §F.3p1, p. 446). A signaling NaN is a NaN, so "neither operand
is a NaN" excludes it too, and for it both forms raise anyway. So where
neither operand can be a NaN, the signaling comparison and the quiet one
are the same operation, and replacing one by the other is sound for every
later transformation: it may be removed, merged, speculated or if-converted
as a quiet comparison is, because no execution of it, here or on any other
path, can raise. `known-bits` walks the dominator tree and records the
values that are not NaNs:

- both operands of a floating comparison below an edge its result takes
  only for ordered operands: the true edge of an ordered condition (`ord`,
  `oeq`, `olt`, `one`, …) and the false edge of an unordered one (`uno`,
  `ult`, `une`, …), whether the comparison is quiet (`isunordered`,
  `isless`) or signaling (a `<` the program ran). The branch is taken only
  if the result is not poison (branching on poison is undefined), and an
  unordered relation means that one operand is a NaN, so on that edge
  neither is. The fact holds in the blocks the edge dominates, which a
  single-predecessor edge from the immediate dominator gives, as for
  `known-bits`' integer facts; it is a fact about SSA values, so a value
  computed from an operand (`x + 1`) has none, and siblings, joins and the
  other edge (`uno` true, `olt` false) get none;
- numeric constants of the interchange formats (`f16`, `bf16`, `f32`,
  `f64`, `f128`);
- the results of `sitofp` and `uitofp`, which round an integer to a finite
  value or an infinity (C99 §6.3.1.4p2, pp. 43-44; §F.3p1, p. 445).

A signaling `fcmp` both of whose operands are among them loses its flag
(`known_bits::quiet`), one rewrite each, while traps are kept; elsewhere
the flag does not restrict the passes, and in a module whose floating
environment is observable every comparison stays pinned anyway, so the
flag is left there. This differs from the guard rule above
(`Draft::signals_for`): there a signaling comparison of the same operands
has already run and raised what the moved one would, so nothing new is
raised only if no call, inline assembly or other effect between them can
clear or read the flags, and the guard must be in the branching block.
Here no exception can occur at all, so no barrier is needed and the fact
reaches every block the edge dominates.
The rule restores the fold of `isunordered (x, y) || x >= y || x < y` that
GCC's `ieee/compare-fp-3` relies on, the one regression of the
[2026-12-12 torture survey](docs/research/gcc-torture-execute-linux-2026-12-12.md#regression);
the [2026-12-14 survey](docs/research/gcc-torture-execute-linux-2026-12-14.md) passes it in all six
arms under the GCC identity, without the `.x` file's `-fno-trapping-math`.

GCC's dominator and value-range passes fold `x > +Inf` to `false` at
`-O2`, losing the exception that its `torture/inf-compare-*` tests expect
(they turn those passes off). bcc folds it only where the comparison may
be removed (`Draft::raises_where_moved`): a quiet one, or a signaling one
under `-fno-trapping-math` or `-ffinite-math-only`, as GCC's
`ieee/fp-cmp-7` asks. `combine` decides a comparison with an infinity of
an interchange format from the relations left (`compare::beyond_infinity`):
nothing is greater than +Inf or less than -Inf, so `x > +Inf` and
`x < -Inf` are false and `!(x > +Inf)` true for every `x`, a NaN included;
`x <= +Inf` and `x >= -Inf` become `fcmp ord x, x` and their negations
`fcmp uno x, x`, keeping the signaling flag, since a comparison of `x`
with itself raises for exactly the operands the original raises for, so
those two rewrites apply with traps kept too. Without bcc's optimizer an unused relational comparison
(`(void) (x < y)`) still runs, where GCC's front end drops it.

**Back ends.**

- *Native.* A signaling `fcmp` of `f32` or `f64` is `comiss`/`comisd`, which
  sets ZF, PF and CF exactly as `ucomis*` does and costs the same (Intel SDM
  Vol. 2, COMISD), and of `f80` `fcomip` instead of `fucomip` (FCOMI). For
  `f128`, `__lttf2`, `__letf2`, `__gttf2` and `__getf2` already raise the
  invalid exception for any NaN (libgcc `soft-fp`), so a signaling ordering
  condition calls the same routine; a signaling `oeq`, `une`, `ueq` or `one`
  calls `__letf2` where the quiet one calls `__eqtf2` or `__netf2` (both
  return zero exactly for equal operands), and a signaling `ord` or `uno`
  also calls `__letf2` for its exception. A quiet ordering condition of
  `f128` still calls the ordering routine, as LLVM's code does; the
  comparison macros replace a NaN operand by zero first
  (`lowering/builtins/floating.rs`). compiler-rt's routines raise nothing.
- *LLVM.* A plain `fcmp` is quiet, and LLVM takes it to raise nothing. A
  signaling `fcmp` becomes `llvm.experimental.constrained.fcmps` with
  `fpexcept.maytrap` while traps are kept: LLVM 23 selects `comisd` or
  `fcompi` for it at every level, does not speculate it, and still removes
  an unused one and folds one of constants, which is GCC's rule. The
  function is not made `strictfp` and its other operations stay ordinary,
  so the rest of the function optimizes as before (`select` of
  `fcmps olt` still becomes `minss`); LangRef asks that every operation of a
  function that uses a constrained intrinsic be constrained, which only
  orders the constrained ones among themselves, and LLVM's verifier
  accepts the mix. This is what Clang's `-ffp-exception-behavior=maytrap`
  asks of the comparison, without making the whole function strict. In a
  module whose floating environment is observable (`FENV_ACCESS ON`,
  `-ftrapping-math` given, `-fsignaling-nans`; `strictfp` functions) it is
  `constrained.fcmps` with `fpexcept.strict`, and a quiet one
  `constrained.fcmp`, also under `-fno-trapping-math`: LLVM may then neither
  remove nor move either, as bcc's optimizer does not, and the native back
  end runs what it leaves. LLVM 23 computes a
  binary128 `oeq`, `une`, `ueq`, `one`, `ord` or `uno` with libgcc's quiet
  routines even for `constrained.fcmps`, so a signaling one is the `and` or
  `or` of two ordering `fcmps`, which call the signaling ones (`oeq` is
  `ole` and `oge`, `ord` is `ole` or `ogt`). Elsewhere, under
  `-fno-trapping-math` or `-ffinite-math-only`, and for `bf16`, it is a
  plain `fcmp`.
- *Interpreter.* Where the interpreter keeps the program's environment
  (a program that can see it; see
  [Dynamic rounding modes](#dynamic-rounding-modes-2026-12-14)), a
  signaling comparison raises "invalid" for a quiet NaN and a quiet one
  only for a signaling NaN; elsewhere the flag changes nothing.
- *WebAssembly.* WebAssembly has no exception flags; the flag is ignored.

The GCC tests `torture/inf-compare-1` to `-4` (and their `float` forms),
`torture/pr52451`, `pr91323` and `pr93133` pass under the GCC identity on
both back ends, with and without bcc's optimizer and at `--llvm-opt=O2`;
under the Clang identity they fail as Clang's do.
`tests/integration/signaling_compares.rs` checks the IR flag, the optimizer
rule, the instructions per operator and type, and the flags a program reads
at run time, and that the shapes of GCC's `ieee/compare-fp-3.c` fold under
both identities while the quieted comparisons raise nothing for a NaN.

## Dynamic rounding modes (2026-12-14)

C lets a program change the rounding mode and read the exception flags
where the floating environment is accessible: `#pragma STDC FENV_ACCESS
ON` at file scope until the next such pragma, or at the start of a
compound statement until its end (C99 §7.6.1p2, p. 187), or, in GCC and
Clang, the whole unit under `-frounding-math`. There every floating
operation is evaluated at execution time, in the current mode, raising its
flags then; only what is evaluated during translation sees the default
modes: the initializer of an object with static or thread storage duration
and an expression a context requires to be constant (an array bound, a
`case`, `_Static_assert`, a bit-field width), which raise nothing (C99
§F.7.2-§F.7.5, pp. 448-450; §6.6p4 footnote 98). A floating constant
itself (`0.1`) is converted during translation, to nearest, by both
compilers.

**Front end.** The preprocessor keeps each pragma with its output-token
ordinal (`translation_phases/pragma_fenv.rs`), and the parser places it:
before the first item of the compound statement whose braces enclose it,
misplaced later in one (taken from the statement's start, so that the
program keeps the access it asked for), or at file scope
(`Parser::place_fenv_pragmas`, `Context::fenv_blocks`). Semantic analysis
tracks the state as it walks (`semantic_analysis/floating_environment.rs`):
the file-scope state at each external declaration, a compound statement's
own state until its end, and `-frounding-math` everywhere. Under the Clang
identities a pragma after a block's first item or inside a declaration is
refused as Clang refuses it; GCC ignores the pragma wherever it stands.

The software floating library the compiler folds with notes whether an
operation raised an exception (`float_parsing/soft`, `ExceptionWatch`):
inexact, overflow, underflow, invalid or division by zero, and so does an
inexact conversion of an integer, a rounding to `_Float16`, any binary128
operation (whose library keeps no flags) and a comparison that raises
"invalid". Where the environment is accessible and the expression is
evaluated at execution time (`Analyzer::dynamic_floating`), an operation
that raised one keeps no folded value (`Analyzer::drop_dynamic_value`), so
lowering emits it, and so does everything computed from it: `1.0 / 3.0`,
`(float) 0.1`, `0.1f + 0.2f`, `(double) 0x7fffffffffffffff` and `1.0 / 3.0
> 0.333`. That holds in every context a function evaluates at run time:
initializers of automatic objects and compound literals, arguments,
returns, subscripts, conditions, `switch`, bit-field stores and statement
expressions, and array bounds too, which the analyzer otherwise takes as
constant contexts: in a function or a parameter list
(`Analyzer::array_bound_typing`) a bound with such an operation is no
integer constant expression, so the array has variable length and the
bound is evaluated in the current mode (`int a[(int) (1.0 - 0x1p-54) +
1]` has one element rounding downward, and a definition evaluates its
parameters' bounds on entry), as GCC and Clang make it; a static object
may not have that type. `__builtin_constant_p` of such an expression is 0
without evaluating it, as in GCC (Clang 18's code evaluates the operand and
raises its flags), and `_Generic` does not evaluate its operand. An exact operation that
raises nothing still folds (`2.0 * 3.0`),
since its value and flags are those of every mode. This is the model of
both compilers: Clang's evaluator fails an inexact operation under dynamic
rounding or strict exceptions outside a constant context, and GCC's folder
keeps an inexact one under `-frounding-math`. Lowering's own folds follow
the unit (`Module::dynamic_rounding`): an integer converts to a floating
type as a constant only exactly, and GCC's constant conversions between
floating types (`saturation.rs`) only exactly. Decimal constants still
fold in the default decimal mode, as GCC folds them.

**Optimizer.** Nothing changes: in a module whose floating environment is
observable, `Draft::keeps_floating_environment` already pins every
floating arithmetic instruction, conversion and comparison where and as
often as the program runs it (see "The floating environment" above), and
calls (`fesetround`, `fetestexcept`, `rint`, `sqrt`) are opaque, so no
operation moves across one. `-frounding-math` now makes the module
observable. A unit whose environment is never accessible compiles as
before.

**LLVM back end.** In a module whose mode may change, the constrained
operations that round take `round.dynamic` (`Emitter::dynamic_rounding`)
where `-ftrapping-math` and `-fsignaling-nans` keep `round.tonearest`, as
Clang emits them under `FENV_ACCESS`, `-frounding-math` and
`-ffp-model=strict`; every function is `strictfp` and every call in it too,
so LLVM folds no inexact operation and moves none across a call. Two LLVM
23 folds remain that the strict semantics do not stop, and Clang 18 at
`-O2 -ffp-model=strict` makes both: its code generator folds a `strictfp`
call of a library function with a constant argument (`sqrt (1.1)`) to the
result to nearest, so every call in a strict function that is no intrinsic
is also `nobuiltin`; and it folds a constrained `fadd` or `fsub` whose exact
result is zero (`-0.0 - -0.0`, `1.5 - 1.5`) to `+0`, where rounding downward
gives `-0`, so where the mode may change one operand passes through an
empty `asm` (`BodyBuilder::opaque_operand`). The soft-float library
treats such a sum as depending on the mode too, so semantic analysis does
not fold it there. A module
with a `__bf16` value, which keeps LLVM's ordinary operations (LLVM 23
miscompiles `bf16` conversions in `strictfp` code), is refused by name
there, since LLVM would fold and move its operations as if rounding to
nearest.

**Native back end.** `float` and `double` compute with SSE under MXCSR and
`long double` with the x87 unit under its control word, both of which
`fesetround` sets, so the arithmetic, `cvtsi2sd`/`cvtsi2ss`, `cvtsd2ss`
and x87 stores to narrower formats round in the program's mode. Conversions
to integers truncate (`cvttsd2si`, `fisttp`-free x87 sequences with the
truncating control word), in every mode, as C requires. Conversions of
128-bit integers, `__float128` arithmetic and `_Float16` conversions call
libgcc's soft-float routines, which read the mode from MXCSR and raise
their flags (`FP_INIT_ROUNDMODE`, `__sfp_handle_exceptions`); the
differential's `--types` cases cover them (see "Software types in a
directed mode" below). `fma`,
`sqrt`, `rint`, `nearbyint`, `lrint` and the rest are calls of the C
library, which follows the mode where C asks (`rint`, `nearbyint`, `lrint`
and `llrint` use it; `round`, `floor`, `ceil` and `trunc` do not).

**Interpreter.** The interpreter keeps the program's environment
(`backend/interpreter/floating_environment.rs`) only for a program that can
see it: a module whose environment is observable, or one that calls a
`<fenv.h>` function. For such a program it runs each `float`, `double` and
x87 `long double` operation on the host processor's own unit with the
program's mode and flags installed, in one `asm!` block that loads the
program's MXCSR or x87 control word, runs the instruction, stores the
status and restores the host's register (`floating_environment/hardware.rs`);
the conversions of integers it has no instruction for round in software in
the program's mode (`software.rs`), the flags of a conversion to an integer
and of a comparison follow IEC 60559, and calls of the host's `float` and
`double` math functions and of `strtod`, `strtof` and `strtold` run with the
program's mode and flags installed, so glibc computes them as it does for
the native program. `printf`'s floating conversions round their last digit
in the program's mode, as glibc's `round_away` does. The `<fenv.h>`
functions (`host/fenv.rs`) use glibc's x86-64 constants and layouts
(`fenv_t` is the x87 environment `fnstenv` stores, then MXCSR; `fexcept_t`
an `unsigned short`; `FE_DFL_ENV` the pointer -1): `fegetround`,
`fesetround`, `feclearexcept`, `fetestexcept`, `feraiseexcept`,
`fesetexcept`, `fegetexceptflag`, `fesetexceptflag`, `fetestexceptflag`,
`fegetenv`, `fesetenv`, `feholdexcept`, `feupdateenv`, `fegetmode`,
`fesetmode`, `fegetexcept`, `fedisableexcept` and `feenableexcept` of no
exception. The x87 unit and SSE share one mode and one set of flags, as
every glibc function sets both and reads their union.

Why the processor rather than a software model: the native back end's code
runs on the same units, so the results and flags agree with it bit for bit,
NaN choices and the x87 unit's included, with no model to keep in step, and
glibc's math functions then compute in the program's mode as the native
program's do. The cost is one register load and store around each
operation, only for programs that can see their environment, and that the
host must be x86-64. Elsewhere (an AArch64 host, say) the environment is not
kept: a `<fenv.h>` function stops the program by name and says why ("which
the interpreter keeps only on an x86-64 host, computing with that
processor's floating unit; on this host it computes to nearest only",
`Unsupported::HostFloatingEnvironment`), as does a constant rounding mode
other than to nearest (`ConstantRounding`); a program that never changes
the mode computes to nearest, without flags, as on x86-64. The explorer's
WebAssembly build has no interpreter (it is part of the `native` feature):
the page runs the modules bcc's WebAssembly back end makes, whose WASI C
library has no `<fenv.h>`, and the explorer folds floating constants with
the same software library as the native compiler, so they depend on no
register of the browser's host; `scripts/wasm_explorer_smoke/run.mjs`
checks folds in the default mode and in constant ones, and the refusal of
a constant mode for WebAssembly. The compiler's own floating arithmetic never runs in the
program's mode: each block restores the host's registers, and every
compilation installs the default environment for its thread
(`util/host_floating.rs`, used by `with_compilation_stack`), so a library
caller's mode cannot leak into the interpreter's own arithmetic for a
program that does not see its environment, nor into any host arithmetic
of the compiler; its test runs a compilation from a thread set to round
upward.

What the interpreter computes in software it computes in the program's
mode, but does not report the flags of: `__float128` arithmetic and
conversions, `sqrtf128`, `rintf128`, `nearbyintf128` and the other
`__float128` functions but the text conversions, and `_Float16` and
`__bf16` conversions (see "Software types in a directed mode" below). What
it cannot compute in another mode it refuses by name in a mode other than
to nearest, and notes that it cannot report the flags after it: the x87
`long double` math functions whose result the mode changes (glibc's
algorithms on the x87 model, to nearest; `floorl`, `fmodl`, `frexpl` and the
others whose result no mode changes run on, and `rintl`, `nearbyintl`,
`lrintl` and `llrintl` round in the program's mode), `strtof128` and `strfromf128`,
the complex library routines, `scanf`'s floating conversions and the SSE
vector instructions. Reading the flags after either
(`fetestexcept`, `fegetexceptflag`, `fegetenv`, `feholdexcept`) stops the
program by name until it clears all flags or sets a new environment. A
request to trap (`feenableexcept` of an exception, `FE_NOMASK_ENV`, an
environment with an exception unmasked) stops it too, since the trap would
raise `SIGFPE`. Every name the math table and glibc's aliases resolve
(`lgammal_r`, `expf64x`, the `__builtin_` spellings) passes one guard keyed
on the precision it computes in and on whether the mode changes its result
(`host/math.rs`, `environment_guard`, `Operation::independent_of_mode`), and
a test walks the whole table and every alias spelling. `printf` raises
"invalid" for a signaling NaN, as glibc's NaN test does.

A signal handler starts in the initial environment (to nearest, no flag;
Linux's `fpu__clear_user_states`), and its return gives the interrupted
code its own environment back, which Linux saves in the signal frame and
`sigreturn` restores; a `longjmp` out of a handler keeps the handler's, as
on Linux, and `longjmp` restores no floating state otherwise either.
libgcc's decimal environment is a variable of the program's, which no
signal saves.

`FLT_ROUNDS` reads the mode under the Clang identities, which define it as
Clang's `<float.h>` does, `__builtin_flt_rounds()`: a `get_rounding` IR
operation, `llvm.get.rounding` on LLVM, the x87 control word (which
`fesetround` keeps equal to MXCSR's mode) on the native back end, the
program's mode in the interpreter, and 1 on WebAssembly. GCC's
`<float.h>` defines it as the constant 1, which does not follow a mode
`fesetround` sets, and GCC has no `__builtin_flt_rounds`, so the GCC
identity keeps both as GCC does.

**WebAssembly.** WebAssembly has one rounding mode and no flags, and bcc's
WASI C library has no `<fenv.h>`: a program that includes it does not
compile for wasm32, and `-frounding-math` changes nothing there, since the
mode can never change.

**Verification.** `scripts/rounding_differential.py` generates programs
whose cases each compute one operation (`+ - * /`, compound assignment and
the comparisons on `float`, `double` and `long double`; conversions among
them and from and to the integers of 8 to 64 bits; `fma`, `sqrt`, `rint`,
`nearbyint`, `lrint`, `llrint`, `round`, `floor`, `ceil`, `trunc`) on
operands of every class (exact, inexact, halfway, subnormal, overflowing,
underflowing, signed zeros, infinities, NaNs) in four contexts (a constant
expression in a function, variable operands, one of each, a static
initializer), and print the result's bits and the flags in each of the four
modes. On 2026-12-14, 24 programs (6 seeds, the pragma and the option, both
identities) gave 28,800 lines on which the interpreter with and without
bcc's optimizer, LLVM at `-O0`, at `-O2` with and without bcc's optimizer
and with `--llvm-codegen-only`, and the native back end with and without
bcc's optimizer all agree. Against the references, 28,156 lines match both
`gcc -frounding-math` and `clang -ffp-model=strict`; 204 match Clang only
(GCC folds a constant conversion to an integer, raising no "inexact",
which C leaves unspecified, §F.4) and 260 match Clang where GCC's `-O0`
and `-O2` disagree with each other; 164 match GCC only and 16 neither: a
relational comparison with a NaN under `-frounding-math` alone, which is
quiet under the Clang identity as in Clang (whose `-ffp-model=strict`
makes exceptions strict too) and signaling under GCC's. For programs that
never make the environment accessible, `--opt=bcc` IR and native assembly
are byte for byte those of `main` on the lowering and program fixtures and
every eighth torture test (1,528 outputs, both identities), and the
compile time is unchanged within noise.

**Options.** `-frounding-math` and `-fno-rounding-math` under every
identity and personality, `-ffast-math` turning it off (GCC's
`-fno-fast-math` restoring it where it cancels that `-ffast-math`), Clang's
`-ffp-model=strict` and MSVC's `/fp:strict`; see language-standards.md.

## Constant rounding modes (2026-12-14)

C23's `#pragma STDC FENV_ROUND direction` names a constant rounding mode
for the floating operators, the implicit conversions, the floating
constants and the `<math.h>`, `<stdlib.h>` and `<stdio.h>` functions of its
Table 7.1 called by their standard names, in its scope: at file scope until
the next such pragma, at the start of a compound statement until its end;
`FE_DYNAMIC` gives the dynamic mode back (C23 §7.6.2p2-4, pp. 213-214;
PDF pp. 226-227). A function the scope calls, and `fegetround`, see only
the dynamic mode. GCC 14 does not implement the pragma: it ignores it with
`-Wunknown-pragmas`'s "ignoring '#pragma STDC FENV_ROUND'", and so does bcc
under the GCC identity. Clang 23.1.5 implements part of it, and bcc's Clang
identities follow that part.

**What Clang 23 does.** It reads the direction macro-replaced (so a
program that includes glibc's `<fenv.h>`, where `FE_UPWARD` is `0x800`,
gets "expected identifier in '#pragma FENV_ROUND' - ignored"
[-Wignored-pragmas] and no constant mode), takes `FE_DOWNWARD`,
`FE_TONEAREST`, `FE_TONEARESTFROMZERO`, `FE_TOWARDZERO`, `FE_UPWARD` and
`FE_DYNAMIC`, reports "invalid or unsupported rounding mode" and "extra
tokens at end of" for others, refuses a misplaced one ("can only appear at
file scope or at the start of a compound statement"), and warns "pragma
STDC FENV_ROUND is not supported" [-Wunknown-pragmas] for every pragma it
takes. In the scope it folds static initializers and converts floating
constants in the mode (`double x = 1.0 / 3.0;` upward is
`0x1.5555555555556p-2`, `0.1` downward `0x1.9999999999999p-4`), makes an
array bound whose operation is inexact variable length, and marks each
operator, conversion to a floating type, and each call it turns into a
constrained intrinsic that takes a rounding mode (`fma`, `rint` and
`nearbyint`; under `-fno-math-errno` also `sqrt`, `pow`, `sin`, `cos`,
`tan`, `asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `exp`,
`exp2`, `log`, `log10`, `log2`, `lrint` and `llrint`) with the static
mode (`round.upward`). It never installs the mode: LLVM's static rounding
argument tells the optimizer which mode is current, it does not set it
(LLVM Language Reference, "Constrained Floating-Point Intrinsics"), and
x86 has no per-instruction mode, so Clang's code computes those operations
in the dynamic mode unless LLVM folds them (`1.0 / 3.0` upward in a function
is `0x1.5555555555555p-2` at `-O0` and `0x1.5555555555556p-2` at `-O2`).
Comparisons, conversions to integers, `floor` and the rest are unaffected,
as they round no value. `__builtin_flt_rounds` still reads the dynamic
mode.

**What bcc does.** The front end, semantic analysis and the operations it
marks are Clang's; the code computes in the mode, which is what Clang's IR
claims and what C23 asks. bcc keeps Clang's warning (it is what a program
built with `-Werror` sees under the identity) with a label that says bcc
computes in the mode. `FE_TONEARESTFROMZERO`, which no target bcc compiles
for can compute in, is refused by name ("rounding to nearest with ties away
from zero is not supported"); Clang takes it and computes in the dynamic
mode.

- *Front end.* `preprocessing/directives/pragma.rs` (`pragma_fenv_round`)
  replaces the direction's macros and reports as Clang does, at the places
  Clang reports (a replaced direction where the macro was used). The pragma
  joins the `FENV_ACCESS` pragmas (`pragma_fenv.rs`, `FenvPragmaKind`),
  which the parser places at file scope or at the start of a compound
  statement (`FenvBlock::round`) and semantic analysis refuses elsewhere
  under the Clang identities.
- *Semantic analysis* (`semantic_analysis/floating_environment.rs`) tracks
  the direction like the access. Where it names a mode other than to
  nearest, a floating operation evaluated at execution time folds only
  exactly, as under `FENV_ACCESS`, and runs at execution time in the mode;
  what is evaluated during translation (a static initializer, a constant
  context, a `constexpr` initializer, a floating constant of a standard
  type, re-read from its spelling, or from the text of the tokens `##`
  pasted) is computed by the software floating library in the mode
  (`float_parsing::RoundingScope`: `round` rounds in the installed
  direction, an overflow toward zero gives the greatest finite value, an
  exact zero sum is `-0` downward). The conversion of a static
  initializer to its object's format, which lowering computes, rounds in
  the mode the initializer was analysed in (`Context::fenv_initializers`,
  `stored_float_bits`, `stored_binary128_bits`, `stored_integer_float_bits`),
  from every floating type and integers of up to 128 bits, through the
  binary128 and x87 rounding cores, which take the direction too; a sweep
  of every source and destination type among the standard types,
  `__float128`, `_Float16`, `__bf16` and the integers under each directed
  mode (157 initializers each) gives Clang 23.1.5's bits. An operation
  semantic analysis folds only to nearest (`__float128`, `_Float16` and
  `__bf16` arithmetic, a `_BitInt` wider than 128 bits) is refused by name
  during translation ("bcc cannot evaluate this constant in the rounding
  mode '#pragma STDC FENV_ROUND' sets"). After a pragma naming a mode
  other than to nearest, the range diagnostic of a standard floating
  constant waits for semantic analysis, which gives it for the value in
  the mode it converts in (`Context::deferred_float_ranges`): upward,
  `1e-500` is the least subnormal, with no warning, as in Clang.
- *Lowering* (`lowering/static_rounding.rs`) brackets each instruction that
  rounds in the scope (`fadd`, `fsub`, `fmul`, `fdiv`, `fptrunc`,
  `sitofp`, `uitofp`), the call of libgcc's routine that computes a
  complex `*` or `/` (`__muldc3` and its relatives, which compute in the
  mode installed), and each call of Clang's functions above by their
  standard or `__builtin_` name (not under `-fno-builtin` for the plain
  name); such a library call never unwinds, so under `-fexceptions` it
  gets no `try`. Only the C library's function is bracketed: one whose `__asm__`
  label names another symbol, as Clang 23 calls it plainly, or one this
  unit defines is the program's, which runs in the dynamic mode (C23
  §7.6.2p4), so a `longjmp` out of it cannot leave the constant mode
  installed:

  ```text
  v1 = save_rounding
  v2 = iconst.i32 2
  set_rounding v2
  v3 = fdiv.f64 v0, v4
  restore_rounding v1
  ```

  `set_rounding` installs a mode numbered as `FLT_ROUNDS` numbers it, like
  `llvm.set.rounding`; `save_rounding` and `restore_rounding` save and give
  back the dynamic state in a back end's own encoding. They write the
  floating environment, so no pass removes or moves them or a floating
  operation across them. The dynamic mode
  comes back after every operation, so every exit from the scope (`goto`,
  `break`, `return`, `longjmp`) leaves with it, a call in the scope runs in
  it, and a call that changes it changes what the next bracket restores;
  this is C23's own note (§7.6.2p5) with one bracket per operation. A
  bracketed call cannot end the function, since the restore follows it:
  `musttail` on one is refused by name ("a `musttail` call of a function
  computed in the constant rounding mode"), where Clang 23 drops the
  marker, and the tail-call pass never marks one `tail`. `FE_TONEAREST` is bracketed too, since
  under `FENV_ACCESS` the dynamic mode may be another. The unit's
  floating environment is observable (`Module::floating_environment_access`
  and `dynamic_rounding`), so the optimizer keeps every operation as for
  `FENV_ACCESS` and lowering folds no inexact conversion.
- *LLVM:* `llvm.set.rounding` and `llvm.get.rounding` around the
  constrained operation, which takes `round.dynamic` as everywhere in such
  a module. LLVM keeps one mode, so a state a program split between the x87
  control word and MXCSR with inline assembly comes back as the x87 one.
  In a module whose environment is observable the math functions are not
  declared `memory(none)` under `-fno-math-errno` (`symbols.rs`,
  `math_without_errno`): they read the mode and raise flags, so LLVM must
  neither remove an unused call nor move one out of its bracket or across
  `fesetround`; this holds under `FENV_ACCESS` alone too. bcc's own
  optimizer treats every call as writing memory. *Native:* `set_rounding`
  stores the x87 control word and MXCSR, replaces their rounding fields
  (bits 10-11 and 13-14) and loads them (`isel/x87.rs`,
  `Selector::set_rounding`, with `stmxcsr` and `ldmxcsr`, `MInst::Mxcsr`),
  as glibc's `fesetround` does, and `save_rounding` and `restore_rounding`
  keep the two fields apart; libgcc's soft-float routines read MXCSR, so
  `__float128` operations follow the mode.
  *Interpreter:* `set_rounding` sets the kept environment's mode, which the
  host-FPU path computes in (`floating_environment::set_flt_rounds`); where
  the environment is not kept (a host other than x86-64, the explorer's
  WebAssembly build) only to nearest can be installed, and another mode
  stops the program by name; `save_rounding` and `restore_rounding` save
  its one mode. `rintl`, `nearbyintl`, `lrintl` and `llrintl` round to an
  integer in the program's mode on the x87 model. What the interpreter
  refuses in a mode other than to nearest it refuses in a constant one as
  in a dynamic one.
  *WebAssembly:* rounds to nearest only; a constant mode other than to
  nearest is refused by name at compile time ("a constant rounding mode
  other than to nearest (#pragma STDC FENV_ROUND); WebAssembly rounds to
  nearest only").

**What the program reads.** In a constant mode's scope the program still
sees the dynamic environment. `fegetround` returns "the current dynamic
rounding direction" (C23 §7.6.5.2p3, p. 218; PDF p. 231), and is no
function of Table 7.1. `FLT_ROUNDS` "characterizes" the rounding of
addition and "reflects any execution-time change of rounding mode through
the function `fesetround`" (C23 §5.2.5.3.3p23, p. 25; PDF p. 38), which
leaves open whether a constant mode shows; Clang 23 reads the dynamic
mode (`llvm.get.rounding`, under `-ffp-model=strict` as without), and so
does bcc under the Clang identities, where `FLT_ROUNDS` is
`__builtin_flt_rounds()`; GCC's `FLT_ROUNDS` is the constant 1 and its
identity ignores the pragma. The flags the bracketed operations raise are
the program's, as any operation's. `FENV_ACCESS` and `-frounding-math`
change none of this: they decide whether an inexact constant expression
is evaluated at execution time, which in a constant mode other than to
nearest it is anyway; with either, `FE_DYNAMIC` evaluates in the dynamic
mode, and without them in the default one (C23 §7.6.2p3), as the unit's
other operations. A unit with a constant mode is observable as a whole,
so its flags are kept even where `FENV_ACCESS` is off. Under the Clang
identity, `1.0 / 3.0` upward reads `0x1.5555555555556p-2`, "inexact",
`fegetround () == 0` and `FLT_ROUNDS == 1` after `fesetround
(FE_TONEAREST)`, and `0x1.5555555555556p-2`, "inexact", `0xc00` and 0
after `fesetround (FE_TOWARDZERO)`; Clang's own code gives
`0x1.5555555555555p-2` with the same reads at `-O0` (its operation in the
dynamic mode), and at `-O2 -frounding-math` the upward quotient folded,
raising nothing.

**Tests.** `tests/integration/fenv_round.rs` pins Clang's diagnostics and
GCC's warning, the brackets and Clang's call set (with `-fno-math-errno`
and `-fno-builtin`), the constants folded in the mode (static
initializers, their implicit conversions, floating constants, an array
bound), the refusals, and a program run on all seven arms: each direction,
`FE_DYNAMIC` nested in a constant scope, `fegetround` and `FLT_ROUNDS`
inside one (the dynamic mode), `rint`, `long double`, a `break` out of a
scope and the dynamic mode restored; and the reads above under both
identities, with `FENV_ACCESS` and with `-frounding-math`. `ir/tests/rounding.rs` covers the
instruction's text, verifier and LLVM form. `scripts/rounding_differential.py
--access round` generates programs whose cases each start with a pragma of
a random direction, under `FENV_ACCESS`, and compares bcc's arms with an
emulation of the constant mode built by GCC and Clang.

**Verification.** On 2026-12-14, `--access round,pragma,option --extended`
for 6 seeds of 300 cases under both identities (36 programs, 43,200 lines)
gave no disagreement among bcc's eight arms. Of the 7,200 `round` lines
under the Clang identity, 6,537 match both emulations, 182 Clang's only,
277 Clang's where GCC's levels disagree and 176 GCC's only (the categories
of the dynamic-mode run above: a constant conversion to an integer that
GCC and bcc fold raising nothing, and GCC's `-frounding-math` gaps); 28
match neither, each an inexact decimal constant (`0.1`), which C23 and
Clang convert in the constant mode and C23's emulation cannot. Clang's own
build of the pragma programs (`clang-pragma-O0`) differs from bcc on 682
of the 7,200 lines, each an operation it computes in the dynamic mode.
Under the GCC identity, which ignores the pragma, the 7,200 lines match
its emulation, the program without the pragma, as in the dynamic run.

## Software types in a directed mode (2026-12-15)

The interpreter computes `__float128`, `_Float16` and `__bf16` in software
(`binary128`, `half_precision`, and the x87 module's rounding core they
narrow through), as libgcc's soft-float routines compute them, which read
the rounding mode from MXCSR (`FP_INIT_ROUNDMODE` in libgcc's
`config/i386/sfp-machine.h`) and so follow `fesetround` in compiled code.
Both rounding cores (`Binary128::rounded`, `x87::conversion::round`) round
in the direction the software floating library has installed
(`float_parsing::RoundingScope`, `SoftRounding::rounds_up`): to nearest
with ties to even, or a directed mode, an overflow toward zero giving the
greatest finite value; an exact zero sum of opposite signs is `-0`
downward. Where the interpreter keeps the program's environment
(`floating_environment.rs`), each such operation and conversion runs with
the program's mode installed (`type_rounding`, `conversion_rounding`), as
do the `__float128` functions it implements (`rintf128` and
`nearbyintf128` round to an integer in the mode), so the values are
libgcc's and glibc's in every mode. Their flags are not modelled: reading
the flags after one stops the program by name, as before, until it clears
them. Still refused in a mode other than to nearest: `strtof128` and
`strfromf128` (their decimal rounding is computed to nearest), the x87
`long double` math functions whose result depends on the mode, the
complex routines, `scanf` and the SSE vector instructions. Semantic
analysis still refuses a `__float128`, `_Float16` or `__bf16` constant it
would fold in a constant rounding mode other than to nearest, since those
folds raise no flags it can tell an exact one by. The new cases also found
that lowering folded GCC's `_Float16` excess (`round_single`, `half.rs`)
to nearest where the mode may change; there an inexact one now rounds at
run time, and only an exact one folds.

**Verification.** `scripts/rounding_differential.py --types f128,f16[,bf16]`
adds cases in these types: the four operations and `sqrtf128`, compound
assignment, conversions to and from every other floating type and the
integers of 8 to 64 bits, and comparisons, on operands of every class,
printing 0 for their flags. The LLVM arms are left out of programs with
`__bf16`, which bcc refuses there by name (LLVM 23 miscompiles `bf16`
conversions in strict code). `tests/integration/rounding_math.rs`
(`software_types_compute_in_the_programs_mode`) pins a program's results in
the four modes on every arm, equal to GCC 13's. On 2026-12-15, with the
pinned Clang 23.1.5 as the Clang reference, `--types f128,f16 --access
pragma,option` for 6 seeds of 300 cases under both identities (24 programs,
28,800 lines) gave no disagreement among the eight arms; 28,304 lines match
both references, 140 Clang's only, 132 GCC's only, 208 Clang's where GCC's
levels disagree and 16 neither, the categories of the dynamic-mode run
above. With `bf16` too, 4 seeds (16 programs, 19,200 lines) gave no
disagreement among the interpreter and native arms; Clang 23 stops on
`__bf16` in strict code ("Do not know how to soft promote this operator's
operand"), so GCC is the only reference: 19,024 lines match it at both
levels, 112 fall where its `-O0` and `-O2` disagree, and 64 differ only in
the flags of a constant conversion to an integer that GCC folds raising
nothing.

## Sibling calls (2026-12-13)

A call that a `return` of its result, or of nothing, follows at once may
carry a tail-call marker, printed before its opcode as LLVM spells it:
`v3 = tail call @g(v2)` lets a back end make it a *sibling call*, which
reuses the caller's frame and returns straight to the caller's caller;
`musttail` requires one. Either marker promises what LLVM's `tail` does:
the callee accesses none of the caller's frame memory, which is gone when it
runs: no stack object, none of its variable arguments (a `va_list` points
into System V's register save and overflow areas or Win64's home area, which
the callee's frame takes over), and none of the structures it received by
value (whose copies are in its incoming argument area, which the callee's
stack arguments overwrite) (LLVM Language Reference, "call" instruction).
The verifier
checks the position: the next instruction is a `return` of the call's
result or of nothing, and for `musttail` exactly of what the call returns
(`TailCall`, `ir/instructions.rs`).

**Where markers come from.** Clang's `musttail` attribute
(`__attribute__((musttail))`, `[[clang::musttail]]`) on `return f (...);`,
which semantic analysis checks as Clang does (`statements/musttail.rs`;
`language-standards.md` lists the rules), marks the call `musttail`.
Lowering hands a structure, complex or wide result's object on (the
function's own parameter 0 is the call's), releases no variable length
array (the frame goes with the call, as Clang leaves its `stackrestore`
behind) and refuses a return that leaves a `cleanup` variable's scope
("cannot perform a tail call from this return statement", Clang's error).
GCC 14, whose identity bcc claims, has no `musttail`, so that identity marks
nothing. The optimizer's `optimizer::mark_tail_calls`
(`optimizer/tail_calls.rs`) marks `tail` every unmarked call in tail
position of a function whose frame stays private: no address into its frame
memory escapes (a `stack_addr`, a structure parameter received by value, or
a pointer computed from one, is used only as an address, a compared operand
or a structure argument the call copies), no `va_start` (as GCC, which keeps
`return vfprintf (stream, format, ap);` a call; Clang makes it a jump on
System V), no dynamic allocation, saved stack pointer, frame address or
untyped call, and no call that may return twice; not in a handler, a naked function or one
that preserves every register; and not when the result carries another
narrow-integer extension than the caller's. It runs after the always-inline
expansion and the object-size answers, before ABI lowering, under GCC's and
Clang's option `-foptimize-sibling-calls`: on by default whenever the bcc
optimizer runs (`--opt=bcc` or `-O1` and above), as GCC turns it on at `-O2`
and Clang whenever it optimizes; `-foptimize-sibling-calls` turns it on at
every level, `-fno-optimize-sibling-calls` off (a `musttail` call stays
one). Inlining makes a copied call ordinary, since its `return` becomes a
jump to the call site. A call returning a structure or union that a
`return` returns as it is (inside parentheses at most), in a function
returning that very type, takes the function's own result object as its
own, as Clang and GCC pass it on (`FunctionLowerer::returned_call`), so
nothing is copied after it and the call is in tail position: GCC at `-O2`
makes `return gp (x);` a jump, for register-class results and for
memory-class ones, whose caller forwards its own hidden result pointer. The
object is the caller's alone, since every call is given a fresh one, and
nothing reads it before the `return`, so the result is the same with or
without a marker. A call of another type, or whose result is converted or
copied, keeps its temporary; so do complex and wide bit-precise results.

**ABI lowering** keeps a marker where the lowered call still ends the
function: a register result's return area is handed on when the call
passes the caller's own area for the same registers, and an `sret` pointer
is the caller's own (from `musttail`, or from a returned structure call,
as above). A Win64 `__int128` result, which comes back through an
area the caller reads after the call, and a Win64 `__int128` or structure
larger than eight bytes, which it passes as the address of a copy in the
caller's frame, drop a `tail` marker and refuse a `musttail` call ("cannot
perform the tail call that 'musttail' requires: the target returns this
call's result through memory the caller must copy after the call", "...:
the target passes an argument as the address of a copy in the caller's
frame"). The optimizer leaves a call alone whose variadic structure
argument `va_arg` would read from the caller's copy.

**Native back end** (`isel/sibling.rs`, `MInst::TailCall`). The
arguments are placed as for a call, except that the stack arguments go to
the caller's own incoming argument area, where its caller put the caller's
(psABI §3.2.3: from `8(%rsp)` at entry; Win64: after the 32-byte home area):
every operand is in a register before the first store, and each `byval`
source is copied into the frame before any copy into the area, since it may
be one of those incoming arguments. The epilogue then runs, the stack
protector's check first, and ends in a jump: `jmp g@PLT` (or `jmp g` where
the symbol binds locally, `rex64 jmpq *__imp_g(%rip)` through a COFF import
stub), or for an indirect callee `jmpq *%r11` on System V and `rex64 jmpq
*%rax` on Win64, the registers no epilogue restores and no argument uses
(the guard's check then compares through `%r10` or `%rax`). `%al` is set for
a variadic System V callee, the static chain stays in `%r10`, and the CFI
around the epilogue is remembered and restored as around a `ret`. A marked
call stays an ordinary call (`tail`), or is refused by name (`musttail`,
"the native back end cannot make the tail call 'musttail' requires: ..."),
when the function is a handler, naked or preserves every register; the
function runs `va_start`; the callee may return twice; the callee takes more stack arguments than the
function received or one aligned above 16 bytes; an argument addresses the
function's frame (a stack slot or dynamic allocation, a structure the
function received by value or in a YMM register, other than a `byval`
source it passes on, and Win64's by-reference `long double`, `__float128`
and `__int128` among them); the result does not
come back as the function's own (another return area or `sret` pointer, an
x87 result the function does not return, another extension); or an
indirect call passes a static chain.

**LLVM back end** sets the call's tail-call kind (`tail` or `musttail`), as
Clang emits them; a tail call that hands its register result on returns it
as it is. LLVM's x86 code generator keeps a `tail` call that passes the
`sret` pointer as an ordinary call when it has already lowered a `ret` of
the same function (`getSRetReturnReg` in `X86ISelLoweringCall.cpp`), as in
a self-recursive function whose base case comes first; Clang's own
pipeline turns that recursion into a loop instead. A `musttail` call whose callee's lowered signature differs from
the caller's (types, variadic, chain, structure parameters) is refused by
name before LLVM's verifier would abort. LLVM's code generator makes the
`tail` ones sibling calls where it can, at every `--llvm-opt` level.

**Interpreter.** A marked call to a defined function takes the caller's
frame (`Machine::replace_frame`): the callee's `byval` copies are made from
the caller's objects, the caller's objects are freed, and the callee
returns to the caller's caller, so a chain of tail calls runs in constant
space (a register result's area handed on becomes the caller's
destination). A callee that reaches a freed object of the caller is stopped
as reading a freed object. A call with an argument that addresses the
caller's frame (other than a `byval` source), a caller with variable
arguments, and frames an untyped call or a signal's `abort` needs back, keep
an ordinary call for `tail`; a `musttail` call there is refused by name
("the interpreter stopped the program: ... a 'musttail' call whose argument
addresses the calling function's frame"), as the native back end refuses
it at compile time, while the LLVM back end makes the jump, as Clang does
after its `-Wreturn-stack-address` warning. Its objects are not on a machine stack, so the
GCC tests that compare stack addresses across a recursion still fail there.

**WebAssembly.** A `tail` call is an ordinary one. Under `-mtail-call`
(`CodeOptions::wasm_tail_call`, also `__wasm_tail_call__`), a `musttail`
call is the tail-call proposal's `return_call` or `return_call_indirect`
after the epilogue (`codegen/calls.rs`, `tail_call`). An `i128` or `f128`
result goes to the address the caller's own caller passed, as Clang
forwards it; a variadic list or a structure passed through the caller's
frame is refused by name (ABI lowering refuses the structure), which LLVM
refuses too, though Clang forwards a caller's own by-value parameter.
The inliner expands no `musttail` call site of a callee that makes
`musttail` calls, whose copies would be ordinary calls (on every target).
Without the option Clang does not know the attribute on WebAssembly, and
neither does bcc (`language-standards.md`, `musttail`), so a `musttail`
call reaches the back end only from textual IR, where it is refused.
`-mtail-call` and `-mno-tail-call` name a WebAssembly feature: other targets
refuse them as Clang does (2026-12-19).

**Testing.** `scripts/tail_call_differential.py` generates caller/callee
pairs (0 to 12 arguments of integer, floating, `long double`, `__int128`
and structure kinds, register and memory structure results, variadic and
indirect callees, more, fewer or as many stack arguments as the caller
received, callers with a variable length array, an address-taken local, an
over-aligned object or a guarded array, and `[[clang::musttail]]` where
Clang accepts it), builds each without sibling calls and on arms B0, B1
(also with `-fstack-protector-all`), A0 and A1 with them, and compares the
output and a canary of `main`'s frame; `--deep` adds a 1,000,000-deep
mutual `musttail` recursion with stack arguments under `ulimit -s 1024`.
On 2026-12-13 (dev-profile binary, seeds 1-60 with `--deep` and 1000-1299),
all 360 programs (92 of them with `musttail`) printed the reference's
output on all five arms; the native arms made 612 of the callers' calls
jumps and kept 468 as calls (the optimizer leaves those of a caller whose
local escapes or that allocates dynamically, and the native back end those
with more stack arguments than the caller received), and refused no
`musttail` call; the deep recursion completed on B0, B1, A0, A1 and B0 with
`-fstack-protector-all`, and crashes on the same stack as ordinary calls.
The GCC tests
`--family struct-result` generates callers that return a structure or
union call without `musttail` (register-class, mixed, memory-class, `long
double` and `_Complex` members, a union; directly, in parentheses, through
a typedef or a function pointer, self-recursively, with a callee that
reads the object its caller's result is assigned to, and a caller of
another tag with the same members, which must keep its temporary), checks
in the IR that exactly the callers of the same type forward their result
object, and that the host GCC's build prints the reference's output. On
2026-12-14 (dev-profile binary), seeds 1-200 of that family passed on all
five arms; 171 callers forwarded (the 29 others are the other-tag shape),
the host GCC agreed on all 200, and the native arms made 513 jumps and
kept 87 calls. Seeds 1-60 with `--deep` and 1000-1299 of the mixed family
passed on all five arms with 492 native jumps and 588 kept calls, 63 more
jumps than the same seeds before forwarding (all structure results) and
none fewer.
`sibcall-1`, `-2`, `-3`, `-4`, `-6`, `-9` and `-10` pass on A0, A1, B0 and
B1 when the runner passes `-foptimize-sibling-calls`; `sibcall-7` passes
with `-fno-optimize-sibling-calls` everywhere.

GNU extension: GCC manual, "Optimize Options", `-foptimize-sibling-calls`.
Clang extension: Clang Attributes Reference, `musttail`.

## Cleanups while unwinding: `-fexceptions` (2026-12-15)

Under `-fexceptions` a C frame runs the cleanups of its `cleanup` variables
when an exception or a forced unwind passes through it: glibc's
`pthread_cleanup_push` expands to such a variable when the compiler defines
`__EXCEPTIONS`, and `pthread_exit` and `pthread_cancel` unwind the thread
with `_Unwind_ForcedUnwind`. This is steps 1 to 3 of
[the design note](docs/design/c-exceptions.md), with the interpreter, and
since the second PR steps 4 and 5: the native back end's landing pads on
ELF ([below](#native-landing-pads-2026-12-15)) and
`-fnon-call-exceptions`.

**IR.** A call that may unwind is the last instruction of its block, which
ends in `try`:

```text
    v2 = call @may_unwind(v0)
    try block1(v2), unwind block2(v1)
block1(v3: i32):            ; the call returned v3
    ...
block2(v4: ptr):            ; the call unwound
    v5 = landing_pad        ; the `_Unwind_Exception *`
    call @cleanup(v4)
    resume v5               ; `_Unwind_Resume`
```

The design note's `invoke` would be one instruction holding the call and
both edges. bcc keeps the call an ordinary `call` or `call_indirect` and adds
the edges as a terminator of their own, because some forty places read calls
(ABI lowering's argument and result rewriting, the call graph, symbol
reachability, every back end's call sequence, the interpreter's frames) and
all of them keep working unchanged; only what reads terminators learns the
new one. The normal edge may pass the call's result, which is defined there
as any result is; the unwind edge's arguments are values defined before the
call. `try` fits the 16-byte record as `brif` does (two block calls);
`landing_pad` and `resume` are formats of their own, so every exhaustive
match names them. `Body::guarded_call` finds a block's guarded call. Before
ABI lowering nothing may come between the call and `try`; ABI lowering may
put the call's result unpacking there (none of it unwinds), which the LLVM
back end moves to the `invoke`'s normal destination. A landing block's
predecessors are all unwind edges, so its `landing_pad` maps onto LLVM's
`landingpad` one to one.

**Verifier.** Dominance is computed on a graph where each block ending in
`try` is two nodes, its head up to the guarded call and its tail from the
call on: the unwind edge leaves the head and the normal edge the tail, so a
value the call or a later instruction of the block defines is available
below the normal edge only (in its arguments, or in blocks the normal
destination dominates when it is the block's only way in), and the unwind
edge's arguments are used before the call.

**Optimizer.** Every pass works on functions with landing blocks; none
skips them. The draft keeps the guarded call in the block's instructions
and `Term::Try` for the edges, so passes that reason about calls see it
where it was:

- `inline` copies `try`, `landing_pad` and `resume` from a callee. At a
  call that a `try` guards, every call of the copy that may unwind ends its
  block with a `try` into the site's landing block, and each `resume` of the
  copy becomes a jump to where the site's landing block goes, with the
  exception object for its `landing_pad` (the landing block is first split
  into a `landing_pad` and a jump when it does more, as LLVM's inliner sends
  an inlined `resume` to the caller's landing pad). The copy's return ends
  the `try`: the call is gone. `always_inline` expansion shares this.
- `sccp` makes both edges of `try` executable once its block is; the call's
  result and `landing_pad` are overdefined.
- `dce` never removes a call or `landing_pad`; draft lowering turns a `try`
  whose call is gone into a `jump`.
- `simplify-cfg` threads the normal edge like any other; a landing block is
  never empty, so nothing threads through it, and no block is merged into a
  predecessor ending in `try`.
- `licm` makes no preheader for a landing block (unwind edges cannot be
  redirected), and neither it nor `gvn` moves or merges `landing_pad`, which
  is not pure.
- `gvn` sees the guarded call as the barrier it is, so a fact from before
  the call reaches neither edge; `promote` passes a promoted slot's value on
  the unwind edge as on any edge, the value before the call (nothing after
  it in the block); `sroa` sees the call's operands as it does any call's.
- `fold`, `combine` and `known-bits` decide no `try` and read no fact from
  its edges. The object-size and constant-query closures treat it like any
  terminator. `mark_tail_calls` never marks a guarded call, which a `try`
  rather than a `return` follows.

`optimizer/tests/unwind.rs` runs every pass alone and then the default
pipeline over a program whose cleanups record into a global and must exit
with the same status in the interpreter, and checks inlining into a guarded
call, `landing_pad`'s place, memory facts and promotion across the edges.

**Lowering** (`lowering/exceptions.rs`). With `-fexceptions`, a call
expression in the scope of a variable whose `cleanup` attribute calls a
function ends its block with `try`, unless the callee is declared `nothrow`
(glibc's `__THROW`), or, under Clang's rules, `const` or `pure`, by a
declaration before the call: semantic analysis records each direct call
made while no declaration so far said `nothrow`
(`SemanticTranslationUnit::unwinding_call`), so a `nothrow` that a later
redeclaration adds leaves the earlier calls guarded, as Clang guards them.
The function's IR flag `nothrow` (printed after `returns_twice`, set only
under `-fexceptions`) is its declarations' together: the inliner gives a
copied call of such a function no `try` at a guarded site, as lowering gives
its calls none, and the LLVM back end marks it `nounwind`, as Clang marks
`nothrow` functions and, under its rules, `const` and `pure` ones. GCC 13.3
and 14.2 make a call-site record for a `const` or `pure` callee and Clang
23 marks them `nounwind`; both make one for `leaf` and `returns_twice`
callees, and for every call through a pointer. Semantic analysis records
each expression's control region, so the innermost cleanup scope is found
from the call's. Each cleanup scope has one landing block, made when a call
in it first needs one, which jumps with the exception object to a block that
calls the scope's cleanup function and goes on to the next scope out, the
outermost resuming. A cleanup function's own call on a normal exit is
guarded by the scopes around it; on the unwinding path GCC guards it the
same way (its landing pad runs the outer cleanups and the new unwinding
goes on) and Clang with a landing block that calls `abort`, which bcc
follows per identity. The stack of variable length arrays and `alloca`
blocks needs no code on the unwinding path. Calls lowering makes for its
own operations get no edge. `-fexceptions` defines `__EXCEPTIONS` except on
the MSVC target, as both compilers do, and keeps every function's unwind
table (`cli/arguments.rs`). bcc embeds Clang 23's `<unwind.h>`, with the
`unwind_word` mode it uses.

**LLVM back end.** A guarded call is an `invoke`; the rest of its block
goes to a new block, the `invoke`'s normal destination, so phi operands of
the normal edge come from there and those of the unwind edge from the
`invoke`'s block. `landing_pad` is `landingpad { ptr, i32 } cleanup` and
its first field; `resume` rebuilds the pair with a zero selector, which a
cleanup-only `__gcc_personality_v0` never reads. A function with landing
blocks gets `personality ptr @__gcc_personality_v0` on ELF and
`@__gcc_personality_seh0` on MinGW, as Clang gives; the MSVC target, whose
Clang C code uses funclets (`cleanuppad`), and WebAssembly are refused by
name. No function is `nounwind` unless unwind tables are omitted, which
`-fexceptions` never lets happen.

**Interpreter** (`backend/interpreter/unwind.rs`). The machine runs the
Itanium base ABI's forced unwinding over its frames: `_Unwind_ForcedUnwind`
calls the program's stop function for each frame from its caller out
(`_UA_FORCE_UNWIND | _UA_CLEANUP_PHASE`), and a frame stopped at a guarded
call continues at its landing block, its `resume` starting the walk again
at its own frame as `_Unwind_Resume` does. After the entry function's frame
the stop function is called once more with `_UA_END_OF_STACK`, standing for
the C library's startup frames, so a program that unwinds past `main` sees
fewer frames than on the machine (four with glibc 2.39). A stop function
may end the unwind by `longjmp` or `exit`. `_Unwind_RaiseException` returns
`_URC_END_OF_STACK`, as libgcc does when only C frames are on the stack.
`_Unwind_DeleteException`, `_Unwind_GetCFA`, `_Unwind_GetIP` and
`_Unwind_GetIPInfo` are provided; unwinding past a frame a C library
function entered (an exit or signal handler, a `qsort` comparison) is
refused by name, and so are threads.

**WebAssembly back end.** A function with landing blocks is refused by
name (WebAssembly needs its exception-handling proposal, and Clang silently
drops the cleanups there); a unit without one compiles as before.

**Verification** (2026-12-15, dev-profile binary). `gcc.dg`'s
`cleanup-5.c`, `cleanup-12.c` and `cleanup-13.c` pass in the interpreter
with and without `--opt=bcc` and on A0 and A1, and on the LLVM arm at
`--llvm-opt=O2` too; B0 and B1 refuse them by name. `cleanup-13.c` compiles
its fallback, since bcc defines no `__GCC_HAVE_DWARF2_CFI_ASM`.
`cleanup-8.c` to `cleanup-11.c` ask for `-fnon-call-exceptions`, which bcc
refuses: a signal handler unwinds through the faulting function, which
LLVM's IR optimizer may mark `nounwind` without the option and then drop
the caller's landing pad. With the option dropped they pass on A0 and A1
(where LLVM's IR optimizer does not run), and the interpreter stops at the
fault or at `sysconf` and `sigemptyset`, which it does not model.

`scripts/unwind_differential.py` generated 2,200 programs (seeds 1-2,200):
chains of up to five functions with nested cleanup scopes, loops left by
`break` and `continue`, scopes left by `goto`, variable length arrays and
`alloca`, structure arguments and results, variadic and inlined callees,
unwound by `_Unwind_ForcedUnwind` (ended by `longjmp`, by `exit` in the
stop function, or by `exit` in a cleanup) or by `_Unwind_RaiseException`.
GCC 13.3 at `-O0` and `-O2` and Clang 23.1.5 at `-O0` and `-O2` all printed
the same; so did all eight bcc arms (A0, A1, A2, A3, A1 under GCC's
identity, A0 with `-fstack-protector-all`, and the interpreter with and
without `--opt=bcc`). `tests/integration/c_exceptions.rs` also runs
glibc's `pthread_cleanup_push` handlers under `pthread_exit` and
`pthread_cancel`. Without `-fexceptions`, `--opt=bcc` IR, LLVM IR with and
without the optimizer and native assembly of every program fixture under
both identities are byte-identical to `main`'s (1,770 outputs), and with
`-fexceptions` a unit without a cleanup compiles to the same bytes as
without (1,730). The GCC torture `execute` survey on A1 and B1 under both
identities passes exactly the tests it passed on 2026-12-14, and
`gcc_identity_differential.py` (1,000 seeds of each shape) and
`tail_call_differential.py` (seeds 1-60 `--deep`, 1,000-1,299 and 200 of
`struct-result`) find nothing in bcc.

Itanium C++ ABI, "Exception Handling", level I; LSB Core, "Interfaces for
libgcc_s"; GNU extension: GCC manual, "Common Variable Attributes",
`cleanup`, and "Code Gen Options", `-fexceptions`.

## Native landing pads (2026-12-15)

Steps 4 and 5 of [the design note](docs/design/c-exceptions.md): the native
back end runs a function's landing blocks when an exception or forced unwind
passes through it, on the ELF targets, in both of its output forms, and
honours GCC's `-fnon-call-exceptions`. The design is in
[docs/design/native-backend.md](docs/design/native-backend.md), "Landing
pads"; in short:

- **Selection** (`isel/unwind.rs`). The guarded call is an ordinary
  `MInst::Call` flagged `guarded`, and `try` becomes the terminator
  `MInst::Try { normal, unwind }`, a `jmp` to the normal edge (through a block
  for its copies). The unwind block is the landing block itself, whose
  `landing_pad` copies `%rax` first, or, when the landing block has
  parameters, a pad of its own per edge that copies `%rax` before the edge's
  parallel copy and then jumps there. `resume` is a call of `_Unwind_Resume`
  (through the PLT under `-fpic`) and `ud2`.
- **Register allocation.** The unwind edge leaves from the call, not from the
  block's end, so every value live into a pad keeps one location for its
  whole life (`mark_unsplittable`, as across a computed `goto`): no move can
  fall between the call and the pad, and the pad starts with no move. Live
  across the call, such a value meets every caller-saved clobber, so that
  location is a callee-saved register, which the unwinder restores from the
  call-frame information, or a spill slot. Only a `try`'s normal edge is
  split; jump threading keeps the pads. The allocation checker starts each
  pad from the state right after its guarded call.
- **Tables** (`emit/exceptions.rs`). A function with a pad gets
  `.cfi_personality 0x9b, DW.ref.__gcc_personality_v0` and `.cfi_lsda 0x1b`
  (`0x3, __gcc_personality_v0` and `0x3` under `-fno-pic`), labels around
  every call, and after its code an LSDA in `.gcc_except_table` (its COMDAT
  group for a COMDAT function): no landing-pad base, no type table, ULEB128
  call sites, one record per call covering that call alone, pad 0 for calls
  no `try` guards, as GCC and Clang write them. `DW.ref.__gcc_personality_v0`
  is defined once, hidden and weak, in a COMDAT group of its own name.
  Functions without a pad keep the plain `zR` CIE and their listings byte for
  byte.
- **Direct objects** (`object/unwind.rs`, `object/layout.rs`). The writer
  groups FDEs by CIE as LLVM's assembler does, plain first, writes the `zPLR`
  CIE and each FDE's LSDA pointer with their relocations, and lays out
  `.uleb128 a-b` label differences, whose sizes join branch relaxation.
- **Refusals.** Windows (an SEH handler, `__gcc_personality_seh0`), a pad in
  an interrupt handler or without unwind tables, and a `musttail` call a
  `try` guards are refused by name.

**`-fnon-call-exceptions`.** GCC's option (which implies `-fexceptions`)
lets an instruction that may trap unwind: a signal handler may unwind from a
faulting load through the kernel's signal frame. GCC gives each such
instruction in a cleanup's scope an exception edge to the scope's landing
pad. bcc's scheme, which needs no new IR: lowering refuses by name an
operation that may trap in the scope of a cleanup
(`check_trap_in_cleanup_scope`), following GCC 14's `tree_could_trap_p` and
`operation_could_trap_p` as its `-fdump-tree-cfg-eh` shows them: an access
through a pointer, a subscript unless of an array object at a constant
index within it, an integer division or remainder by anything but a
nonzero constant, and under `-ftrapping-math` floating `+`, `-`, `*`, `/`,
increments and conversions to, from or between floating types (implicit
ones included), and the ordered comparisons unless `-ffinite-math-only`
(`==` and `!=` only under `-fsignaling-nans`), a builtin given a pointer
(lowering may expand it without a call), an outer frame's or return
address, and the `va_list` operations. A constant, a move, a negation of a
floating value and `a[1]` of `int a[4]` compile, as under GCC. Stricter than
GCC, where x86 can trap: a division by -1 and a floating-to-integer
conversion stay refused. The inliner copies no callee into a call a `try`
guards (`Module::non_call_exceptions`), and each call-site record covers
its call instruction alone (`emit/exceptions.rs`).

Soundness: after lowering no instruction that may trap lies in a
cleanup's scope. The optimizer can only move one *into* a scope, which
changes nothing a trap at its source position would have run, or inline
one there, which the rule forbids. And whatever lands in a pad's range of
code (spill reloads, moves, an inlined cleanup, code outside every scope
that block layout places between two guarded calls) is never in a
call-site record, since a record covers nothing but its call: a trap there
finds no record, so the personality unwinds through the frame without
entering a pad (the unwinder takes a signal frame's address as it is, so a
record wider than its call would catch the trap). Every trap therefore
unwinds through frames that need no landing pad for it: the faulting
frame's exact call-frame information gets the unwinder through it, and its
callers' calls are guarded as before.

The native back end and the interpreter honour the option under both
identities. The LLVM back end honours it under GCC's identity only while LLVM's IR optimizer is off (`--llvm-opt=O0` or
`--llvm-codegen-only`), since LLVM marks a function whose only unwinding
would be a trap `nounwind` and drops its callers' landing pads; at higher
levels it is refused by name, and under Clang's identity it is ignored, as
Clang's driver ignores it (`clang-ignored.list`; Clang 23.1.5 accepts it
silently and passes nothing on). GNU extension: GCC manual, "Code Gen
Options", `-fnon-call-exceptions`.

**Verification** (2026-12-15, dev-profile binary). `gcc.dg`'s seven
cleanup tests, through `run_gcc_dg_execute.py` under both identities:
`cleanup-5.c`, `cleanup-12.c` and `cleanup-13.c` pass on A0, A1 (`--opt=bcc
--llvm-opt=O2 --llvm-codegen-only`), B0, B1 and in the interpreter with and
without `--opt=bcc`; `cleanup-8.c` to `cleanup-11.c`, now with
`-fnon-call-exceptions` applied, pass on A0, A1, B0 and B1, and the
interpreter stops at their null-pointer store (it models no signals). With
LLVM's IR optimizer on, GCC's identity refuses the option by name and
Clang's ignores it, and `cleanup-8.c` then aborts as it does built by Clang
23.1.5 at `-O2`. `scripts/unwind_differential.py` generated 2,200 programs
(seeds 1-2,200) with the new shapes; GCC 13.3 and Clang 23.1.5 at `-O0` and
`-O2` printed the same for all, and so did the eight native arms (B0, B1,
each as direct objects, B1 with `-fstack-protector-all`, with `-fPIC` and
under GCC's identity, B0 with `-fno-pie`) on every seed, and the eight LLVM
and interpreter arms on seeds 1-400. `tests/integration/c_exceptions.rs`
runs the forced unwinding on thirteen compiled arms (eight native) and
in the interpreter, glibc's thread cleanup handlers
under `pthread_exit` and `pthread_cancel` on the native arm, and a C++
`throw` from a `g++` unit through native C frames to its `catch`, each C
frame's cleanup running on the way; a load outside every cleanup's scope
that `--opt=bcc` lays out between two guarded calls, faulting into a
signal handler that unwinds, runs the cleanup once, as under GCC and Clang,
on eight native arms under both identities; and 43 shapes in a cleanup's
scope compile or are refused as GCC 14 gives them an exception edge or
not (a division by -1 and a floating-to-integer conversion stay refused).
Every call-site record of the fixtures, in five option sets, covers its
call alone (`every_call_site_record_covers_one_call_alone`).

The direct objects' `.eh_frame`, `.gcc_except_table`,
`.data.DW.ref.__gcc_personality_v0` and `.text`, and their relocations,
equal those the pinned clang assembles from the same listing (with `-g`,
`.debug_line` and `.debug_info` too); `llvm-dwarfdump --eh-frame` and
`llvm-readobj --unwind` decode the `zPLR` CIE, and GNU `ld` and `ld.lld`
link the objects as PIE, non-PIE and static executables, with and without
`--gc-sections`, which keep `.gcc_except_table` and run. Without
`-fexceptions`, the native listings and direct objects of every program
fixture, with and without `--opt=bcc` under both identities, are
byte-identical to `main`'s (1,416 outputs), and with `-fexceptions` a unit
without a cleanup gives the same bytes as without (1,384). The torture
`execute` survey on B0 and B1 under both identities gives each test the
outcome it has with `main`, except `20101011-1.c`, whose
`-fnon-call-exceptions` the runner now applies: `main` refuses it, and it
passes here. `gcc_identity_differential.py` (1,000 seeds of each shape)
finds only GCC 14's own two `-O2` disagreements that `main` shows, and
`tail_call_differential.py` (seeds 1-60 `--deep`, 1,000-1,299 and 200 of
`struct-result`) finds nothing.

Itanium C++ ABI, "Exception Handling", level I and the LSDA layout of
`__gcc_personality_v0` (GCC's `libgcc/unwind-c.c`); LSB 5.0 §10.6.1,
"Call Frame Information"; GNU extension: GCC manual, "Code Gen Options",
`-fexceptions` and `-fnon-call-exceptions`.
