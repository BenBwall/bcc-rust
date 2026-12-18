Research date: 2026-12-17.

What bcc holds at its peak when it compiles a large translation unit, what
of it is still needed, and what three local changes removed.

**Result.** On `main` the peak of every large input is semantic analysis,
whatever bcc does afterwards: the SQLite amalgamation peaks at 505 MiB in
the analysis with `-fsyntax-only`, `--emit=ir`, and `-c` through either back
end. Of that peak, 215 MiB were copies of tables that had grown out of
them: semantic analysis grows a hundred-odd hash tables and vectors side by
side in its arenas, and an arena keeps every block a table outgrows unless
the block is at least 16 MiB. Giving blocks of 1 MiB or more regions of
their own, retaining only the tokens of each attribute instead of the whole
token array, and returning the parser's stack once parsing ends lower the
peak by 4-32% on the real inputs, 20-32% on the larger ones (SQLite: 505 →
348 MiB with `-fsyntax-only` and with `-c --backend=native`, 505 → 398 MiB
with the LLVM back end, whose own peak is now the higher), and by 34-42%
on deeply nested input, with identical output and no measurable processor
cost. bcc still holds 1.3-3 times Clang's peak at `-O0` on the real inputs;
what remains is recorded with its measured potential at the end.

The campaign's figures (1.27 GB with the LLVM back end, 1.07 GB native)
were not reproduced: at `-O2` this audit's debug build of `main` peaks at
782 MiB (LLVM) and 660 MiB (native) on SQLite, 717 and 598 MiB on the
branch. Most of what `-O2` adds in a debug build is the optimizer's
per-pass verification, which writes a new copy of each changed function
into the IR arena; a release build does not (see "The optimizer in a debug
build").

## Method

**Commit and build.** `main` is `869ac74a8`; the branch adds a memory trace
(`--features memory-trace`, below) and the three changes. Every binary is a
dev-profile build (Rust 1.100.0, pinned LLVM 23.1.5): the shared machine
may not build the release profile (fat LTO). Clang 18.1.3 and GCC 13.3.0
are the system compilers.

**Peak resident set.** Each compilation runs alone in a systemd scope capped
at 3 GiB (`systemd-run --user --scope -p MemoryMax=3G -p MemorySwapMax=0`),
under `/usr/bin/time -f %M`; the scope execs the compiler, so `%M` is the
compiler's own `VmHWM` (the resource tests read it from `/proc` for the same
reason, `tests/integration/compile_resources.rs`). Peaks repeat to within
about 1 MiB between runs.

**Per-phase, per-arena accounts.** No counter existed for this: the
`accounting` module totals live regions for the benchmarks but cannot name
them, and the earlier audit's `regions.c` reads mappings from outside only
when they are unmapped. The new `memory-trace` feature (with
`benchmarking-internals`; nothing of it compiles otherwise) labels every
region where it is reserved: an arena's by the place that created it
(`Bump::new` tracks its caller), a large block's by its arena's, and a
region vector's by its element type. Arenas count the bytes they hand out
by type (an allocation through the `Allocator` interface, as vectors and
hash tables make, counts by alignment), the bytes that an outgrown or
out-of-order freed block leaves behind, and, with
`BCC_MEMORY_TRACE=types`, a backtrace of the compiler frames behind every
block or abandoned copy of 64 KiB or more. `checkpoint` prints, when
`BCC_MEMORY_TRACE` is set, each live region's committed and resident bytes
(`mincore`), the process's `VmRSS` and `VmHWM` and the C heap
(`mallinfo2`). Checkpoints sit at the ends of preprocessing, of the
preprocessing arena, of parsing, of semantic analysis (before and after its
scratch arena is dropped), lowering, the optimizer, the middle end, LLVM
module construction, LLVM's passes and object emission, native assembly,
code generation and the interpreter. The tables are fixed arrays, so the
trace allocates nothing in the arenas it measures. `arenas.py` turns a
trace into the tables below. The trace build is slower and carries 6 MiB of
backtrace machinery on the C heap, so peaks are taken from the plain build.

