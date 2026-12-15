Research date: 2026-12-15.

How much compile time and memory the 32 merges since the 2026-12-11
survey baseline (`518120661`, PR #493) to `9026cc008` (PR #527) cost,
measured together, and what of it could be attributed and fixed.

**Result.** The front end did not regress in the release build: CI's
Criterion benchmarks on the faster runner class are within ±3% of 11
December or faster. Exact instruction counts of the dev build find a
small, broad cost: +1.5% (Clang) and +1.8% (GCC) on a small program's
`--syntax-only`, spread over many PRs with no single cause above 0.2%,
and +2.7% (Clang) and +2.8% (GCC) through the native back end with
`--opt=bcc`. Of the back end's share, the IR verifier's unwind-aware
dominance check (#526), two whole-module scans (#513) and a lookup
before an opcode test in signaling-comparison relaxation (#509) were
work done for features the input does not use; three commits remove it,
which brings the Clang run's regression from +2.72% to +1.31% (fix
numbers below). The glibc unit touches about 3.8 MB (7%) more memory
under GCC's identity. CPU time on this machine resolves none of these
effects.

## Method

### Why not CPU time

The machine is a shared 8-vCPU virtual machine whose load average was
13-20 throughout (other agents' builds and test sweeps, and this audit's
own tracers). An A/A
control, a byte-identical copy of the baseline binary run as a third
arm, differed from the baseline by -19% to +21% in minimum CPU time over
11 interleaved, `taskset`-pinned repetitions (table below); no
base/main difference fell outside that band. The 2026-12-13 timing
record found 3-12% on a quieter day. Hardware counters are unavailable
(`perf_event_paranoid` is 4), and neither Valgrind nor QEMU is
installed.

### Exact instruction counts by single-stepping

A 46-line tracer (`compile-time-audit-data/icount.c`) runs the compiler
under `ptrace`, single-steps every thread from `exec` to exit with
address-space randomization off, and counts user-mode instructions. The
count is deterministic: `--syntax-only bytecode.c` counted 45,881,061
twice; across all runs one binary's count varied by at most 0.03%
(the native+`--opt=bcc` run of the baseline: 111,254,839 to
111,283,500), which is the noise floor of every count below. It runs at
about 100,000 instructions a second under this load, so only small
inputs are affordable: `benches/c/bytecode.c` is 45 million instructions
with `--syntax-only` and 111 million through the native back end with
`--opt=bcc`, of which 24 million are start-up.

Three variants attribute the counts:

- **Phase counts** (`icount2.c`): instructions executed inside the
  outermost activation of named functions (`parse_translation_unit`,
  `analyze_translation_unit`, `lower_with_options`, `optimize`,
  `lower_abi`, `verify_module`, `emit_assembly_with`, ...).
- **Instruction-weighted profiles**: the address of every 1,009th
  instruction, symbolized with `nm`. Deterministic, but a function's
  share aliases with loop periods, so differences under about 50,000
  instructions between two binaries are not meaningful.
- **Exact caller counts** (`callers.c`): a breakpoint on one function's
  entry records the return address of every call. The dev build keeps no
  frame pointers, so this replaces call stacks.

### What the dev profile means here

The preamble forbids `--release` (fat LTO); `Cargo.toml` defines no
other optimized profile. Both binaries are dev builds (Rust 1.100.0,
pinned LLVM 23.1.5), `main` built in this worktree and the baseline in
a detached one, copied to `build/scratch.perf/`. The dev build inflates
call-heavy code (no inlining; `core::ub_checks` precondition checks on
every slice construction) and runs the IR verifier after lowering, ABI
lowering and every optimizer pass that changed a function, where a
release build verifies once per module. A release-build effect is
therefore smaller than the dev-build counts here, by an unknown factor.
CI's release-build Criterion numbers are the second source.

### Memory

Peak resident set (`wait4`'s `ru_maxrss`) and minor page faults. The
fault count is stable to about ±40 per run (0.3% of the glibc unit's
13,000), so it measures touched memory in 4 KiB pages more finely than
the peak, which the arenas' 2 MiB commit steps quantize. An `strace` of
`mmap`/`mprotect` gives exact commit per region.

### Inputs

`benches/c` (each program), a unit including 49 glibc 2.43 headers under
`_GNU_SOURCE`, synthetic inputs (2,000 and 10,000 functions; 2,000 and
10,000 statements in one function; 2,000 and 10,000 expression
statements, half of them calls; 2,000 struct definitions with accessors;
5,000 macro-heavy initializers; 2,000 nested `if` blocks and a 2,000-deep
parenthesized expression), and a 48-line mix of all of these for exact
counts (`mixed.c`). Phases: `-E`, `--syntax-only`, `--emit=ir` without
and with `--opt=bcc`, `--emit=asm --backend=native` without and with
`--opt=bcc`, and `-c --llvm-opt=O0`, under the Clang and GCC identities.

## Exact counts

Instructions of the dev build, baseline `518120661` against `9026cc008`
(noise floor ±0.03%):

| Input and phase | Identity | baseline | main | change |
| --- | --- | ---: | ---: | ---: |
| `--version` | - | 5,651,410 | 5,691,403 | +0.71% |
| `-E` of `int x;` | Clang | 24,124,432 | 24,191,136 | +0.28% |
| `--syntax-only` of `int x;` | Clang | 24,275,757 | 24,355,148 | +0.33% |
| `--syntax-only bytecode.c` | Clang | 45,188,550 | 45,881,061 | +1.53% |
| `--syntax-only bytecode.c` | GCC | 48,791,761 | 49,685,067 | +1.83% |
| native, `--opt=bcc`, `bytecode.c` | Clang | 111,267,821 | 114,290,835 | +2.72% |
| native, `--opt=bcc`, `bytecode.c` | GCC | 114,845,261 | 118,078,761 | +2.82% |
| native, `--opt=bcc`, `mixed.c` | Clang | 248,513,839 | 254,811,444 | +2.53% |

Two intermediate dev builds kept by the 12 and 14 December surveys
place the front end's creep (Clang, GCC):
45.19 M / 48.79 M at the baseline, 45.57 M / 49.27 M at `1d5c04dd2`
(#507, 12 December), 45.73 M / 49.57 M at `5182d6a62` (#520,
14 December), 45.88 M / 49.69 M at `main`. It grows with each batch of
merges rather than at one; the per-PR binaries kept under
`build/scratch.*/bcc-rust-pr5NN` were built from PR heads with differing
settings (their fault counts on one input vary by 2,000 between runs) and
were not used.

### By phase

Inclusive counts of `--emit=asm --backend=native --opt=bcc bytecode.c`
under Clang; "fixed" is this branch:

| Phase | baseline | main | change | fixed | change |
| --- | ---: | ---: | ---: | ---: | ---: |
| whole run | 111,254,839 | 114,286,531 | +2.72% | 112,711,779 | +1.31% |
| parsing (with preprocessing) | 22,607,794 | 22,680,658 | +0.32% | 22,680,658 | +0.32% |
| semantic analysis | 13,239,073 | 13,815,671 | +4.36% | 13,815,671 | +4.36% |
| lowering (debug-build verification included) | 6,977,828 | 7,283,869 | +4.39% | 7,169,970 | +2.75% |
| object-size resolution | 43,190 | 43,193 | 0 | 43,193 | 0 |
| optimizer (verification after passes included) | 41,778,586 | 43,375,502 | +3.82% | 42,267,806 | +1.17% |
| tail-call marking (new, #513) | - | 50,670 | - | 10,602 | - |
| ABI lowering | 1,785,881 | 1,978,748 | +10.80% | 1,823,844 | +2.13% |
| `verify_module` (once per module, as in release) | 1,126,922 | 1,280,759 | +13.65% | 1,157,774 | +2.74% |
| native code generation | 13,681,232 | 13,719,187 | +0.28% | 13,679,365 | -0.01% |

The same split for `mixed.c` (48 lines: structures, functions, one long
function, macros), Clang:

| Phase | baseline | main | change | fixed | change |
| --- | ---: | ---: | ---: | ---: | ---: |
| whole run | 248,513,839 | 254,811,444 | +2.53% | 252,572,645 | +1.63% |
| parsing (with preprocessing) | 45,821,161 | 46,161,380 | +0.74% | 46,161,380 | +0.74% |
| semantic analysis | 46,649,054 | 48,554,227 | +4.08% | 48,554,227 | +4.08% |
| lowering | 22,172,334 | 23,205,755 | +4.66% | 22,942,502 | +3.47% |
| optimizer | 64,110,130 | 66,284,994 | +3.39% | 64,872,299 | +1.19% |
| tail-call marking | - | 98,318 | - | 30,024 | - |
| ABI lowering | 3,613,972 | 3,940,231 | +9.03% | 3,698,194 | +2.33% |
| `verify_module` | 2,123,220 | 2,380,920 | +12.14% | 2,190,873 | +3.19% |
| native code generation | 53,782,037 | 53,899,786 | +0.22% | 53,832,704 | +0.09% |

## Attribution

**The IR verifier (#526, `4d3550172`).** To check dominance across
unwind edges, `Verifier::dominance` built a control-flow graph in which
each block ending in `try` is split at its guarded call, and asked for
every operand which node of that graph its use and its definition lie
in. It did both for every body, including the ones without a `try`,
and also read each instruction's data again to test for `try`; the
structure check read each instruction twice to test the new tail-call
marker. Exact call counts on `bytecode.c`: `Body::inst` 36,282 → 43,634
calls, of them +2,831 from `dominance` and +2,831 from `structure`;
4,088 new reads of the per-block split table. The verifier runs once per
module for IR, assembly and native output and before the LLVM back end
in every build, and in dev builds
after lowering, ABI lowering and each optimizer pass that changed a
function, so this cost fell on every function compiled. `verify_module`
alone: +13.7%.

**Whole-module scans for absent features (#513, `7d75c4f72`,
`b2d50aca7`).** `Module::returns_twice_escapes` reads every instruction
of every body looking for the address of a returns-twice function; the
tail-call pass added a fifth caller, beside the native and LLVM back
ends, the always-inline expansion and the inliner.
The ABI's new `musttail` check read every instruction too. Together:
1,118 `Body::inst` calls on `bytecode.c`, none of which can find
anything in a module that declares no returns-twice function and marks
no call `musttail`.

**Signaling-comparison relaxation (#509, `445d56cea`).**
`known_bits::quiet` runs for every instruction of every block the pass
visits and looked the instruction's folded constant up before checking
whether it is a floating comparison at all.

**Semantic analysis (+4.4% on `bytecode.c`), not fixed.** No single
function accounts for more than about 0.1 million of the 0.58 million
instructions. Exact call counts find the hardbool (#504) and C23
`bool`-enumeration (#505) checks consulted on every conversion of a
program that uses neither: 571 calls of `converts_as_bool`, 410 of
`TypeInterner::hardbool`, 592 more of `non_atomic` and 1,593 more reads
of the type table on `bytecode.c`. Each is two or three table reads
(about 25,000 instructions in all here); a per-unit "any hardbool type"
gate would remove them at the cost of one more piece of interner state,
which the gain does not pay for. The rest is spread over functions whose
call counts did not change and which grew a little each.

**Start-up (+0.3%), not fixed.** `--version` grew by 40,000 instructions:
static-PIE relocation of the larger `.data.rel.ro` (+85 KB, about 39,000
instructions), LLVM's option registration, and clap's argument table
(PR #517, #522 and #524 added options). Predefined macros are unchanged
(`-dM` lists the same 392 and 396 macros).

**Native code generation, preprocessing and parsing: no regression.**
Native code generation is within 0.3%; the register
allocator's symbolic checker, which grew a little for landing pads
(#527), runs only in debug builds. CI's Criterion numbers below show
the release front end unchanged.

## Fixes

Each keeps the output byte-identical: over the 177 `tests/fixtures/programs`
sources, the 17 `benches/c` programs and the lowering fixture, under both
identities, with `--emit=ir`, `--emit=ir --opt=bcc`, `--emit=asm
--backend=native` and `--emit=asm --backend=native --opt=bcc`, all 1,560
runs gave the same standard output, standard error and exit status as
`main`.

| Commit | Change | Exact effect on `bytecode.c` |
| --- | --- | --- |
| `perf(ir): Verify bodies without try on their own control-flow graph` | A body with no guarded call uses its own control-flow graph and its blocks as nodes; each instruction is read once in the structure check. | `Body::inst` calls 43,634 → 37,972; `verify_module` 1,280,759 → 1,157,774 instructions |
| `perf(ir): Skip whole-module scans for absent returns_twice and musttail` | `returns_twice_escapes` answers false at once in a module that declares no returns-twice function; the `musttail` check reads only the instruction before each block's terminator, the only place the verifier allows a marked call. | scan calls 1,118 → 16; ABI lowering 1,978,748 → 1,823,844, tail-call marking 50,670 → 10,602 |
| `perf(optimizer): Test the opcode before the constant in quiet` | `known_bits::quiet` tests for a floating comparison before looking up a folded constant. | optimizer 42,554,652 → 42,267,806 instructions |

All three together, native with `--opt=bcc` (Clang): `bytecode.c`
114,286,531 → 112,711,779 instructions (-1.38%), which leaves +1.31% over
the baseline instead of +2.72%; `mixed.c` 254,811,444 → 252,572,645
(-0.88%), +1.63% over the baseline instead of +2.53%.

Because the third commit touches the optimizer and all three run on
every compilation, the branch's binary also went through
`scripts/gcc_identity_differential.py`, seeds 1 to 1,000 of round one and
of `--shapes r2`, both identities (`build/scratch.perf/surv/diff-*`): no
finding in any arm (round one: 1,000 GCC-identity programs, 543 the
Clang identity takes; round two: 1,000 and 932). The GCC torture
`execute` survey on arms A1 and B1, recursive, both identities, gives
the same class for each of the 1,890 sources with `main` and with this
branch: Clang identity 1,650 / 1,651 passes, GCC identity 1,734 / 1,736,
as in the 13 December record.

None of these is a complexity bug: each removes a constant amount of
work per instruction or per function, so no processor-time ratio test
was added.

## CPU time and peak memory

Minimum CPU seconds (user + system) of 11 interleaved runs pinned to one
core, with the A/A control; the dev build. "syntax" is `--syntax-only`,
"ir" `--emit=ir`, "ir-opt" with `--opt=bcc`, "native" `--emit=asm
--backend=native`, "native-opt" with `--opt=bcc`, "llvm-O0" `-c
--llvm-opt=O0`; "benches17" is the 17 `benches/c` programs in one
invocation:

| Input and phase | Identity | baseline | main | A/A | main/baseline | A/A/baseline |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| glibc -E | Clang | 0.640 | 0.667 | 0.546 | +4.2% | -14.6% |
| glibc syntax | Clang | 0.788 | 0.959 | 0.901 | +21.8% | +14.4% |
| glibc native-opt | Clang | 0.975 | 1.033 | 1.117 | +5.9% | +14.6% |
| benches17 syntax | Clang | 0.436 | 0.417 | 0.353 | -4.4% | -19.2% |
| funcs2k ir-opt | Clang | 0.894 | 0.937 | 0.995 | +4.8% | +11.3% |
| funcs2k native-opt | Clang | 1.175 | 1.213 | 1.152 | +3.2% | -1.9% |
| funcs2k llvm-O0 | Clang | 0.764 | 0.852 | 0.817 | +11.6% | +7.0% |
| stmts2k native | Clang | 0.481 | 0.460 | 0.512 | -4.2% | +6.6% |
| stmts2k native-opt | Clang | 0.520 | 0.610 | 0.602 | +17.4% | +15.7% |
| exprs2k syntax | Clang | 0.158 | 0.161 | 0.146 | +1.8% | -7.8% |
| exprs2k ir | Clang | 0.197 | 0.195 | 0.187 | -0.8% | -5.0% |
| exprs2k native-opt | Clang | 0.378 | 0.407 | 0.431 | +7.5% | +13.9% |
| structs2k syntax | Clang | 0.790 | 0.770 | 0.735 | -2.6% | -7.0% |
| macros5k -E | Clang | 1.421 | 1.353 | 1.438 | -4.8% | +1.2% |
| deep native-opt | Clang | 0.508 | 0.498 | 0.459 | -2.0% | -9.8% |
| glibc -E | GCC | 0.689 | 0.731 | 0.756 | +6.1% | +9.7% |
| glibc syntax | GCC | 1.004 | 1.027 | 1.063 | +2.3% | +5.9% |
| glibc native-opt | GCC | 0.863 | 0.923 | 0.971 | +6.9% | +12.4% |
| benches17 syntax | GCC | 0.217 | 0.219 | 0.249 | +0.9% | +14.8% |
| funcs2k ir-opt | GCC | 0.909 | 0.979 | 0.853 | +7.6% | -6.1% |
| funcs2k native-opt | GCC | 1.377 | 1.298 | 1.196 | -5.7% | -13.1% |
| funcs2k llvm-O0 | GCC | 0.813 | 0.876 | 0.869 | +7.7% | +6.8% |
| stmts2k native | GCC | 0.513 | 0.610 | 0.616 | +18.9% | +20.1% |
| stmts2k native-opt | GCC | 0.672 | 0.625 | 0.618 | -7.0% | -8.0% |
| exprs2k syntax | GCC | 0.150 | 0.172 | 0.181 | +14.4% | +20.6% |
| exprs2k ir | GCC | 0.212 | 0.216 | 0.215 | +2.0% | +1.4% |
| exprs2k native-opt | GCC | 0.405 | 0.380 | 0.353 | -6.1% | -12.8% |
| structs2k syntax | GCC | 0.630 | 0.677 | 0.604 | +7.4% | -4.2% |
| macros5k -E | GCC | 1.351 | 1.440 | 1.285 | +6.6% | -4.9% |
| deep native-opt | GCC | 0.432 | 0.468 | 0.473 | +8.3% | +9.4% |

Peak resident memory moved by +0.2% to +1% on the synthetic inputs and
by 0.5-1.3 MB (2-5%) on the `benches/c` programs, which is the larger
binary's text (`.text` +1.1 MB, `.eh_frame` +0.2 MB) rather than data:
the arenas commit the same bytes for those inputs (`strace` of
`mprotect`), and an empty file faults in 26 more pages. The glibc unit
under `--syntax-only` touches more data: minor faults 13,056 → 14,015
(GCC, +7.3%) and about 11,350 → 11,900 (Clang, +4.8%), peak resident set
56.3 → 60.6 MB (GCC) and 52.1 → 54.7 MB (Clang). Its translation-unit
arena and the arena created last each commit one more 2 MiB step. Under
GCC's identity the two kept intermediate builds fault about 13,480 times
(`1d5c04dd2`, after #507) and 13,370-13,490 (`5182d6a62`, after #520), so
about 400 of the 960 pages came with #496-#507 and the rest after #520;
it was not attributed further. The syntax-tree node
sizes and the size assertions on `ExpressionInfo`, `EntityRecord`, the
initializer plans, `ssa::Op` and `InstData` are unchanged since the
baseline.

## CI's Criterion numbers

The `Benchmarks` job (release build) uploads Criterion's estimates. Its
runners fall into two classes about 1.4 times apart in speed, so the
comparison takes the faster class on both sides: runs 48695427647
(`d36736af1`) and 48764632647 (`51aed0a3c`) on 11 December, and
49395377290 (`2692fbd15`) and 49496420211 (`4118aaf06`) on 14-15
December, the minimum of each pair. Within a pair the medians differ by
0.6% and 2.1% (at most 8-10%).

| Benchmark | Dec 11 (ms) | Dec 14-15 (ms) | change |
| --- | ---: | ---: | ---: |
| Lexer / macro-heavy workload | 93.9 | 91.1 | -3.0% |
| Lexer / mixed C99 workload | 264.7 | 264.2 | -0.2% |
| Lexer / one million lines | 489.9 | 454.3 | -7.3% |
| Parser / macro-heavy workload | 1269.9 | 1282.4 | +1.0% |
| Parser / mixed C99 workload | 855.5 | 853.1 | -0.3% |
| Parser / one million lines | 1070.4 | 1057.2 | -1.2% |
| Parser only / declaration-heavy workload | 63.3 | 62.8 | -0.7% |
| Parser only / expression-heavy workload | 42.8 | 42.7 | -0.3% |
| Parser only / macro-heavy workload | 429.4 | 424.5 | -1.2% |
| Parser only / mixed C99 workload | 223.7 | 224.8 | +0.5% |
| Parser only / one million lines | 227.7 | 228.8 | +0.5% |
| Preprocessor / macro-heavy workload | 666.1 | 678.1 | +1.8% |
| Preprocessor / mixed C99 workload | 621.2 | 626.5 | +0.8% |
| Preprocessor / one million lines | 846.1 | 834.3 | -1.4% |
| Preprocessor allocations / empty macro calls | 8.4 | 8.2 | -2.8% |
| Preprocessor allocations / nested reused arguments | 35.2 | 36.0 | +2.2% |
| Preprocessor allocations / single string literals | 5.6 | 5.2 | -6.6% |
| Semantic analysis / declaration-heavy workload | 626.1 | 624.0 | -0.3% |
| Semantic analysis / expression-heavy workload | 678.8 | 667.9 | -1.6% |
| Semantic analysis / macro-heavy workload | 2908.9 | 2835.2 | -2.5% |
| Semantic analysis / mixed C99 workload | 4103.6 | 3877.2 | -5.5% |
| Semantic analysis / one million lines | 4726.1 | 4280.9 | -9.4% |

The job measures the lexer, preprocessor, parser and semantic analysis
only; nothing in CI times lowering, the optimizer or a back end.

## What is left

- Semantic analysis on a small program, +4.4% in the dev build, spread
  thin; the hardbool and `bool`-enumeration checks are a measurable but
  small part (above).
- The optimizer's remaining +1.17% (489,220 instructions) on
  `bytecode.c`, with no function standing out in the exact profiles once
  the verifier runs and scans are gone; part of it is the dev build's per-pass verification,
  which a release build does not do.
- The glibc unit's extra 3.8 MB under GCC's identity.
- A release-build measurement of the back half. Doing it needs either an
  optimized profile without fat LTO (for example `[profile.profiling]`
  inheriting `release` with `lto = false` and `codegen-units = 16`) or a
  quieter machine, and a CI job that times lowering, `--opt=bcc` and the
  native back end, which the Criterion suite does not.

The tracers are in `compile-time-audit-data/` (`cc -O2 -o icount
icount.c`; each file's first lines give its usage). They need
`ptrace` of a child, which `kernel.yama.ptrace_scope` 1 allows, and no
other privilege.
