Research date: 2026-12-13.

Whether PR #510 (attribute diagnostics: `deprecated`, `unavailable`,
`nodiscard`, and GCC's `-Wswitch-bool`) slowed `-fsyntax-only` under
`--compiler-identity=gcc` on programs that mark nothing. Its author
measured 3-4% (a glibc-heavy unit 0.245 → 0.255 s; 50,000 uses of unmarked
names 0.732 → 0.753 s) against a baseline that predated three other PRs.

**Result: no regression this machine can resolve.** Every after/before
difference lies inside the spread of an A/A control that ran the baseline
binary twice, and that spread (3-12% between minima) is larger than the
effect claimed. The code paths #510 added cost one flag test each until
something is marked (below).

## Method

- Binaries: the merge of #510 (`b46490278`, "after") and its first parent
  (`352890b9b`, "before"), each built in its own detached worktree with the
  same toolchain (Rust 1.100.0, pinned LLVM 23.1.5) in the **dev profile**:
  the repository defines no optimized profile other than `release`, whose
  fat LTO this machine cannot afford. Debug builds exaggerate some costs
  (unoptimized iterator and bounds-check code), so a small difference here
  may be smaller still in a release build.
- A/A control: a byte-identical copy of the "before" binary under another
  path, run as a third arm.
- CPU time is `ru_utime + ru_stime` of the child (`wait4`), each run pinned
  with `taskset` to one core. Arms are interleaved and their order reversed
  on alternate repetitions. Two runs: 15 repetitions of every input (CPU
  time of all arms below), then 41 repetitions of the faster inputs with
  user and system time kept apart. Both ran while holding the shared build
  lock, so no build or test competed; the two identities ran at once on two
  different cores.
- Inputs: a unit including 49 glibc 2.43 headers under `_GNU_SOURCE`
  (`<stdio.h>`, `<stdlib.h>`, `<math.h>`, `<pthread.h>`, `<sys/socket.h>`,
  ...); 50,000 uses of 1,000 unmarked file-scope variables in 50
  functions; 50,000 expression statements, half of them discarded calls to
  declared functions; 50,000 `switch` statements, one in ten on a
  comparison (a boolean condition GCC would check); and the 17 programs of
  `benches/c` in one invocation.

## Numbers

Minimum CPU seconds (user + system) of 15 runs, under each identity:

| Input | GCC before | after | A/A | after/before | A/A/before |
| --- | ---: | ---: | ---: | ---: | ---: |
| glibc headers | 0.753 | 0.865 | 0.664 | +14.9% | -11.8% |
| 50,000 uses | 1.168 | 1.185 | 1.251 | +1.4% | +7.1% |
| 50,000 expression statements | 2.238 | 2.182 | 2.214 | -2.5% | -1.1% |
| 50,000 `switch` statements | 7.455 | 7.746 | 8.139 | +3.9% | +9.2% |
| `benches/c` | 0.097 | 0.100 | 0.100 | +3.0% | +2.6% |

| Input | Clang before | after | A/A | after/before | A/A/before |
| --- | ---: | ---: | ---: | ---: | ---: |
| glibc headers | 0.595 | 0.602 | 0.610 | +1.3% | +2.5% |
| 50,000 uses | 1.333 | 1.160 | 1.282 | -13.0% | -3.9% |
| 50,000 expression statements | 2.207 | 2.250 | 2.197 | +2.0% | -0.4% |
| 50,000 `switch` statements | 7.779 | 8.119 | 8.380 | +4.4% | +7.7% |
| `benches/c` | 0.093 | 0.095 | 0.095 | +2.1% | +1.7% |

Minimum user seconds of 41 runs (the system time varies with whether the
kernel finds transparent huge pages for the arenas, which changes the
minor-fault count of one binary on one input between about 1,900 and
15,000 from run to run):

| Input | Identity | before | after | A/A | after/before | A/A/before |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| glibc headers | GCC | 0.636 | 0.621 | 0.617 | -2.3% | -3.0% |
| 50,000 uses | GCC | 1.029 | 1.120 | 1.144 | +8.8% | +11.2% |
| 50,000 expression statements | GCC | 1.819 | 1.833 | 1.891 | +0.8% | +4.0% |
| glibc headers | Clang | 0.555 | 0.534 | 0.520 | -3.9% | -6.3% |
| 50,000 uses | Clang | 0.988 | 1.033 | 1.029 | +4.5% | +4.2% |
| 50,000 expression statements | Clang | 1.856 | 2.024 | 2.085 | +9.0% | +12.4% |

The machine is a shared 8-vCPU virtual machine: `/proc/stat` showed 4%
steal time overall and about 13% during the runs, and one binary's user
time on one input ranged over a factor of two within a run. A 1% effect,
or the 3-4% the author saw, is below what CPU time resolves here; hardware
counters, which would count instructions instead, are not available
(`perf_event_paranoid` is 4).

## The code paths

Read in `b46490278`, each costs nothing beyond a flag test on a unit that
marks nothing:

- A use of a name checks `deprecated` and `unavailable` only when
  `attributes.availability.marked` is set, which a marked declaration sets
  (`expressions.rs`, `check_identifier_availability`; members likewise in
  `typing.rs`).
- A discarded value asks about `nodiscard` and `warn_unused_result` only
  when `discard_marks()` finds a marked function or tag; with
  `-Wunused-value` off, the statement check returns there
  (`unused.rs`).
- GCC's `-Wswitch-bool` reads the case values the `switch` check already
  folded (`case.lower`, `case.upper`) and classifies the condition once;
  it evaluates no case value again (`switch_warnings.rs`).

A glibc unit sets the first flag: glibc 2.43's `<stdio.h>`, `<unistd.h>`,
`<pthread.h>`, `<signal.h>` and `<dirent.h>` mark declarations
`__attribute_deprecated__`; and `__wur` is `warn_unused_result` under
`_FORTIFY_SOURCE`, which sets the second. From then on each use or discarded call costs a check,
which is what the attributes ask for.