**Inputs** (`compile-memory-audit-data/inputs.list`): the SQLite 3.47.2
amalgamation (9.2 MB) as it is and preprocessed by bcc (2.8 MB), SQLite's
`shell.c`, QuickJS 2024-01-13 `quickjs.c`, Lua 5.4.7 as one unit
(`onelua.c`), TinyCC 0.9.27 as one unit (`tcc.c` with `ONE_SOURCE`), PCRE2
10.44 `pcre2_compile.c` and `pcre2_jit_compile.c`, libpng 1.6.44 `png.c`;
synthetic inputs (`inputs.py`): 50,000 small functions (4.7 MB), one
function of 100,000 statements (3.1 MB), a 1,000,000-element initialized
array (7.9 MB), and a right-nested expression `(a + (a + ...))` 2^14, 2^16
and 2^18 levels deep; and the GCC torture tests that cost most, the 15
`gcc.c-torture/compile/limits-*.c` (the largest torture sources by size are
under 25 KB and peak near an empty unit's 23 MiB). Modes: `-fsyntax-only`
("syntax"), `--emit=ir` ("ir"), `-c` with the LLVM back end at `-O0`
("llvm"), `-c --backend=native` ("native") and `-c --backend=native
--opt=bcc` ("opt"); Clang `-fsyntax-only`, `-S -emit-llvm -O0`, `-c -O0`
and `-c -O2`; GCC `-fsyntax-only` and `-c -O0`.

## Where the memory is

### By phase and arena

Resident MiB at each checkpoint, SQLite amalgamation, `-c --backend=native`,
trace builds of `main` and of the branch ("rss" includes the 20 MiB binary;
"peak" is `VmHWM` so far):

`main`:

| Checkpoint | rss | peak | translation unit | semantic scratch | preprocessing | macro expansion | parse | provenance vectors | token array | IR | middle-end scratch | other regions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| preprocessed | 104 | 111 | 16 | 0 | 33 | 0 | 0 | 13 | 21 | 0 | 0 | 1 |
| preprocessing arena dropped | 71 | 111 | 16 | 0 | 0 | 0 | 0 | 13 | 21 | 0 | 0 | 1 |
| parsed | 101 | 122 | 61 | 0 | 0 | 0 | 2 | 15 | 0 | 0 | 0 | 1 |
| analysis finished, scratch held | 507 | 507 | 251 | 214 | 0 | 0 | 0 | 15 | 0 | 0 | 0 | 1 |
| analyzed | 293 | 507 | 251 | 0 | 0 | 0 | 0 | 15 | 0 | 0 | 0 | 1 |
| lowered | 339 | 507 | 251 | 0 | 0 | 0 | 0 | 15 | 0 | 39 | 6 | 1 |
| middle end done | 369 | 507 | 251 | 0 | 0 | 0 | 0 | 15 | 0 | 68 | 6 | 1 |
| native assembly | 368 | 507 | 251 | 0 | 0 | 0 | 0 | 15 | 0 | 74 | 0 | 1 |
| generated | 368 | 507 | 251 | 0 | 0 | 0 | 0 | 15 | 0 | 74 | 0 | 1 |

Branch:

| Checkpoint | rss | peak | translation unit | semantic scratch | preprocessing | macro expansion | parse | provenance vectors | token array | IR | middle-end scratch | other regions |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| preprocessed | 105 | 112 | 16 | 0 | 33 | 0 | 0 | 13 | 21 | 0 | 0 | 2 |
| preprocessing arena dropped | 72 | 112 | 16 | 0 | 0 | 0 | 0 | 13 | 21 | 0 | 0 | 2 |
| parsed | 82 | 112 | 41 | 0 | 0 | 0 | 2 | 15 | 0 | 0 | 0 | 2 |
| analysis finished, scratch held | 333 | 350 | 190 | 101 | 0 | 0 | 0 | 15 | 0 | 0 | 0 | 2 |
| analyzed | 233 | 350 | 190 | 0 | 0 | 0 | 0 | 15 | 0 | 0 | 0 | 2 |
| lowered | 277 | 350 | 190 | 0 | 0 | 0 | 0 | 15 | 0 | 38 | 6 | 2 |
| middle end done | 307 | 350 | 190 | 0 | 0 | 0 | 0 | 15 | 0 | 67 | 6 | 2 |
| native assembly | 307 | 350 | 190 | 0 | 0 | 0 | 0 | 15 | 0 | 73 | 0 | 2 |
| generated | 307 | 350 | 190 | 0 | 0 | 0 | 0 | 15 | 0 | 73 | 0 | 2 |

The C heap stays under 1 MiB until LLVM runs. "Semantic scratch" is the
analysis's scratch arena with its large blocks; "other regions" are the
string cache, the parsed roots and the typedef set.

The translation-unit arena (`'tu`) holds the source, the strings, the
syntax tree and, after analysis, the retained semantic facts. After parsing
it held 61 MiB, 21 MiB of them a copy of the whole token array (below);
semantic analysis added 190 MiB to it, about 60 MiB of which were copies of
tables that had grown out of them. The analysis's scratch arena, 214 MiB at
its end and dropped when the analysis returns, sits on top of all that:
every peak in the table is there. Lowering then adds 39 MiB of IR, the
middle end 30 MiB more at `-O0` (inline-copy resolution, object sizes, ABI
lowering), and the native back end 6 MiB; without the optimizer the back
half never comes near the analysis's peak. On the branch the
translation-unit arena holds 41 MiB after parsing and 190 MiB after the
analysis, and the scratch arena 101 MiB at its end.

### By kind of object

The largest typed allocations on SQLite (`BCC_MEMORY_TRACE=types`, `main`):
21 MiB of phase-6 `Token`s in the parser's token vector and again in the
translation-unit arena; 31 MiB of lexer storage entries in the
preprocessing arena; 13 MiB of syntax `Expression` nodes (282,000; 48 bytes
each); 8.5 MiB of statement facts and 5 MiB of control regions; 15 MiB of
provenance source vectors. Most of the rest is untyped: 152 MiB of vector
blocks (616,000 allocations) and 114 MiB of hash tables (3,800
allocations) in the analysis's scratch arena, 62 MiB and 96 MiB in the
translation-unit arena. The per-site backtraces put the large ones in the
analyzer's retained tables: `retain_expression` (57 MiB of blocks), the
control-flow builder's `retain`, `statement` and `expression` (27, 24 and
25 MiB), `record_binding_use` (26 MiB), `retain_designation` (32 MiB),
`retain_expression_index` (22 MiB), the resolved conversions (12 MiB).

Per unit, `main`: SQLite's peak is 58 bytes per source byte; 50,000 small
functions peak at 270 bytes per source byte, 25 KB per function; the
initialized array at 182 bytes per source byte, 1.4 KB per element. After
the analysis the translation-unit arena keeps 126 bytes per source byte of
the small functions (596 MiB, 12 KB per function; 508 MiB on the branch), and
the analysis's scratch arena held 516 MiB more at its end (243 MiB on the
branch). The IR is about 4 bytes per source byte for SQLite after lowering
(39 MiB); its instructions live in per-function vectors, which the trace
counts as untyped blocks, so it gives no per-instruction figure.

### What is resident but no longer needed

- **Outgrown tables.** A `Bump` frees only its latest block, so a vector or
  hash table that grows while anything else allocates leaves its old block
  behind; blocks of 16 MiB or more already had regions of their own for this
  reason (`util/memory/large_blocks.rs`). Semantic analysis keeps over a
  hundred such tables (the `Analyzer` struct alone has 53 `ArenaMap`s and
  27 `ArenaVec`s, 21 of them in `'tu`, and its builders more), each growing
  with the input to a few MiB, below the threshold: on SQLite their
  outgrown copies were 215 MiB of the analysis's scratch arena and 48 MiB
  of the translation-unit arena, where they stay to the end. Fixed (1 MiB).
- **The token array.** The first attribute in a unit made the parser copy
  the whole phase-6 token array into the translation-unit arena, so that
  nested attributes would share one copy: 21 MiB for SQLite, whose glibc
  headers put an attribute on nearly every declaration, kept to the end.
  Fixed (each attribute's own tokens).
- **The parser's stack.** The parser recurses on the compilation worker's
  reserved stack; pages it touches stay resident after the recursion
  returns. A function nested 2^15 levels deep leaves about 125 MiB of stack
  in a debug build that then sat beside semantic analysis's arenas.
  `limits-caselabels.c` (100,000 nested case labels) touches 600 MiB of
  stack while parsing. Fixed (returned after parsing, Linux).
- **The preprocessing arena** is dropped before parsing (33 MiB for SQLite)
  and **the token array's region vector** when parsing ends: both already
  short-lived. **Provenance** (15 MiB for SQLite, 1.4% of the peak) is
  needed afterwards by every late diagnostic, and the retained-provenance
  contract keeps it; it is not worth a change.
- **The syntax tree and semantic facts after lowering.** They live in the
  translation-unit arena with the source text and diagnostics, which late
  diagnostics need, so they cannot be dropped without splitting that arena
  (a phase-boundary change; below).
- **IR after its code is emitted.** The native back end emits per function
  into a 6 MiB scratch; the whole module stays until the end, 40-75 MiB for
  SQLite.
- **LLVM.** LLVM's heap peaks at 68 MiB for SQLite at `-O2`, 43 MiB at `-O0`,
  on top of everything above.

### What is too large per item

Syntax-node sizes are pinned by `parsing/tests/node_sizes.rs`; the analysis
records (`ExpressionInfo`, `EntityRecord`, initializer plans), `ssa::Op`
and `InstData` have size assertions, unchanged since the earlier audit.
Tokens and source vectors (20 bytes) are not pinned but are dense. The
interpreter's memory cell is large: each byte of program data is a 12-byte
`Cell` (the byte, a tag, and an optional 8-byte pointer
provenance), so a program's 16 MiB of data costs 194 MiB (12.4 bytes per
byte measured on 1, 4 and 16 MiB of static data; the earlier note's "8x"
predates the provenance field). The initialized array shows a per-element
cost in semantic analysis: one 96-byte `initializers::Current` cursor per
element in the scratch arena (92 MiB for 1,000,000 elements).

