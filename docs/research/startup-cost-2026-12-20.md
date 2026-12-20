Research date: 2026-12-19 to 2026-12-20.

What every invocation of bcc pays before and around the work its input
needs, where that goes, and what removing transparent huge pages from
small compilations saved.

**Result.** The largest fixed cost bcc could remove was its own: every
arena region asked the kernel for transparent huge pages when it was
reserved, so the first byte written to each of a compilation's dozen-odd
regions made the kernel find and zero a 2 MiB page, or, with free memory
fragmented, try and fail to compact memory for one. A region now uses
ordinary pages until it needs more than 8 MiB and asks for huge pages
only then (`vm::HUGE_PAGES_AFTER`); a block allocated larger than that in
one go is advised from its start. On this machine that takes 1.0 to 3.7 ms of
processor time off each small compilation (14-30% of it; system time about
halves) and 8 to 17 MiB off its peak resident set, in every mode and
personality, with identical output; large inputs keep their huge pages and
their times and peaks. The other fixed costs are the debug build's process
start (static-PIE relocation, LLVM's static constructors, clap), the native
back end's run of the bundled clang as its assembler (about 5 ms), and,
for a file that includes the C library's headers, reading them: none of
them is a cheap, output-neutral change, and each is recorded below.

A finding beyond the start-up cost: on this machine huge pages do not pay
even on large inputs. Its free memory is fragmented, so a fault in an
advised region stalls in direct compaction (Ubuntu's `defrag=madvise`) and
then falls back to an ordinary page. The SQLite amalgamation's
`-fsyntax-only` took 4.9 s of processor time with huge pages allowed and
3.5 s without (1.3 s against 0.14 s of system time), with the same user
time and peak. Whether they gain anything where the kernel has huge pages
to give (a fresh CI virtual machine) could not be measured here; the rule
keeps them for large regions, which leaves those exactly as they were.

## Method

- **Commits.** `main` is `a2c7e736c`; the change is `7343176d8` on it
  (later merged with `main` at `133c58fc8`, which brought #554).
- **Builds.** Dev-profile binaries only (`opt-level = 0`, Rust 1.100.0,
  pinned LLVM 23.1.5, statically linked): this machine may not build the
  release profile. Where a number would differ in a release build is said
  below.
- **Machine.** An 8-vCPU AMD EPYC virtual machine with 15 GiB of memory,
  Linux 6.8.0, shared with other agents' builds and tests. Transparent
  huge pages: `enabled` = `[madvise]`, `defrag` = `[madvise]`,
  `khugepaged/defrag` = 1; read, not changed. Free memory was fragmented
  (no free order-9 blocks in `/proc/buddyinfo`), so the kernel granted
  few huge pages and the state changed over the session.
- **Processor time.** A harness (`bench.py`, below) forks each command,
  sets `PR_SET_THP_DISABLE` for the "no THP" arms, execs it with output to
  `/dev/null`, and reads user and system time, minor faults and peak
  resident set from `wait4` (which includes the children a driver waits
  for, so GCC's and Clang's `cc1`/`as`/`ld` and bcc's assembler and linker
  runs are counted). Every arm runs once per round, rounds alternate their
  order, and the whole run sits in one
  `systemd-run --user --scope -p MemoryMax=2G -p MemorySwapMax=0`; one
  measurement ran at a time. Medians of 11 to 15 rounds for small inputs,
  3 to 7 for large ones; the tables give the interquartile range where it
  matters.
- **A/A.** A byte-identical copy of the `main` binary ran as a third arm
  of the final small-input matrix: its medians differed from `main`'s by
  0 to 8% (largest: `-c` of the ten-line function, 12.5 against 11.5 ms;
  the native back end on an empty file, 13.6 against 12.5 ms). Differences
  below that are noise.
- **Instructions.** The compile-time audit's ptrace tracer
  (`compile-time-audit-data/icount.c`) counted user-mode instructions and
  sampled every 211th instruction's address, symbolized with `nm`.
- **System calls.** `strace -f -T` and `strace -c -f -w`.
- **Huge-page attempts.** Per process, from `strace` of
  `madvise`/`mprotect`/`munmap`: the regions advised `MADV_HUGEPAGE` and
  the bytes committed inside advised ranges, each 2 MiB of which is one
  huge-page fault the kernel attempts. The global `thp_fault_alloc` and
  `thp_fault_fallback` counters in `/proc/vmstat` were read too, but other
  agents' processes move them, so they only show the host's state.
- **Inputs.** Small: an empty file, `int main(void){return 0;}`, a
  ten-line function, a function using `<stddef.h>`, and an autoconf
  `AC_CHECK_FUNC`-style probe including `<stdio.h>`, `<sys/types.h>`,
  `<stdlib.h>` and `<string.h>` ("probe"). Mid: Lua 5.4.7's `lapi.c`
  and the whole of Lua as one unit (`onelua.c`). Large, from the memory
  audit's list (`compile-memory-audit-data/inputs.list`, regenerated with
  its `inputs.py`): the SQLite 3.47.2 amalgamation, 50,000 functions, one
  function of 100,000 statements, a 1,000,000-element array and a
  2^16-deep expression.
- **Modes.** `-fsyntax-only`, `-E`, `-c` through LLVM and the native back
  end, and a link (`-o a.out` of the source); bcc's own command line and
  the GCC and Clang personalities (bcc run as `gcc` and `clang`, where
  `-c` takes the LLVM back end). References: the pinned Clang 23.1.5
  (`target/llvm/bin/clang`) and the host's GCC 13.3.0.

## Where a small compilation's time goes

### Before: `main`, by mode

Median processor time (user + system, ms), minor faults and peak resident
set, with huge pages as this machine grants them, and with them refused
for the process (`PR_SET_THP_DISABLE`):

| Input | Mode | ms | ms, no THP | sys ms | sys, no THP | faults | peak MiB | peak, no THP |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| – | `--version` | 3.4 | | 2.0 | | 1,156 | 15.8 | |
| empty | syntax | 6.5 | 5.9 | 4.2 | 2.1 | 1,300 | 30.0 | 23.6 |
| ten lines | syntax | 10.9 | 7.2 | 5.5 | 3.7 | 1,390 | 38.1 | 27.5 |
| probe | syntax | 76.4 | 73.0 | 11.0 | 8.9 | 1,442 | 40.8 | 28.4 |
| empty | `-E` | 6.8 | 6.1 | 3.7 | 2.8 | 1,259 | 30.0 | 21.4 |
| probe | `-E` | 53.5 | 49.3 | 8.1 | 5.0 | 1,326 | 35.6 | 22.8 |
| empty | `-c`, LLVM | 8.8 | 7.0 | 4.9 | 3.1 | 1,479 | 38.8 | 31.1 |
| ten lines | `-c`, LLVM | 14.3 | 10.0 | 7.2 | 5.1 | 1,830 | 55.0 | 40.5 |
| empty | `-c`, native | 13.9 | 12.3 | 7.3 | 5.1 | 2,749 | 31.1 | 27.1 |
| ten lines | `-c`, native | 18.6 | 15.4 | 9.8 | 5.9 | 2,893 | 44.1 | 29.3 |
| `main` | link | 24.8 | 23.9 | 14.0 | 13.1 | 4,999 | 51.1 | 38.7 |
| probe | link | 94.4 | 92.4 | 23.9 | 18.4 | 5,071 | 57.0 | 41.4 |

With huge pages allowed the spread is wide: the third quartile of the
ten-line `-fsyntax-only` was 14.4 ms against a median of 10.9, and of
`main.c`'s 13.7 against 10.6, where without them it was within 1 ms of the
median. A fault the kernel cannot satisfy from free memory stalls in direct
compaction first.

### The breakdown

For an empty file under `-fsyntax-only` (6.5 ms on `main`):

- **Process start, 3.4 ms (`--version`).** The binary is static-PIE: no
  shared objects are loaded and LLVM is linked statically, so
  `LD_DEBUG=statistics` has nothing to report (there is no dynamic
  loader). A statically linked C "hello" starts in 0.9 ms here. bcc's
  `--version` executes 5.9 million instructions: clap building and
  checking its 300-odd options 42% (much of it `debug_asserts`, which only
  debug builds run), the static-PIE self-relocation of 72,646 relative
  relocations 16%, LLVM's static constructors (registering its `cl::opt`
  options) 15%, and Rust's debug-build precondition checks and the C
  library the rest; it touches 1,150 pages of the 96 MiB debug binary.
- **The compilation, about 2.5 ms on top with huge pages refused, plus
  0.6 to 4 ms for huge pages.** An empty unit executes 24.6 million
  instructions: lexing and preprocessing the predefined-macro prelude
  (about 400 definitions of the target and identity) and the arenas behind
  it about 40%, clap's full parse of the command line 18%, Rust's debug
  checks 26%; nothing of semantic analysis or the back ends runs. No back
  end is initialized for `-fsyntax-only` or `-E`: LLVM's target
  initialization (`LLVMInitializeX86*`) runs only when the LLVM back end
  is.
- **System calls: under 1 ms.** 119 calls in all; the arenas' reservations
  are 10 `mmap`s of 100 GiB plus 2 MiB (aligned by trimming, one `munmap`
  each), 10 `madvise(MADV_HUGEPAGE)`, 8 commits and 10 releases; the
  worker thread's 100 GiB stack is one `mmap`, one `mprotect` and one
  `madvise(MADV_NOHUGEPAGE)`, and returning its unused pages after parsing
  one `madvise(MADV_DONTNEED)`. Each took 4 to 40 µs under `strace -T`.
- **Huge pages.** Each of the 8 regions an empty unit writes commits a
  whole 2 MiB page (`mprotect` of 2,097,152 bytes), and the first write
  faults it in: zeroed if the kernel has one free, or after a failed
  compaction if not. Huge-page fault attempts per compilation on `main`:
  11 for an empty unit, 18 for the ten-line function under `-c`, 58 for
  the probe, 94 for `lapi.c` (counted per process from `strace`). The
  difference between the two columns above is this cost: 0.6 ms for an
  empty unit, 3.7 ms for the ten-line `-fsyntax-only`, 4.3 ms for its `-c`.
- **Teardown.** Regions are released with `munmap` as their arenas drop
  (10 calls, about 0.1 ms), the worker joins, and the C library runs its
  exit handlers (0.06 M instructions). Exiting without them would save
  under 0.2 ms, and the library interface must release everything anyway
  (the explorer and the tests run many compilations in one process), so
  nothing was changed here.
- **The worker thread and its stack** cost one `clone3` and the three
  stack calls above, about 0.1 ms: its 100 GiB reservation is
  `MAP_NORESERVE`, advised `MADV_NOHUGEPAGE`, and backed as it is touched.

Mode by mode on top of that (`main`, huge pages refused): `-E` costs what
`-fsyntax-only` does on these inputs; `-c` through LLVM adds 1 to 3 ms
(LLVM's target initialization, module construction and object emission);
the native back end adds about 5 ms more than LLVM, because on Linux it
writes assembly and runs the bundled clang as its assembler, a second
process start (`--native-object`, the direct ELF encoder, avoids it but is
opt-in for Linux); a link adds about 15 ms for clang and LLD. The probe's
70 ms is bcc lexing, preprocessing and parsing the C library's headers in a
debug build: 64 ms of user time against Clang's 5 ms. The compile-time
audit put the dev build's interpretive overhead at several times a release
build's, so most of that gap is the build; how much remains in a release
build was not measured.

### After: the branch against `main`

The final interleaved matrix (15 rounds, huge pages as this machine grants
them, all in one scope; "A/A" is the copy of `main`):

| Input | Mode | `main` ms | A/A ms | branch ms | change | sys `main` → branch | peak MiB `main` → branch |
|---|---|---:|---:|---:|---:|---|---|
| – | `--version` | 3.1 | 3.3 | 3.1 | | 1.8 → 2.0 | 15.8 → 15.9 |
| empty | syntax | 6.6 | 6.4 | 5.5 | −18% | 3.8 → 2.1 | 30.0 → 23.6 |
| `main` | syntax | 7.8 | 7.5 | 5.5 | −29% | 3.2 → 2.2 | 35.8 → 26.8 |
| ten lines | syntax | 7.8 | 8.4 | 6.1 | −21% | 3.7 → 2.1 | 38.1 → 27.5 |
| header | syntax | 8.4 | 8.6 | 6.3 | −25% | 5.2 → 2.7 | 38.5 → 27.8 |
| probe | syntax | 72.1 | 72.0 | 68.8 | −5% | 8.0 → 5.0 | 40.8 → 28.6 |
| empty | `-E` | 6.2 | 6.3 | 5.0 | −19% | 3.1 → 2.1 | 30.0 → 21.4 |
| probe | `-E` | 50.2 | 49.3 | 47.4 | −6% | 6.9 → 4.0 | 35.8 → 22.9 |
| empty | `-c`, LLVM | 8.0 | 8.0 | 6.5 | −19% | 4.2 → 2.8 | 38.8 → 31.1 |
| ten lines | `-c`, LLVM | 12.5 | 11.5 | 8.8 | −30% | 5.8 → 3.0 | 55.0 → 40.8 |
| probe | `-c`, LLVM | 77.3 | 76.0 | 71.9 | −7% | 11.0 → 6.9 | 57.0 → 41.7 |
| empty | `-c`, native | 13.6 | 12.5 | 11.2 | −18% | 8.1 → 6.0 | 31.1 → 27.1 |
| ten lines | `-c`, native | 16.8 | 15.6 | 13.0 | −23% | 8.0 → 5.1 | 44.1 → 29.3 |
| probe | `-c`, native | 79.5 | 77.9 | 79.7 | 0% | 12.4 → 9.8 | 46.3 → 29.7 |
| `main` | link | 23.6 | 23.8 | 21.9 | −7% | 12.9 → 12.0 | 51.1 → 38.7 |
| probe | link | 92.2 | 88.0 | 89.2 | −3% | 19.5 → 15.6 | 57.0 → 41.7 |

The GCC and Clang personalities gain the same: GCC's empty `-fsyntax-only`
7.3 → 5.8 ms, its ten-line `-c` 11.8 → 9.5 ms and peak 55.1 → 40.8 MiB;
Clang's empty `-fsyntax-only` 6.5 → 5.4 ms, its ten-line `-c` 11.0 →
8.9 ms. The branch's times with huge pages allowed equal `main`'s with
them refused (empty `-fsyntax-only`: 5.5 against 5.9 ms; ten-line `-c`:
8.8 against 10.0 ms), which is the whole of what refusing them gave. The
probe's minor faults rise from 1,434 to 3,119: its 13 MiB of arena memory
are now 4 KiB pages rather than 2 MiB ones, which costs less than the huge
pages' zeroing did.

What a compilation commits: the pipeline's small-compilation test now
holds every region of a small compilation to under 1 MiB of commit on
Linux, where it allowed 2 MiB per region before; strace counts 0 huge-page
attempts for an empty unit, the ten-line function and the probe, and 4 for
`lapi.c` (in 2 regions), against 11, 18, 58 and 94 on `main`.

### Against Clang and GCC

Same inputs and harness (medians, ms; Clang and GCC are optimized builds
with their drivers' children included; bcc is a debug build):

| Input | Mode | bcc `main` | bcc branch | Clang 23.1.5 | GCC 13.3 |
|---|---|---:|---:|---:|---:|
| – | `--version` | 3.1 | 3.1 | 4.3 | 1.2 |
| empty | syntax | 6.6 | 5.5 | 5.3 | 3.9 |
| ten lines | syntax | 7.8 | 6.1 | 6.0 | 3.7 |
| probe | syntax | 72.1 | 68.8 | 8.7 | 7.1 |
| empty | `-E` | 6.2 | 5.0 | 5.3 | 3.6 |
| empty | `-c` (LLVM) | 8.0 | 6.5 | 5.8 | 5.4 |
| ten lines | `-c` (LLVM) | 12.5 | 8.8 | 7.3 | 8.6 |
| `main` | link | 23.6 | 21.9 | 20.1 | 15.9 |

bcc's fixed cost per invocation is now Clang's to within a millisecond
even in a debug build; what separates them on real headers is the debug
build's speed at lexing and parsing them. Clang and GCC never ask for
huge pages, so their times do not move with the host's huge-page state.

## Huge pages on large inputs

Before the change, `main` with huge pages as granted and refused (median
of 3, processor time in seconds, peak MiB):

| Input | Mode | s | s, no THP | sys s | sys, no THP | peak | peak, no THP |
|---|---|---:|---:|---:|---:|---:|---:|
| SQLite | syntax | 4.87 | 3.54 | 1.29 | 0.14 | 345 | 340 |
| SQLite | `-c`, LLVM | 6.34 | 5.29 | 1.11 | 0.19 | 406 | 400 |
| SQLite | `-c`, native | 8.27 | 7.51 | 0.68 | 0.20 | 347 | 340 |
| 50,000 functions | syntax | 10.28 | 8.96 | 1.86 | 0.35 | 857 | 851 |
| 50,000 functions | `-c`, LLVM | 16.99 | 15.02 | 2.48 | 0.57 | 1,180 | 1,175 |
| 100,000 statements | syntax | 8.97 | 7.16 | 1.82 | 0.30 | 770 | 770 |
| 1,000,000 elements | syntax | 10.52 | 8.74 | 1.94 | 0.36 | 1,137 | 1,137 |
| 2^16 nesting | syntax | 1.28 | 1.04 | 0.37 | 0.11 | 273 | 271 |

User time is the same either way (SQLite: 3.51 against 3.40 s); all of
the difference is system time. One SQLite `-fsyntax-only` counted 1,159
compaction stalls, all failed, 381 huge-page fallbacks and no huge page
granted (`/proc/vmstat` before and after). Freeing 3 GiB of memory first
did not change that (26 granted, 355 fallbacks): the free memory was too
fragmented for order-9 blocks, and only compaction, which needs root to
request, makes them.

Thresholds measured with a build that read the threshold from the
environment (removed before committing), interleaved with `main` and with
huge pages refused:

| Input | Mode | `main` | 4 MiB | 8 MiB | 16 MiB | 32 MiB | no THP |
|---|---|---:|---:|---:|---:|---:|---:|
| probe | syntax, ms | 78.0 | 70.6 | 68.1 | 68.4 | 67.8 | 70.4 |
| `lapi.c` | `-c`, ms | 217 | 216 | 219 | 219 | 220 | 219 |
| Lua, one unit | syntax, ms | 1,688 | 1,601 | 1,605 | 1,590 | 1,654 | 1,603 |
| Lua, one unit | `-c`, ms | 2,306 | 2,157 | 2,083 | 2,078 | 2,067 | 2,027 |
| SQLite | syntax, s | 3.54 | 3.53 | 3.59 | 3.58 | 3.57 | 3.37 |
| 50,000 functions | syntax, s | 9.27 | 9.26 | 9.54 | 9.24 | 9.05 | 8.76 |

Huge-page attempts per `-c` compilation (regions advised / 2 MiB pages
committed in advised ranges, from `strace`; a large block's regions come
and go, so the second figure sums over the whole run):

| Input | `main` | 2 MiB | 4 MiB | 8 MiB | 16 MiB | 32 MiB | 64 MiB |
|---|---|---|---|---|---|---|---|
| empty | 11/11 | 0/0 | 0/0 | 0/0 | 0/0 | 0/0 | 0/0 |
| ten lines | 18/18 | 0/0 | 0/0 | 0/0 | 0/0 | 0/0 | 0/0 |
| probe | 58/59 | 1/1 | 0/0 | 0/0 | 0/0 | 0/0 | 0/0 |
| `lapi.c` | 94/102 | 4/8 | 2/4 | 1/1 | 0/0 | 0/0 | 0/0 |
| Lua, one unit | 483/581 | 20/99 | 12/74 | 6/58 | 5/40 | 2/8 | 0/0 |
| SQLite | 180/523 | 47/344 | 31/283 | 21/226 | 8/151 | 5/93 | 4/34 |
| 50,000 functions | 158/1,286 | 102/1,162 | 71/980 | 43/751 | 25/606 | 16/356 | 5/170 |

**The threshold.** From 4 to 32 MiB the processor times are the same
within noise on every input, mid-sized and large; below 4 MiB a typical
unit (the probe, `lapi.c`) still advises regions. 8 MiB keeps an ordinary
source file with the C library's headers at no more than one advised
region, and still advises an amalgamation's biggest regions (the token
array, the translation-unit arena, semantic analysis's large tables),
which hold most of its memory. A region past the threshold is not quite
as on `main`: its first 8 MiB stay in 4 KiB pages, up to 2,048 more minor
faults per region. The independent review measured 3,700 to 7,000 more
minor faults on inputs that straddle the threshold (16,000 to 64,000
small functions), on a host that granted huge pages at the time, with no
measurable processor cost and peaks 6 to 13 MiB lower. Past the 8 MiB the
region commits and is backed as on `main`.

### Large inputs after the change

`main` against the branch, interleaved, huge pages as this machine granted
them (median of 3; processor seconds, peak MiB). The memory audit's
inputs, and Lua as one unit for a mid-sized one:

| Input | Mode | `main` s | branch s | sys `main` → branch | peak `main` → branch |
|---|---|---:|---:|---|---|
| SQLite | syntax | 4.30 | 3.76 | 0.89 → 0.31 | 348 → 342 |
| SQLite | `-c`, LLVM | 6.46 | 5.73 | 1.00 → 0.43 | 409 → 403 |
| SQLite | `-c`, native | 8.26 | 8.21 | 0.79 → 0.88 | 348 → 342 |
| 50,000 functions | syntax | 10.86 | 9.97 | 2.16 → 1.45 | 857 → 851 |
| 50,000 functions | `-c`, LLVM | 16.26 | 16.36 | 1.97 → 1.84 | 1,181 → 1,175 |
| 50,000 functions | `-c`, native | 22.69 | 22.64 | 2.36 → 2.17 | 857 → 851 |
| 100,000 statements | syntax | 8.68 | 8.56 | 1.55 → 1.54 | 775 → 770 |
| 100,000 statements | `-c`, LLVM | 17.77 | 16.99 | 2.00 → 1.53 | 1,127 → 1,121 |
| 100,000 statements | `-c`, native | 17.30 | 16.64 | 2.93 → 1.96 | 961 → 955 |
| 1,000,000 elements | syntax | 9.90 | 10.29 | 1.49 → 1.82 | 1,140 → 1,139 |
| 1,000,000 elements | `-c`, LLVM | 10.41 | 10.13 | 1.74 → 1.52 | 1,138 → 1,139 |
| 1,000,000 elements | `-c`, native | 10.99 | 10.65 | 1.88 → 1.38 | 1,140 → 1,139 |
| 2^16 nesting | syntax | 1.13 | 0.98 | 0.23 → 0.10 | 289 → 275 |
| 2^16 nesting | `-c`, LLVM | 1.56 | 1.38 | 0.32 → 0.13 | 289 → 275 |
| 2^16 nesting | `-c`, native | 1.96 | 1.79 | 0.38 → 0.18 | 289 → 275 |
| Lua, one unit | syntax | 1.77 | 1.58 | 0.21 → 0.05 | 160 → 151 |
| Lua, one unit | `-c`, LLVM | 2.11 | 2.03 | 0.13 → 0.09 | 182 → 171 |
| Lua, one unit | `-c`, native | 2.62 | 2.59 | 0.13 → 0.08 | 160 → 151 |

No input is slower beyond the spread of its runs (the largest increase,
the array's `-fsyntax-only` at +4%, lies inside both arms' quartiles,
9.14-10.09 and 9.31-10.30 s), and no peak is higher by more than the
0.5 MiB of the array's `-c` (1,165,816 against 1,166,348 KiB); the others
are the same or up to 15 MiB lower, because a region's first 8 MiB no
longer round up to whole huge pages. Some times fall by more than the huge pages a small
region no longer asks for could explain (SQLite's `-fsyntax-only`, 0.5 s):
on this host every huge-page fault avoided is a failed compaction avoided.
The memory audit's peaks are therefore kept, and the parser stack is
still returned after parsing (`the_parser_stack_is_returned_before_analysis`
passes).

## Output

The change touches only how pages are backed. `main` and the branch were
compared byte for byte on 1,449 files, every fourth of GCC 15.2's
`gcc.c-torture/execute` (420) and every C file under `tests/fixtures`
(1,029), each under the Clang and the GCC identity in seven modes: `-E`,
`--emit=ir`, `--emit=llvm`, LLVM and native assembly (`-S`), and LLVM and
native objects (`-c`), comparing standard output, diagnostics, exit status
and the object file (`startup-cost-data/same.sh`). All 20,286 pairs were
identical. These ran with `-w`, so warnings were not compared; the
independent review ran every tenth file again without `-w` (2,030 pairs,
diagnostics included), also all identical.

## What is left, and why

- **Huge pages on fragmented hosts.** Large units still advise their large
  regions, and on a host like this one that costs them 10-35% of their
  processor time in failed compactions while gaining nothing. Dropping the
  advice altogether, or making it opt-in, would remove that; it needs a
  measurement on a host that grants huge pages (a fresh CI runner) first,
  to know what it would give up there.
- **The native back end's assembler.** On Linux the native back end writes
  assembly and runs the bundled clang to assemble it, about 5 ms a
  compilation. The direct ELF encoder (`--native-object`) avoids the
  process but is opt-in on Linux by design; making it the default is a
  back-end decision, not a start-up fix.
- **Process start.** Static-PIE relocation (72,646 relocations), LLVM's
  static constructors and clap's option table run on every start, about
  2.4 ms above a static "hello" in the debug build. Lazy LLVM linking is
  not possible with a static binary, and clap's checks that dominate the
  count are debug-only.
- **The predefined-macro prelude** is lexed and preprocessed on every
  compilation, about 10 million of an empty unit's 24.6 million debug
  instructions. Caching it would change no output, but it is a
  preprocessor change of its own; its release-build cost is likely well
  under a millisecond.
- **Header-heavy units** cost 45 to 65 ms of user time in this debug build
  against Clang's 5; that is the front end's speed, not start-up.

## What could differ in a release build

Kernel work (page faults, zeroing, compaction, `mmap`/`munmap`, process
creation) is the same in a release build, so the saving in system time
(1 to 3 ms) and in peak memory carries over unchanged, and is a larger
share of a release build's shorter compilations. User time, and so the
start-up instruction counts, the prelude's cost and the probe's, shrinks
by the release build's speed-up; the release binary is also smaller, so
it faults in fewer pages at start. On large inputs a release build's user
time is a smaller share, so huge pages' system time (lost or gained)
weighs more there.

## Reproducing

The scripts are in [`startup-cost-data/`](startup-cost-data/README.md):
`bench.py` (the interleaved harness), `matrix.py` and `mklarge.py` (the
configurations), `advised.sh` and `advised.py` (huge-page attempts from
`strace`), `cat.py` (the instruction-profile summary), `thp.c` and
`same.sh` (the output comparison).
