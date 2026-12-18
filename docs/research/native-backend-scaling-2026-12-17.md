# Native back end on huge functions (2026-12-17)

The memory audit of 2026-12-17 (`compile-memory-audit-2026-12-17.md`, PR
#541) recorded in passing that the native x86-64 back end took 174 s of
processor time on one function of 100,000 statements and 144 s on GCC's
`limits-caselabels.c`, against 8-10 s for their analysis. This record
measures how each stage grows with the size of one function, names the
stages that grow faster than the input, and gives the fixes.

## Method

Debug build of `main` at 0864e76e7 ("base") and of the branch ("new"),
pinned Rust 1.100.0, x86-64 Linux host, `--target=x86_64-unknown-linux-gnu
-nostdlibinc`. Each figure is the compiler's user plus system processor time
(`/usr/bin/time`), one run, in seconds, in a memory-capped scope; the ratios
between sizes, not the absolute times, are the result. The machine was
shared with other builds, which inflates wall time but hardly processor
time. Profiles are `perf record --call-graph dwarf` of the debug binary.

One function of `n` statements, in seven shapes:

| Shape | Each statement |
| --- | --- |
| straight | `x = x * 3 + i; y ^= x >> k;` |
| calls | `a = g(a + i) ^ (a >> 3);` (the audit's shape) |
| switch | `case 3i: r = a * k; break;` in one `switch` |
| case labels | `case i:` labels on one statement (`limits-caselabels.c`'s shape) |
| locals | `int vi = a * k + b;`, then `r ^= vi >> k;` for each: `n` values live at once |
| loops | `for (int i = 0; i < a; i++) { if (i & k) r += i ^ k; else r -= k; }` |
| expr | one `return` of `n` terms `(a * k + b)` joined by `^` |

Modes: `-fsyntax-only`, `--emit=ir --opt=bcc` (the optimizer), `-c` with
LLVM at `-O0` (comparison only), `--emit=asm --backend=native` with and
without `--opt=bcc`, and `-c --backend=native --native-object` (the direct
object writer).

## What grew faster than the input (base)

`-fsyntax-only`, the optimizer and the LLVM arm double with `n` for every
shape (the optimizer's `--time-passes` showed no pass out of line). The
native back end did not, in four places:

| Shape, mode | 2,000 | 4,000 | 8,000 | 16,000 | Stage (profile) |
| --- | --- | --- | --- | --- | --- |
| switch, `-S` | 0.43 | 0.78 | 2.39 | 8.09 | copy coalescing, `Interval::absorb` |
| switch, `-S --opt=bcc` | 0.44 | 1.04 | 2.68 | 7.93 | the same |
| switch, object | 0.40 | 0.99 | 2.58 | 8.59 | the same |
| case labels, `-S` | 0.13 | 0.35 | 1.15 | 4.38 | jump threading, `edges::thread_jumps` |
| case labels, object | 0.17 | 0.47 | 1.28 | 4.50 | the same |
| locals, `-S` | 0.80 | 2.69 | 9.46 | 35.96 | the debug-only allocation checker |

| calls | 16,000 | 32,000 | 64,000 | Stage |
| --- | --- | --- | --- | --- |
| `-S` | 3.90 | 9.85 | 43.41 | the peephole pass, `MBlockData::remove_inst` (73% in `memmove`) |
| object | 4.66 | 11.46 | 46.61 | the same |

- **Coalescing.** In a `switch` whose cases compute from the operand, the
  operand's interval absorbs the copy in every case block, so its range and
  use lists hold an entry per case; each join rebuilt the lists from the
  joined copy's place to their end, which costs the rest of the function.
- **Jump threading.** `n` labels on one statement make `n` blocks that only
  jump to the next; each branch and table entry followed the chain to its
  end, `n` steps for each of `n` entries.
- **Peephole.** Every copy-and-add combined into a `lea` removed an
  instruction with `Vec::remove`, shifting the rest of the block; one block
  of 64,000 calls has about 130,000 such pairs.
- **The checker.** In debug builds `regalloc/checker.rs` proves every
  allocation; its state holds a fact per live value and each instruction
  filters the whole state, so `n` values live at once cost `n` per
  instruction. Release builds do not run it; in the profile of `locals` at
  8,000 the rest of the back end is under 3% of the time. Making it scale
  needs facts indexed by location and by value, a redesign of the checker,
  so it is recorded here and not attempted.

Selection, liveness (already linear: path exploration over sorted live-in
sets), interval building, the linear scan, frame layout, emission and both
object writers grew linearly in every shape. The loops shape (many blocks
and back edges) and the huge expression stayed linear throughout.

## Fixes

- `regalloc/coalesce.rs`: while coalescing, a representative's ranges are a
  few sorted runs (a run is appended to when the joined ranges come after
  it, and the shortest runs are merged while one is at least half as long as
  the one before, so a range moves a logarithmic number of times), and the
  use lists are merged once, at the end. The overlap test asks every pair
  of runs. The lists that come out are the union's, as before: the decisions
  and the allocation are unchanged.
- `regalloc/edges.rs`: `thread_jumps` resolves every chain once, remembering
  where each block's chain ends (or that it runs into a cycle, which stays).
- `regalloc/peephole.rs`: `combine` compacts each block in one pass, trying
  each instruction against the last one kept.

## After

| Shape, mode | 2,000 | 4,000 | 8,000 | 16,000 |
| --- | --- | --- | --- | --- |
| switch, `-S` | 0.23 | 0.38 | 0.81 | 1.54 |
| switch, `-S --opt=bcc` | 0.27 | 0.54 | 1.33 | 2.63 |
| switch, object | 0.21 | 0.37 | 0.84 | 1.96 |
| case labels, `-S` | 0.09 | 0.15 | 0.33 | 0.65 |
| case labels, object | 0.06 | 0.14 | 0.31 | 0.71 |
| locals, `-S` (checker) | 0.88 | 2.74 | 10.20 | 36.07 |

| calls | 16,000 | 32,000 | 64,000 |
| --- | --- | --- | --- |
| `-S` | 3.55 | 6.73 | 14.05 |
| object | 3.84 | 7.36 | 16.74 |

Straight, loops and expr are unchanged within noise (16,000: 2.31, 7.50 and
1.36 s against 2.25, 7.36 and 1.34 s).

`tests/integration/compile_resources.rs`
(`huge_functions_stay_linear_in_the_native_back_end`) pins the three fixed
shapes: the processor time at 32,768 statements (65,536 calls) must stay
under eight times that at a quarter of the size, which the base exceeds
(about 9 to 11 times) and the branch meets (about 4 to 5 times).

## Identity

The back end's output is unchanged: base and branch give byte-identical
assembly and objects (direct writer) with and without `--opt=bcc`, IR with
`--opt=bcc` and `-E` text, for every fourth file of
`gcc.c-torture/compile` and `gcc.c-torture/execute` (GCC 15.2) and every
`tests/fixtures/programs` file: 1,102 files and 6,612 compilations, of which
892 per assembly mode and 855 per object mode emitted output (the rest
failed alike, with the same diagnostics). The seven shapes above at 4,000
statements match too. An independent review compared all of the torture
suite and the program fixtures (13,438 artifact pairs) and 2,400 generated
programs (10,560 ELF and COFF pairs): every pair that emitted output matched.

## The checker on many live values

`locals` grows 2.9 to 3.4 times per doubling on the branch, as on `main`.
The allocation checker accounts for it: the inclusive share of
`regalloc::checker::check` in a DWARF call-graph profile (`perf record -F 25
--call-graph dwarf`, `-S`) is 77%, 84% and 90% at 4,000, 8,000 and 16,000
locals. Without it the compilation takes 0.64, 1.55 and 3.53 s (2.4 and 2.3
times per doubling), against 2.72, 9.52 and 36.58 s with it. The checker
runs only with `debug_assertions` and has no switch of its own; these
figures subtract its share from the debug build's time.