## Changes

All three keep output byte-identical (below).

| Commit | Change |
| --- | --- |
| `feat(tooling): Add a memory trace of regions and arena types` | the trace (measurement only; compiled only with `memory-trace`) |
| `perf(parse): Retain each attribute's own tokens, not the whole array` | `TokenCursor::retain_since` copies each attribute's range while the copies together hold fewer tokens than the array, and falls back to the shared copy past that, so the tokens nested attributes retain stay linear in the input |
| `perf(memory): Give arena blocks of 1 MiB or more regions of their own` | `LARGE_BLOCK_BYTES` 16 MiB → 1 MiB |
| `perf(memory): Return the parser's stack to the OS after parsing` | `compilation_stack::release_unused` discards the worker stack's pages below the caller's frame (`MADV_DONTNEED`) when parsing ends |

**The threshold.** Measured on SQLite and on 50,000 functions with
`-fsyntax-only` (trace build with the token change, peak MiB and largest
number of live regions):

| Threshold | SQLite peak | regions | 50k functions peak | regions |
| ---: | ---: | ---: | ---: | ---: |
| 16 MiB (`main`) | 486 | 9 | 1,211 | 20 |
| 4 MiB | 406 | 21 | 1,003 | 39 |
| 2 MiB | 373 | 29 | 924 | 49 |
| 1 MiB | 349 | 39 | 872 | 58 |
| 256 KiB | 319 | 81 | 825 | 61 |

1 MiB keeps most of the gain with few regions; below it the system time
grew (2.27 s against 1.15 s at 1 MiB for SQLite, from more mappings), and a
block that small gains less from a region of its own because a region on
Linux is backed in whole huge pages once touched. A table now leaves at most
about 1 MiB of copies, plus the rest of the 2 MiB huge page its region's
block ends in.

**The token array.** Copying each attribute's tokens costs SQLite a few KB
where the shared copy cost 21 MiB. The existing test of 1,024 nested
alignment attributes (`nested_alignment_operands_have_linear_parser_work`)
still bounds the parser's work at twice the source size: the per-range
copies stop once they reach the array's size, and the shared copy takes
over. That bound is the token retention's alone; semantic analysis of
nested attributes is not linear (below, "What remains").

**The stack.** `release_unused` runs on the compilation worker, after
`parse_translation_unit`; off the worker (library callers that do not use
`with_compilation_stack`, tests) it does nothing. It discards the range from
the stack's base to 64 KiB below its own frame (the red zone, the `madvise`
call's frames and a signal frame stay), all of which belongs to frames that
have returned; a later recursion that reaches it faults in zeroed pages.
Windows commits stack pages behind a moving guard page that decommitting
them would break, so there it does nothing; that path was not changed and
not executed.

## Results

### Peak resident set, `main` and the branch

Peak MiB, `main` → branch (the smaller of one to three runs; every input
and mode, `--emit=ir` included, is in
[`compile-memory-audit-data/peaks.md`](compile-memory-audit-data/peaks.md)):

| Input | -fsyntax-only | -c (LLVM) | -c --backend=native | --opt=bcc (debug) |
| --- | ---: | ---: | ---: | ---: |
| sqlite3 | 505 → 348 (-31.0%) | 505 → 398 (-21.3%) | 506 → 348 (-31.1%) | 659 → 597 (-9.5%) |
| sqlite3.i | 493 → 335 (-32.0%) | 493 → 389 (-21.1%) | 493 → 343 (-30.4%) | 646 → 589 (-8.9%) |
| shell | 164 → 123 (-24.8%) | 172 → 144 (-16.0%) | 164 → 124 (-24.7%) | 219 → 193 (-12.2%) |
| quickjs | 330 → 238 (-28.0%) | 435 → 395 (-9.1%) | 335 → 295 (-12.1%) | 509 → 467 (-8.3%) |
| onelua | 199 → 155 (-22.0%) | 199 → 171 (-14.4%) | 199 → 155 (-22.1%) | 247 → 218 (-11.5%) |
| tcc | 174 → 140 (-19.5%) | 174 → 147 (-15.7%) | 174 → 140 (-19.5%) | 193 → 167 (-13.3%) |
| pcre2_compile | 64 → 58 (-8.4%) | 79 → 73 (-8.1%) | 64 → 58 (-8.3%) | 106 → 100 (-5.4%) |
| pcre2_jit | 171 → 132 (-22.4%) | 171 → 144 (-15.6%) | 171 → 132 (-22.4%) | 211 → 186 (-11.8%) |
| png | 50 → 48 (-4.1%) | 65 → 60 (-8.0%) | 50 → 48 (-4.1%) | 51 → 49 (-4.0%) |
| funcs50k | 1214 → 875 (-28.0%) | 1285 → 1177 (-8.4%) | 1215 → 875 (-28.0%) | 1215 → 878 (-27.7%) |
| onefunc100k | 960 → 774 (-19.4%) | 1290 → 1121 (-13.1%) | 1161 → 942 (-18.9%) | 1310 → 976 (-25.5%) |
| array1m | 1367 → 1170 (-14.5%) | 1368 → 1170 (-14.5%) | 1368 → 1170 (-14.5%) | 1370 → 1170 (-14.6%) |
| nest14 | 156 → 98 (-37.3%) | 156 → 98 (-37.3%) | 156 → 98 (-37.3%) | 157 → 98 (-37.8%) |
| nest16 | 477 → 277 (-41.9%) | 478 → 276 (-42.2%) | 479 → 276 (-42.3%) | 477 → 276 (-42.0%) |
| nest18 | 994 → 982 (-1.2%) | 991 → 982 (-0.9%) | 996 → 982 (-1.4%) | 994 → 980 (-1.4%) |
| limits-caselabels | 1017 → 676 (-33.5%) | 1018 → 676 (-33.6%) | 1175 → 676 (-42.4%) | 1017 → 676 (-33.5%) |
| limits-externdecl | 686 → 501 (-27.0%) | 682 → 503 (-26.3%) | 682 → 504 (-26.1%) | 682 → 504 (-26.1%) |
| limits-externalid | 227 → 173 (-23.7%) | 278 → 227 (-18.1%) | 228 → 173 (-24.0%) | 228 → 173 (-24.1%) |
| limits-blockid | 195 → 157 (-19.3%) | 195 → 157 (-19.3%) | 195 → 157 (-19.3%) | 195 → 157 (-19.4%) |
| limits-structnest | 119 → 92 (-22.7%) | 119 → 92 (-22.5%) | 119 → 92 (-22.5%) | 119 → 92 (-22.6%) |

Units that peak near an empty unit's 25 MiB (`limits-idexternal`,
`-idinternal`, `-pointer`, `-structmem`) move by less than 1 MiB either way:
one huge page, and the binary's 60 KB of new code. `nest18` stops at the
parser's nesting limit (2^18 levels of `(a + ...)` are more productions than
that), so its peak is the parser's stack and nothing follows to share it.

### Against Clang and GCC

bcc's peak over the other compiler's for the same input and stage, `main` →
branch ("-" where the other compiler rejected the input: Clang refuses the
nesting tests at its bracket depth of 256, and GCC the bcc-preprocessed
SQLite):

| Input | bcc -fsyntax-only / Clang | --emit=ir / Clang -emit-llvm | -c (LLVM) / Clang -c -O0 | -c --backend=native / Clang -c -O0 | --opt=bcc native / Clang -c -O2 | -fsyntax-only / GCC | -c / GCC -c -O0 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| sqlite3 | 4.4 → 3.0 | 3.0 → 2.1 | 2.9 → 2.3 | 2.9 → 2.0 | 2.8 → 2.5 | 6.3 → 4.3 | 1.8 → 1.4 |
| sqlite3.i | 4.7 → 3.2 | 3.2 → 2.2 | 3.0 → 2.4 | 3.0 → 2.1 | 2.9 → 2.6 | - | - |
| shell | 1.8 → 1.4 | 1.6 → 1.2 | 1.5 → 1.3 | 1.4 → 1.1 | 1.7 → 1.4 | 5.7 → 4.3 | 1.8 → 1.5 |
| quickjs | 3.3 → 2.4 | 2.4 → 1.7 | 3.0 → 2.7 | 2.3 → 2.0 | 2.9 → 2.6 | 7.2 → 5.2 | 2.3 → 2.1 |
| onelua | 2.1 → 1.7 | 1.8 → 1.4 | 1.7 → 1.5 | 1.7 → 1.3 | 1.7 → 1.5 | 5.3 → 4.2 | 1.8 → 1.6 |
| tcc | 1.9 → 1.5 | 1.7 → 1.3 | 1.6 → 1.3 | 1.6 → 1.3 | 1.4 → 1.2 | 5.5 → 4.4 | 2.1 → 1.8 |
| pcre2_compile | 0.8 → 0.7 | 0.7 → 0.6 | 0.8 → 0.7 | 0.7 → 0.6 | 1.0 → 0.9 | 3.5 → 3.2 | 1.9 → 1.7 |
| pcre2_jit | 1.9 → 1.5 | 1.7 → 1.3 | 1.6 → 1.3 | 1.6 → 1.2 | 1.5 → 1.4 | 1.8 → 1.4 | 1.2 → 1.0 |
| png | 0.6 → 0.6 | 0.6 → 0.6 | 0.7 → 0.6 | 0.5 → 0.5 | 0.5 → 0.5 | 2.7 → 2.6 | 1.9 → 1.7 |
| funcs50k | 8.0 → 5.8 | 3.1 → 2.3 | 2.2 → 2.0 | 2.1 → 1.5 | 1.8 → 1.3 | 6.6 → 4.8 | 1.4 → 1.3 |
| onefunc100k | 7.6 → 6.1 | 4.1 → 3.3 | 1.8 → 1.5 | 1.6 → 1.3 | - | 9.7 → 7.8 | 0.7 → 0.6 |
| array1m | 9.0 → 7.7 | 5.6 → 4.8 | 5.6 → 4.8 | 5.6 → 4.8 | 5.6 → 4.8 | 8.2 → 7.0 | 7.1 → 6.1 |
| nest14 | - | - | - | - | - | 2.6 → 1.6 | 2.3 → 1.4 |

### Processor time

Minimum user plus system seconds of five interleaved runs pinned to one
core, with a byte-identical copy of the `main` binary as a third arm (A/A);
the machine's load average was about 10 on 8 processors throughout:

| Input and mode | `main` | A/A copy | branch | branch / `main` |
| --- | ---: | ---: | ---: | ---: |
| SQLite `-fsyntax-only` | 5.59 | 5.51 | 5.36 | -4.1% |
| SQLite `-c --backend=native` | 10.91 | 11.19 | 10.45 | -4.2% |
| 50,000 functions `-fsyntax-only` | 14.30 | 14.23 | 14.35 | +0.3% |
| Lua `-c --backend=native` | 4.51 | 4.63 | 4.66 | +3.3% |
| QuickJS `-c` (LLVM) | 5.96 | 5.81 | 5.69 | -4.5% |
| nest16 `-fsyntax-only` | 1.22 | 1.24 | 1.28 | +4.9% |

The branch is within 5% either way, against an A/A spread of up to 2.7%
on this loaded machine, with no consistent sign. Two counts that load
does not move: the branch takes fewer minor page faults (SQLite
`-fsyntax-only` 142,308 → 123,931; 50,000 functions 356,239 → 323,627;
Lua 53,377 → 37,502; QuickJS 76,722 → 54,596; SQLite `-O2 -c
--backend=native` 276,598 → 253,310), and few more mapping calls (`strace
-c`, SQLite `-fsyntax-only`: 122 → 174 `mmap`, 244 → 400 `munmap`, 121 →
173 `madvise`; 50,000 functions 32 → 134 `mmap`). The stack release is one
`madvise` per compilation; a unit whose analysis recurses as deep as its
parsing faults those pages in again, which nest16's +5% may reflect.

### Output identity

`main` and the branch gave the same standard output, standard error and exit
status in all 26,619 runs: the 3,665 `gcc.c-torture/compile` and `execute`
sources with `--emit=ir`, `--emit=asm --backend=native` and
`-fsyntax-only` under both identities, the 1,677 `execute` sources with
`--emit=asm --backend=native --opt=bcc`, and the 738 diagnostics fixtures
with their `.args`, with `-fsyntax-only` under both identities and with
`-E` (`identity.sh`), all with the first two changes. With the stack
release added, a second pass gave the same in all 4,714 runs: the
`compile` sources with `--emit=ir` (GCC identity) and with `--emit=asm
--backend=native` (Clang identity), and the diagnostics fixtures with their
`.args`.

### Tests

- `util::memory::large_blocks::tests::interleaved_tables_of_a_few_mebibytes_leave_few_copies`:
  four vectors and a hash table grown side by side to 8 MiB keep at most
  2 MiB of copies each (16 MiB threshold: about 8 MiB each).
- `parsing::tests::gnu::attributes_retain_only_their_own_tokens`: one
  attribute after 10,000 tokens copies its 6 tokens, not the array.
- `compile_resources::tests::semantic_analysis_keeps_few_outgrown_tables`:
  12,500 small functions (1.15 MB) peak at most 270 bytes above an empty
  unit per source byte; 327 with `main`, 222-227 now.
- `compile_resources::tests::the_parser_stack_is_returned_before_analysis`:
  a function nested 2^15 levels deep may add at most three quarters of its
  own cost to 8,000 small functions; it added 94% with the stack kept and
  56% now.

The two resource tests are ratios measured on the child process; neither
depends on the host's page size or speed. The three bump tests that
assumed blocks of 2-8 MiB stay in the arena now ask for an alignment beyond
a page, which keeps a block in the arena, or read the high-water mark.

## The optimizer in a debug build

`OptimizerOptions::verify_each` defaults to `cfg!(debug_assertions)`, and
verifying lowers the optimizer's draft back into the module after every
pass that changed it, each time as a new body in the IR arena. On SQLite
with `--opt=bcc` the IR arena grows from 50 MiB after lowering to 352 MiB
after the optimizer in a debug build, and by 32 MiB with
`BCC_MEMORY_TRACE_RELEASE_VERIFY=1` (the trace's switch to verify once, as
a release build does). So the debug `--opt=bcc` and `-O2` peaks (SQLite
`--opt=bcc`: 659 MiB, 597 MiB on the branch; `-O2`: 782 and 660 MiB on
`main`, 717 and 598 MiB on the branch, LLVM and native) are not what a
release build does: with release-style verification (trace builds) SQLite
at `-O2` peaks at 545 MiB (LLVM) and 507 MiB (native) on `main`, and
483 MiB (LLVM) and 361 MiB (native) on the branch. Under LLVM at `-O2` the
branch's peak is LLVM's passes: 68 MiB of LLVM heap on top of the module
and the translation-unit arena.

## What remains

Measured potential, SQLite at `-O0` on the branch unless noted:

- **Retained semantic facts** (190 MiB of the translation-unit arena) are
  built in the scratch arena and copied into `'tu` at the end
  (`retain_expression_index`, the control-flow builder's `retain`), so for a
  moment both exist; the scratch arena's 101 MiB at the end of the analysis
  are those tables' working copies and the analysis's own tables. Building the retained tables in
  place at their final size, or dropping each scratch table as soon as its
  retained copy exists, would lower the peak by up to that amount. It is a
  change to many analysis passes, not a local one. (The local part was
  done on 2026-12-18; see "Follow-up 2026-12-18".)
- **The syntax tree and facts during the back end** (190 MiB in the
  translation-unit arena, while lowering and the back ends add 80 MiB and
  LLVM 43-68 MiB). Splitting `'tu` into a long-lived part (source, strings,
  diagnostics, provenance) and a front-end part dropped after lowering would
  make the back half's resident set about 120 MiB smaller than the 307 MiB
  (native) and 398 MiB (LLVM) it reaches now; the LLVM peak would then fall
  below the analysis's. A phase-boundary change,
  out of scope. (Investigated again on 2026-12-18, below: no narrow form
  is clearly safe.)
- **Per-function middle and back end.** The module is lowered whole before
  the optimizer and the back ends run; streaming functions would keep one
  function's IR instead of 40-75 MiB of module. Out of scope.
- **The debug build's per-pass verification** writes about 270 MiB of dead
  bodies into the IR arena (above). Verifying the draft without lowering it
  into the module, or lowering into a scratch module, would remove it from
  debug builds only.
- **Initializers**: one 96-byte cursor per element: 92 MiB of the
  1,170 MiB that 1,000,000 elements still cost on the branch (1,367 MiB on
  `main`), most of the rest the analysis's per-element tables.
- **The interpreter**: 12 bytes per byte of program data; keeping pointer
  provenance in a side table keyed by the stored pointer's first byte would
  make it 2 bytes per byte (about 160 MiB less for 16 MiB of data). (Done
  on 2026-12-18, below.)
- **Nested attributes in semantic analysis** (found by the review of this
  branch): `written()` (`semantic_analysis/attributes/written.rs`) walks
  each specifier's whole token list, and an attribute nested in another's
  argument (`__attribute__((aligned(sizeof(int __attribute__((...))))))`)
  lies inside every enclosing list, so each level rescans all levels inside
  it, and `copy_written_attributes` copies every argument list it finds into
  the scratch arena for each pass that asks. Nesting 256 → 1,024 levels
  takes 0.31 → 3.89 s of processor time and 35 → 219 MiB at its peak on the
  branch (the same on `main`: 0.36 → 4.75 s, 36 → 227 MiB), the square
  of the depth; 4,096 levels exceeds 3 GiB. Making it linear needs the
  specifiers' argument ranges indexed once (or the nested specifiers
  skipped by their extent) and the passes to borrow argument tokens rather
  than copy them; it changes every attribute pass, so it is left. (Done on
  2026-12-18, below.)
- **CPU findings recorded in passing**: the native back end takes 174 s of
  processor time on one function of 100,000 statements and 144 s on
  `limits-caselabels.c`, against 8-10 s for their analysis; neither is
  memory.

## What could differ in a release build

Arena contents are the same: record and node sizes do not depend on the
profile, and the same tables grow the same way, so the analysis's peak and
the outgrown copies measured here are what a release build holds. Three
things differ:

- The debug optimizer's per-pass verification (above): release builds do
  not write those bodies, so `--opt=bcc` and `-O2` peaks are lower there;
  the release-style figures above are measured with the trace's switch.
- Stack frames are several times larger in a debug build (about 7 KB of
  stack per nesting level of `(a + ...)` here), so the parser's stack, and
  what returning it saves, is smaller in a release build; deep inputs reach
  the same nesting limit with less memory.
- The debug-only IR verification after lowering and ABI lowering uses a
  scratch arena that is dropped at once; it does not show at checkpoints.

## Files

`compile-memory-audit-data/`: `measure.sh` (one measured compilation),
`inputs.list` (the inputs as a template) and `inputs.py` (the synthetic
ones), `identity.sh` (byte identity of two compilers on one source) and
`arenas.py` (per-arena tables from a trace). Build the trace with
`cargo build --features memory-trace` and run the compiler with
`BCC_MEMORY_TRACE=1` (`=types` adds types, abandoned bytes and call sites).

## Follow-up 2026-12-18

The leftovers above, measured again on `main` at `cafcd1db3` and fixed
where the fix is local. Every figure is a dev-profile build (no release
build is allowed on the shared machine), x86-64 Linux,
`--target=x86_64-unknown-linux-gnu` for the synthetic inputs. Each
compilation runs alone in a scope capped at 3 GiB with swap off, with
transparent huge pages disabled for the compiler (`prctl`, as
`tests/integration/compile_resources.rs` does), under `/usr/bin/time`,
whose `%M` is the compiler's own `VmHWM` because the scope and the
`prctl` wrapper exec it. Peaks are MiB (`%M` / 1024); processor time is
user plus system seconds. A byte-identical copy of the `main` binary ran
as a third arm (A/A): its peaks stayed within 0.9 MiB of `main`'s and its
median processor time within 2.5%.

### Nested and listed attributes

All figures reproduced. Three things made nesting quadratic, not two:
semantic analysis's `written()` read each attribute list's arguments to
their closing parenthesis, and an outer list holds every list nested in
it; `copy_written_attributes` copied every argument list into the
scratch arena for each pass that asks (192 MiB of copied tokens at 1,024
levels, in one pass); and the parser's test of `( type-name )` for a
compound literal (`type_name_is_compound_literal`) scanned each nested
`sizeof (type-name)` to its end, once per enclosing level. Measuring the
other shapes found a fourth: `attribute_operands` looked each parsed
operand's attribute up from the start of its list, quadratic in the
number of attributes in one list. The fixes:

- The passes borrow the argument tokens from the syntax tree instead of
  copying them (they live as long as the tree).
- The context records where each long (more than 32 tokens) parenthesized
  group of attribute tokens closes, by the addresses of its parentheses,
  so finding the end of an argument list skips the groups inside it that
  an earlier scan read (`AttributeGroups` in
  `semantic_analysis/attributes/written.rs`). Attribute tokens are never
  freed while the context lives, so an address names one token.
- The parser's type-name scan records where each long *plain* group
  closes (only properly nested parentheses and brackets inside, no `;`,
  and braces that close again inside it; see the review round below), and
  a later scan skips such a group whole
  (`TokenCursor::type_name_close`). A test compares it with the old scan
  from every position of random runs of brackets, braces and semicolons,
  scanning forwards and backwards (`type_name_scans_skip_recorded_groups_exactly`).
- `attribute_operands` reads its list once into a table by name
  position.

`-fsyntax-only -w`, `main` → branch:

| Shape | Size | `main` s | `main` MiB | branch s | branch MiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| nested `aligned(sizeof(int __attribute__((aligned(...)))))` | 256 levels | 0.26 | 35.1 | 0.02 | 25.2 |
| | 1,024 | 3.46 | 219.7 | 0.05 | 29.9 |
| | 2,048 | 13.73 | 800.1 | 0.08 | 41.1 |
| | 4,096 | 24.69 | 3,081 (at the cap) | 0.17 | 64.3 |
| attributes on separate declarations | 25,000 | 1.24 | 114.5 | 1.42 | 112.8 |
| | 100,000 | 4.87 | 342.7 | 5.45 | 335.6 |
| the same from a macro (`aligned(n), unused`) | 25,000 | 1.92 | 139.0 | 2.08 | 137.2 |
| | 100,000 | 7.38 | 437.4 | 8.73 | 430.0 |
| one attribute of `n` argument tokens | 250,000 | 0.97 | 76.7 | 0.65 | 74.4 |
| | 1,000,000 | 3.90 | 244.2 | 2.76 | 241.8 |
| one `aligned(8+0+...)` operand of `n` terms | 250,000 | 2.99 | 431.5 | 2.51 | 383.6 |
| | 1,000,000 | 11.90 | 1,642 | 10.63 | 1,451 |
| `n` attributes in one list | 2,500 | 2.38 | 24.8 | 0.05 | 25.0 |
| | 10,000 | 35.57 | 31.6 | 0.25 | 31.3 |

The separate-declaration and macro shapes were linear before and after;
their processor-time differences were single runs taken beside the
identity sweep and are within the machine's noise (the interleaved
measurement is below). The operand shape's lower peak is the end of
semantic analysis (next section). Diagnostics for malformed nested
attributes are byte-identical to `main`: 24 inputs at 3 and 40 levels
(missing and extra closers, braces, semicolons and mismatched brackets
inside, unknown attributes, `__declspec`, `[[gnu::aligned]]`, compound
literals and casts nested in operands, invalid alignments, long lists
with `nonnull`, `format` and `enable_if`) under both identities, the
Linux and MSVC targets and the default and `-std=c23` modes: 192 runs.

`compile_resources::tests::nested_and_listed_attributes_stay_linear`
pins both shapes at 4,096 levels and 10,000 attributes against a
quarter: at most eight times the processor time and peak growth (the
branch: 3.5 and 3.6 times nested, 4.5 and 2.6 times listed; `main` fails
both).

### The end of semantic analysis

Trace checkpoints added for the measurement (not committed) between the
steps after the analysis's root loop show where SQLite's
`-fsyntax-only` peak forms (trace build, MiB of `VmRSS`; the peak column
is `VmHWM` so far):

| Point | `main` rss | `main` peak | branch rss | branch peak |
| --- | ---: | ---: | ---: | ---: |
| roots analyzed | 315.7 | 315.7 | 315.3 | 315.3 |
| expression index retained | 344.6 | 348.2 | 328.5 | 339.4 |
| result built | 331.9 | 349.3 | 315.9 | 339.4 |
| scratch arena dropped | 232.2 | 349.3 | 232.8 | 339.4 |

The peak formed while the retained tables were copied out of the scratch
arena, when both copies of each existed. Three tables were held twice
for no reason, and now are not:

- The expression index (expression address to result) was built in the
  scratch arena and copied into the translation-unit arena at its final
  size. It is now built in the translation-unit arena and retained as it
  is.
- The conversion records, sorted by expression into the translation-unit
  arena, stayed in the scratch arena; they are dropped after the sort.
- The control-flow builder's six tables stayed until its `retain`
  returned, after all of them had been copied; each is dropped as soon as
  its copy exists.

A table of a mebibyte or more has a region of its own, so dropping it
returns its memory. `-fsyntax-only` peaks, the smaller of two
interleaved runs:

| Input | `main` | A/A | branch | change |
| --- | ---: | ---: | ---: | ---: |
| sqlite3 | 347.5 | 347.4 | 338.8 | -2.5% |
| sqlite3.i | 334.6 | 334.2 | 325.1 | -2.8% |
| quickjs | 230.7 | 230.5 | 223.8 | -3.0% |
| onelua | 147.9 | 147.6 | 144.4 | -2.4% |
| shell | 122.5 | 122.5 | 120.5 | -1.6% |

Output is byte-identical. What is left at the analysis's end is mostly
not local: of the scratch arena's 100 MiB at that point on SQLite, about
49 MiB are copies of tables that outgrew themselves below the 1 MiB
large-block threshold and the per-statement vectors of earlier
functions, which a bump arena cannot free one by one; only a scratch
arena per function, or building more of the retained tables directly in
the translation-unit arena, would remove them. The transient that is
left at the index (13 MiB above the resident set before it) is the
sorted copy of the conversion records next to the unsorted ones, with
the counting sort's two index arrays.

### The debug-only allocation checker

Reproduced: the native record's `locals` shape (`n` locals live at once,
`--emit=asm --backend=native`) took 3.55, 13.84 and 52.12 s at 4,000,
8,000 and 16,000 locals on `main` (3.9 times per doubling). The checker
kept its state as one sorted list of facts and filtered all of it at
every instruction. Its state within a block is now kept by location and
by the program registers each value is computed from: for each location
the values it holds, and for each register the facts whose value is, or
is computed from, its value, both lists indexed by a dense number
(`State` in `regalloc/checker.rs`), so an instruction touches only the
facts it changes. Between blocks the state is the sorted list the joins
intersect, as before. The facts, and with them every verdict, are the
same.

| Locals | `main` s | branch s | `main` MiB | branch MiB |
| ---: | ---: | ---: | ---: | ---: |
| 4,000 | 3.60 | 0.92 | 74.0 | 78.8 |
| 16,000 | 52.63 | 3.86 | 195.6 | 206.2 |

The assembly is identical. A first version kept the facts in hash
tables: linear, but it made ordinary functions, whose states hold a few
dozen facts, 35-50% slower to compile with the native back end in a
debug build; the dense lists cost no more than the sorted list there
(below). The checker's tests inject every kind of error it reports:
values missing from a clobbered register, two live values in one
register or one spill slot, a slot overwritten while a copy of it lives,
an address of the wrong values or with a changed base (`Missing`); a
value in the wrong class, a memory-to-memory copy (`Shape`); a `lea` with
a displacement (`NotAMove`); a missing copy (`Order`); and, added here, a
function of another number of blocks (`Blocks`) and a value live into a
landing pad kept across its guarded call in a register the call
clobbers. `the_checker_takes_linear_time_in_the_values_live_at_once`
pins the checker alone at 16,384 live values against 4,096: 3.1 times
the processor time (bound 8); the sorted list took 14.6 to 15.7 times.

### The interpreter's memory

Reproduced: `--interpret` of a program with 16 MiB of static data peaked
192 MiB above an empty program on `main`, 12.0 bytes per byte (64 MiB of
`.bss`: 11.98). An object's bytes are now two arrays, the bytes and
their tags, and an object gets its third array, the provenance of each
pointer fragment, only once it holds a pointer with provenance; a byte
of data costs two bytes.

| Program | `main` MiB | branch MiB |
| --- | ---: | ---: |
| empty | 27.2 | 27.5 |
| 1 MiB static data, `memset` | 39.0 | 29.3 |
| 4 MiB | 75.2 | 35.2 |
| 16 MiB | 219.2 | 59.0 |
| 64 MiB `.bss`, read | 793.2 | 153.1 |
| 16 MiB `malloc`, written | 219.7 | 59.7 |
| 16 MiB `calloc` of structures | 219.6 | 59.7 |
| 200,000 `malloc`ed list nodes | 81.5 | 82.0 |

(The smaller of two interleaved runs.) A list of small heap nodes that
each hold a pointer costs 0.6% more: each object needs a provenance array
and its record grew by two slices. The
results are byte-identical (the sweep below runs every program fixture
and every fourth `execute` test under the interpreter). Not done:
materializing `.bss` lazily. Zeroed pages would stay untouched if the
arena handed out memory it knows to be zero, but its regions start
uninitialized on purpose (Miri then reports a read of an unwritten
byte), and a global's initializer writes every tag, so the 64 MiB
`.bss` above still costs its tags.
`compile_resources::tests::interpreted_data_costs_few_bytes_per_byte`
bounds the peak at four bytes per byte of data (the branch: 2.0; `main`
fails).

### The syntax tree through the back end

Not changed: no narrow form is clearly safe. The token array is already
freed when parsing ends, and provenance (15 MiB for SQLite) is read by
every diagnostic reported after code generation (`report_late` with a
source). What stays is the syntax tree and the semantic facts in the
translation-unit arena (about 190 MiB for SQLite, about 113 MiB of it in
large blocks with regions of their own, which could be returned one by
one). But lowering and the back end run inside one retry
(`with_optional_retention`: a refused attempt lowers the unit again
without the optional roots), so the facts are needed until the back end
has finished, and `--interpret` reads them again afterwards
(`hosted_main_arguments`). Returning the large blocks after that point
would need an unsafe release of `&'tu` slices that the type system cannot
prove unshared (the IR and the diagnostics may hold `'tu` references),
which is the arena split this record already judged out of scope. The
measured potential is unchanged: about 113 MiB during code generation
for SQLite, none of it before the back end has finished.

### Processor time and output identity

Median user plus system seconds of five interleaved runs of `main`, the
A/A copy and the branch, with the minimum of each and the peaks (MiB,
`main` / branch); the machine's load was that of two other agents'
builds and test runs throughout:

| Input and mode | `main` | A/A | branch | branch / `main` | A/A / `main` | minimum (`main` / A/A / branch) | peak |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| sqlite3 `-fsyntax-only` | 4.72 | 4.91 | 4.63 | -1.9% | +4.0% | 3.67 / 3.74 / 3.91 | 347.8 / 338.0 |
| sqlite3 `-c --backend=native` | 9.52 | 9.69 | 9.33 | -2.0% | +1.8% | 8.45 / 8.30 / 8.29 | 347.7 / 337.8 |
| quickjs `-c` (LLVM) | 5.29 | 5.60 | 5.38 | +1.7% | +5.9% | 4.62 / 4.75 / 4.62 | 388.2 / 389.2 |
| onelua `-c --backend=native` | 3.31 | 3.15 | 3.22 | -2.7% | -4.8% | 2.87 / 2.80 / 2.73 | 148.1 / 144.2 |
| shell `-fsyntax-only` (7 runs) | 1.63 | 1.59 | 1.64 | +0.6% | -2.5% | 1.36 / 1.33 / 1.54 | 123.3 / 120.1 |

The branch is within the A/A spread. Processor time on this machine
resolves nothing finer, so the compile-time audit's exact instruction
counter (`compile-time-audit-data/icount.c`, single-stepping, address
randomization off) counted `benches/c/bytecode.c`: with
`--syntax-only` 45,834,022 instructions on `main` and 45,578,216 on
the branch (-0.56%); with `--emit=asm --backend=native --opt=bcc` 112,771,667
and 113,139,733 (+0.33%; the dense lists are sorted into the list
the joins read at the end of each block, which the sorted list did not
need). The hash-table checker had counted 123,398,707
there (+9.4%), which is why it was replaced.

Byte identity against `main` (standard output, standard error, exit
status and object files): every fourth `gcc.c-torture/compile` source
(GCC 15.2) with `-fsyntax-only` under both identities, `--emit=ir`,
`--emit=asm --backend=native` with and without `--opt=bcc`, direct native
and LLVM objects and `-E`; every fourth `execute` source with the same
code-generation modes and `--interpret`; the 747 diagnostics fixtures
with their `.args` under both identities, with `-fsyntax-only` and with
`-E`; and the 223 program fixtures with `--emit=ir`, both assembly modes,
both objects, `-fsyntax-only` and `--interpret` under both identities:
11,440 comparisons, all identical, of which 3,054 failed alike (an
`execute` test the interpreter refuses, a fixture that expects an
error). The native modes (3,327 comparisons) were run again with the
final checker: all identical.

### Tests

- `compile_resources::tests::nested_and_listed_attributes_stay_linear`
  and `interpreted_data_costs_few_bytes_per_byte` (above);
- `parsing::tests::expressions::type_name_scans_skip_recorded_groups_exactly`
  (the parser's scan against the old one);
- `backend::native::tests::allocation::the_checker_takes_linear_time_in_the_values_live_at_once`,
  `the_checker_rejects_a_function_of_other_blocks` and
  `landing_pads::the_checker_rejects_a_pad_value_the_call_clobbers`.

The scratch files of this follow-up (inputs, binaries, logs and the
measurement scripts `m.sh`, `ident.sh` and `sample.py`, a ptrace stack
sampler used because `perf` is not permitted here) are in
`build/scratch.perf2` on the measuring machine.

### Review round

An independent review of the branch confirmed the identity and the
figures above and found the following, each fixed with a test that fails
without the fix:

- **A `realloc` that could not copy a pointer stopped the interpreter.**
  The new object's provenance array was made during the copy, after the
  allocation had succeeded, so failing to get it stopped the program
  (status 70) where `main` returns null with the old object intact. The
  allocators that copy (`realloc`, `strdup`) now get the array before
  they copy and fail as a failed allocation does without it
  (`realloc_that_cannot_copy_a_pointer_returns_null`, with the failure
  injected by a test-only switch). Every other allocation a program can
  see fails as on `main`; a store or copy that needs an array it cannot
  get, with no C-visible failure, still stops the program by name.
- **A failed allocation kept its bytes** when its tags could not be had;
  it now drops them
  (`an_allocation_that_fails_part_way_returns_what_it_got`).
- **Copying one plain byte from an object that held a pointer elsewhere**
  gave the destination a provenance array for all of it (16 MiB
  destination: 188.4 MiB peak, 60.4 MiB without the pointer). The array
  is now made only when the bytes copied hold a pointer with provenance:
  61.4 MiB, and 61.3 MiB without the pointer; `main` 220.3 MiB for both
  (`copying_plain_bytes_makes_no_provenance_array`).
- **A compound literal at the bottom of nested attributes**
  (`sizeof((int){8})`) kept the parser's scan quadratic, because a brace
  kept every enclosing group from being recorded (0.21, 0.67 and 2.67 s
  at 2,048, 4,096 and 8,192 levels). A group holding braces that close
  again inside it, none while a group opened after the brace is still
  open, cannot end the scan or change what is open around it, so it is
  now recorded: 0.12, 0.25 and 0.40 s (`main`: 19.3 s at 2,048 levels and
  the 3 GiB cap beyond). The test's random inputs now hold balanced
  braces, and at least a hundred of the recorded groups in them hold a
  brace; the resource test has the shape too.
- **The interpreter's resource test passed when interpretation failed**
  (a program the interpreter refuses peaks low): both of its runs must now
  exit with status 0, and the attribute test compiles its reference run
  as well.
- **The checker listed a location once per refill**, so the facts listed
  at the end of a block could be one location's values many times over
  before they were deduplicated (2,048 additions to one location: a
  2,097,152-slot buffer). Each location is now listed once
  (`a_refilled_location_is_listed_once`).
- **Two checker tests did not isolate their checks.** The landing-pad test
  still passed with the pad started from the block's end state, and the
  wrong-class test with `placed` bypassed. Two tests taken from the review
  isolate them (`the_checker_starts_a_pad_from_the_state_after_its_call`,
  `the_checker_rejects_an_instruction_writing_a_register_of_the_wrong_class`),
  and a third covers the comparison of an instruction with its rewritten
  form, which no test did
  (`the_checker_rejects_an_instruction_changed_beyond_its_registers`).

Each of the checker's checks was disabled in turn and the tests run:
`Blocks` fails `the_checker_rejects_a_function_of_other_blocks`; `Order`
(both of its checks) `the_checker_rejects_a_copy_within_the_wrong_spill_slot`;
`NotAMove` `an_inserted_lea_with_a_displacement_is_not_a_move`; `placed`
the wrong-class test above; the comparison the test above it; `Missing`
(`holds`) ten tests; the pad's state only
`the_checker_starts_a_pad_from_the_state_after_its_call`; the single
listing `a_refilled_location_is_listed_once`. The same was done for the
interpreter's three fixes and the parser's two brace rules, each failing
its test.

The branch was then merged with `main` (diagnostics in reading order,
#542; `target_clones` multiversioning, #546). On the merged tree, against
a binary of the merged `main`: `--interpret` of every `gcc.c-torture`
`execute` source and every program fixture under both identities, and
the 24 malformed-attribute inputs, are byte-identical (4,212
comparisons); the `target_clones` tests pass; and
`scripts/multiversion_differential.py` at seeds 1 to 30 gives the same
counts for the branch as for `main` (every arm passing on all 30, the
four interlinking checks agreeing on 28).
