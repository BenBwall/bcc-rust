# x86 intrinsics audit (2026-12-17)

A real-project campaign found BearSSL stopping on `_rdrand32_step`: bcc had
no RDRAND intrinsics. Nobody had measured how much of what Clang's x86
headers offer bcc's headers declare, or whether what they declare gives the
hardware's results on every back end. This audit measures both, weighs the
gaps by use, and records what this branch filled.

## Method

`scripts/x86_intrinsics_differential.py` (unit tests in
`scripts/test_x86_intrinsics_differential.py`):

- **Inventory.** Every intrinsic Clang 23.1.5's x86 resource headers define:
  the `static inline` functions from its AST (with their signatures and
  `target` features) and the function-like macros from `-dD` (helpers a
  header `#undef`s left out): 7,599 names (5,378 functions and 2,221
  macros). Each belongs to the family of its
  header, or in `<immintrin.h>` and `<ia32intrin.h>` of its `target`
  feature.
- **Cases.** For the 38 families of x86-64-v1 to v3 and the common extras
  (MMX, SSE to SSE4.2, CRC32, POPCNT, AVX, AVX2, FMA, F16C, BMI, BMI2, LZCNT,
  MOVBE, AES, PCLMUL, SHA, RDRAND, RDSEED, `<ia32intrin.h>`, CLFLUSHOPT, CLWB,
  the XSAVE family, FSGSBASE, ADX, FXSR, RDPID, `<mm_malloc.h>`, `<cpuid.h>`;
  1,129 intrinsics), one function per intrinsic and input set, with the
  intrinsic's feature as its `target` attribute, fills each operand with
  deterministic pseudo-random bytes (random bytes; small lanes; special
  values: signed zeros, infinities, NaNs, extremes), calls it and prints the
  bytes of its result and of the memory or lvalues it wrote. A macro's
  operands are classified from the casts in its expansion and corrected from
  Clang's diagnostics (a scalar Clang wants constant becomes an immediate, an
  immediate out of range moves into Clang's range, an operand Clang wants as
  a vector becomes one).
- **Reference.** The pinned Clang (`-O1`) builds each family's program; its
  run on this host is the reference. A case whose feature the host lacks
  (`/proc/cpuinfo`) is compiled by every arm and not run (`host-skipped`).
- **Arms.** bcc's interpreter (I0), LLVM at `-O0` (A0), bcc's optimizer with
  LLVM `-O2` (A3), the native back end through the assembler (B0), and bcc's
  optimizer with the native back end's direct object writer (B1), under the
  Clang identity (and the new families under the GCC identity too).
- **Judgement.** `pass` where the arm prints the reference's lines and the
  program exits with status 0; `compiled` for a case that is compiled but
  not run; `host-skipped` for one whose feature the host lacks; `missing`
  where bcc declares no such intrinsic; `refused` where bcc names what it does not implement;
  `wrong` and `error` otherwise. A step of RDRAND or RDSEED prints whether
  it kept the instruction's contract (status 1 with any number, or status 0
  with the destination cleared), not its number; other results that are no
  function of their operands (RDTSC, CPUID, `_mm_undefined_*`, the XSAVE
  areas) print only their success flag; RCPPS and RSQRTPS compare within the
  instructions' bound of 1.5 * 2^-12; intrinsics that fault in user mode or
  change the process (MXCSR writes, MONITOR, XRSTOR, XSETBV, FS base writes,
  `_mm_free`) are compiled and not run, their bodies kept reachable behind
  a volatile zero, so every arm, the direct object writer included,
  compiles and emits them; the upper half of
  `_mm256_cast*128_*256`, which Intel leaves undefined, is not compared; the
  bit scans take random operands only, being undefined for zero; and a
  negated NaN operand of the negating FMAs may come out with either sign
  (below). A family's program runs its cases in one process; one that
  times out keeps the lines it printed, so the cases that finished keep
  their judgement, and the tool runs the others again one at a time.

Host: AMD EPYC with SSE4.2, AVX2, FMA, F16C, BMI2, AES, PCLMULQDQ, SHA,
RDRAND, ADX, MOVBE, FSGSBASE, CLFLUSHOPT, CLWB, XSAVEC/XSAVES and AVX-512;
its kernel masks RDSEED in `/proc/cpuinfo` (the CPUID bit is set, and the
instruction runs), so the audit builds the RDSEED cases without running
them, while `tests/fixtures/programs/x86_random.c` runs it where
`__builtin_cpu_supports("rdseed")` says so. bcc: the branch point `main`
(`49ae5af27`) before, this branch after; both dev-profile builds.

Commands (`$S` a scratch directory):

```sh
python3 scripts/x86_intrinsics_differential.py --clang target/llvm/bin/clang \
    usage --output $S/usage-real $S/corpus
python3 scripts/x86_intrinsics_differential.py --clang target/llvm/bin/clang \
    audit --bcc $BCC --output $S/after --jobs 3
python3 scripts/x86_intrinsics_differential.py --clang target/llvm/bin/clang \
    audit --bcc $BCC --output $S/after-gcc --identity gcc --families ...
```

## Coverage

Per family, each intrinsic counts once, by its worst case on its worst arm
(an intrinsic that passes on four arms and is refused by name on the fifth
counts as refused):

| Family | Intrinsics | Before | After |
| --- | ---: | --- | --- |
| adx | 6 | 0 (6 missing) | 6 |
| aes | 6 | 6 | 6 |
| avx | 187 | 185 (2 refused) | 185 (2 refused) |
| avx2 | 191 | 191 | 191 |
| bmi | 19 | 19 | 19 |
| bmi2 | 8 | 8 | 8 |
| clflushopt | 1 | 0 (1 missing) | 0 (1 refused) |
| clwb | 1 | 0 (1 missing) | 0 (1 refused) |
| cpuid | 5 | 0 (5 refused) | 0 (5 refused) |
| crc32 | 8 | 4 (4 missing) | 8 |
| f16c | 6 | 0 (6 missing) | 6 |
| fma | 32 | 0 (32 missing) | 32 |
| fsgsbase | 8 | 0 (8 missing) | 0 (8 refused) |
| fxsr | 4 | 0 (4 missing) | 0 (4 refused) |
| ia32 | 39 | 0 (39 missing) | 33 (6 refused) |
| lzcnt | 5 | 5 | 5 |
| mm_malloc | 2 | 0 (1 compiled, 1 error) | 0 (1 compiled, 1 error) |
| mmx | 67 | 67 | 67 |
| movbe | 6 | 0 (6 missing) | 6 |
| pclmul | 1 | 1 | 1 |
| popcnt | 2 | 2 | 2 |
| rdpid | 1 | 0 (1 missing) | 0 (1 refused) |
| rdrnd | 3 | 0 (3 missing) | 0 (3 refused) |
| rdseed | 3 | 0 (3 missing) | 0 (3 host-skipped) |
| sha | 7 | 0 (7 missing) | 7 |
| sse | 139 | 131 (8 refused) | 131 (8 refused) |
| sse2 | 234 | 232 (2 refused) | 232 (2 refused) |
| sse3 | 13 | 11 (2 refused) | 11 (2 refused) |
| sse4.1 | 79 | 79 | 79 |
| ssse3 | 32 | 32 | 32 |
| xsave | 6 | 1 (5 missing) | 1 (5 refused) |
| xsavec | 2 | 0 (2 missing) | 0 (2 refused) |
| xsaveopt | 2 | 0 (2 missing) | 0 (2 refused) |
| xsaves | 4 | 0 (4 missing) | 0 (4 refused) |
| **total** | 1129 | 974 (1 compiled, 19 refused, 134 missing, 1 error) | 1068 (1 compiled, 3 host-skipped, 56 refused, 1 error) |

After, per arm (`main`'s per-arm table differs only in the families it
lacked):

| Family | Intrinsics | I0 | A0 | A3 | B0 | B1 |
| --- | ---: | --- | --- | --- | --- | --- |
| adx | 6 | 6 | 6 | 6 | 6 | 6 |
| aes | 6 | 6 | 6 | 6 | 6 | 6 |
| avx | 187 | 185 (2 refused) | 187 | 187 | 187 | 187 |
| avx2 | 191 | 191 | 191 | 191 | 191 | 191 |
| bmi | 19 | 19 | 19 | 19 | 19 | 19 |
| bmi2 | 8 | 8 | 8 | 8 | 8 | 8 |
| clflushopt | 1 | 0 (1 refused) | 1 | 1 | 1 | 0 (1 refused) |
| clwb | 1 | 0 (1 refused) | 1 | 1 | 1 | 0 (1 refused) |
| cpuid | 5 | 0 (5 refused) | 5 | 5 | 5 | 0 (5 refused) |
| crc32 | 8 | 8 | 8 | 8 | 8 | 8 |
| f16c | 6 | 6 | 6 | 6 | 6 | 6 |
| fma | 32 | 32 | 32 | 32 | 32 | 32 |
| fsgsbase | 8 | 0 (4 compiled, 4 refused) | 4 (4 compiled) | 4 (4 compiled) | 4 (4 compiled) | 0 (8 refused) |
| fxsr | 4 | 0 (4 compiled) | 0 (4 compiled) | 0 (4 compiled) | 0 (4 compiled) | 0 (4 refused) |
| ia32 | 39 | 33 (2 compiled, 4 refused) | 34 (2 compiled, 3 refused) | 34 (2 compiled, 3 refused) | 34 (2 compiled, 3 refused) | 33 (6 refused) |
| lzcnt | 5 | 5 | 5 | 5 | 5 | 5 |
| mm_malloc | 2 | 0 (1 compiled, 1 error) | 1 (1 compiled) | 1 (1 compiled) | 1 (1 compiled) | 1 (1 compiled) |
| mmx | 67 | 67 | 67 | 67 | 67 | 67 |
| movbe | 6 | 6 | 6 | 6 | 6 | 6 |
| pclmul | 1 | 1 | 1 | 1 | 1 | 1 |
| popcnt | 2 | 2 | 2 | 2 | 2 | 2 |
| rdpid | 1 | 0 (1 refused) | 1 | 1 | 1 | 0 (1 refused) |
| rdrnd | 3 | 0 (3 refused) | 3 | 3 | 3 | 3 |
| rdseed | 3 | 0 (3 host-skipped) | 0 (3 host-skipped) | 0 (3 host-skipped) | 0 (3 host-skipped) | 0 (3 host-skipped) |
| sha | 7 | 7 | 7 | 7 | 7 | 7 |
| sse | 139 | 131 (4 compiled, 4 refused) | 135 (4 compiled) | 135 (4 compiled) | 135 (4 compiled) | 131 (8 refused) |
| sse2 | 234 | 232 (1 compiled, 1 refused) | 233 (1 compiled) | 233 (1 compiled) | 233 (1 compiled) | 232 (2 refused) |
| sse3 | 13 | 11 (2 compiled) | 11 (2 compiled) | 11 (2 compiled) | 11 (2 compiled) | 11 (2 refused) |
| sse4.1 | 79 | 79 | 79 | 79 | 79 | 79 |
| ssse3 | 32 | 32 | 32 | 32 | 32 | 32 |
| xsave | 6 | 1 (5 compiled) | 1 (5 compiled) | 1 (5 compiled) | 1 (5 compiled) | 1 (5 refused) |
| xsavec | 2 | 0 (2 compiled) | 0 (2 compiled) | 0 (2 compiled) | 0 (2 compiled) | 0 (2 refused) |
| xsaveopt | 2 | 0 (2 compiled) | 0 (2 compiled) | 0 (2 compiled) | 0 (2 compiled) | 0 (2 refused) |
| xsaves | 4 | 0 (4 compiled) | 0 (4 compiled) | 0 (4 compiled) | 0 (4 compiled) | 0 (4 refused) |

No intrinsic gives a wrong result on any arm, before or after. What is
refused is refused by name and documented: inline assembly (`_mm_getcsr`,
`_mm_pause`, `_mm_clflush`, the fences, `<cpuid.h>`, RDPID, FSGSBASE,
CLFLUSHOPT, CLWB, FXSR, the XSAVE family, `__rdtscp`, `__rdpmc`) stops the
interpreter and the direct object writer; the interpreter refuses the
approximations `_mm256_rcp_ps` and `_mm256_rsqrt_ps`, and RDRAND, which
its modeled processor lacks; `__readeflags`, `__writeeflags` and
`_wbinvd` are declared `unavailable`. The interpreter lacks
`posix_memalign`, so `_mm_malloc` stops there, naming it. RDSEED is
host-skipped here (the kernel masks its flag);
`tests/fixtures/programs/x86_random.c` runs it where CPUID has it.

Under the GCC identity the new families give the same per-arm results, but
for what GCC 14 does differently: BMI and LZCNT need their feature in every
function, as in GCC (the audit's cases carry Clang's attributes, which lend
the counts to any function), and GCC has no `_bextr2_*`, `_mm_tzcnt_*` or
MOVBE intrinsics.

## Bugs found

The intrinsics bcc already declared gave no wrong result on any arm. The
audit found:

- **`__rdtsc` on the native back end.** The native back end refused the
  `read_timestamp` instruction by name; it now emits `rdtsc` (`0F 31` in the
  object writer). Found under the GCC identity, where `<ia32intrin.h>`'s
  `_rdtsc()` reaches it.
- **The interpreter's message for `xgetbv`** of a register other than XCR0
  called it an approximation "each processor approximates its own way"; it
  now says the modeled processor lacks the register.
- **Missing declarations.** 134 intrinsics of the audited families had none
  (table above), including the CRC32 spellings of `<ia32intrin.h>` and ADX's
  `_addcarry_*`, which bcc's `<adcintrin.h>` had but no umbrella included.
- **Command-line features.** `-mrdrnd`, `-mrdseed`, `-msha`, `-madx`,
  `-mfsgsbase`, `-mxsaveopt`, `-mxsavec`, `-mxsaves`, `-mclflushopt`,
  `-mclwb` and `-mrdpid` were unknown options to bcc's own command line and
  ignored with a warning under the GCC and Clang personalities, so their
  macros (`__RDRND__`, `__SHA__`, ...) were missing and a caller relying on
  the option was refused. They now turn their features on, define the
  macros, and `-march=native` finds RDRAND, RDSEED, SHA, ADX and the XSAVE
  extensions on the host (FSGSBASE, CLFLUSHOPT, CLWB and RDPID, which Rust's
  feature detection does not name, it does not).

An independent review of the first version found more, each fixed with a
regression test that failed before:

- **FMA in directed rounding.** Under `FENV_ACCESS` and `FE_UPWARD`,
  `_mm_fmadd_ss` of constants rounded to nearest: bcc emitted
  `llvm.fma`, which LLVM folds even at `-O0`. It is
  `llvm.experimental.constrained.fma` there now.
- **F16C and MXCSR.** The plain-C conversions ignored DAZ (the smallest
  float subnormal narrowed to `0x0001`, not zero) and raised the wrong
  flags (precision for an exact conversion, through the mode probe, and
  none for an inexact one). The conversions are the instructions now.
- **State restores.** `_fxrstor*`, `_xrstor*` and `_xrstors*` clobbered
  only memory, so a value kept in XMM0 across them came back as the
  restored image's. They clobber the registers they replace now.
- **`__has_builtin`.** `__builtin_elementwise_fma` (`long double`
  refused) and `__builtin_ia32_sha1rnds4` (never lowered) answered it, so a
  program that asked before using them broke where it took its fallback on
  `main`. The headers reach them under spellings of bcc's own now, and
  `__builtin_ia32_vcvtps2ph`, which does answer, lowers.
- **Alternating FMAs** computed both signs in every lane, raising overflow
  from discarded lanes; each lane is one fused operation now.
- **RDRAND in the interpreter.** A generator that never had a number ready
  made retry loops spin to the step limit; the modeled processor has no
  RDRAND or RDSEED now, and a step stops by name.
- **The audit** dropped compile-only bodies (so the direct object writer
  never met their assembly) and passed a case whose program printed every
  line and then failed; both are fixed, and the tables above come from the
  corrected tool. A review found two more: a family's program that timed
  out lost what it had printed, so the case that hung and those that had
  finished were all judged errors, and RDRAND and RDSEED were judged by
  comparing runs rather than by the instruction's contract. Both are fixed
  too (`test_a_timeout_keeps_what_ran_and_reruns_it`,
  `test_random_steps_are_judged_by_their_contract`).
- **F16C under `FENV_ACCESS` at LLVM `-O2`.** The conversions were LLVM's
  target intrinsics, which its optimizer treats as pure: a narrowing whose
  result went unused was deleted with its precision flag, and two
  narrowings of one operand on either side of `fesetround` or
  `_mm_setcsr` were merged into one. Clang's own builtins do the same at
  `-O2`. Where the floating environment is observable, narrowing is an
  assembly statement that reads and writes it now, and widening a
  constrained extension (`x86_f16c_environment.c`). Elsewhere LLVM may
  still drop or merge them, as for Clang.
- **GCC's RDSEED and RDRAND builtins.** Under the GCC identity bcc offered
  Clang's `__builtin_ia32_rdseed{16,32,64}_step`, which GCC 14 lacks, in
  place of GCC's `__builtin_ia32_rdseed_{hi,si,di}_step`, and gave
  `__builtin_ia32_rdrand*_step` Clang's `unsigned int` result where GCC's
  is `int`. Each identity has its own spellings and result type now.

Not bugs, but recorded:

- With LLVM at `-O2`, an invalid operation on constants folds to the
  positive quiet NaN where the instruction gives the negative "QNaN
  floating-point indefinite": `_mm256_add_ps(_mm256_set1_ps(INFINITY),
  _mm256_set1_ps(-INFINITY))` gives `0x7fc00000` from Clang 23 `-O2` too
  (GCC 14 keeps `0xffc00000`). The audit's first version saw it on bcc's A3
  arm because bcc's lane code let LLVM fold the whole input generator; the
  audit now keeps its inputs opaque.
- The negating FMAs (`fmsub`, `fnmadd`, `fnmsub`, `fmaddsub`, `fmsubadd`)
  negate an operand before the fused operation, as Clang's header writes
  them; a negated NaN operand then comes out with its sign flipped, as from
  Clang and GCC at `-O0`, while Clang at `-O1` folds the negation into
  VFNMADD and its kin, which keep it.
- `_mm256_cast*128_*256` leaves the upper half undefined (Clang's build
  repeats the lower half there, bcc's clears it).

## Target-feature plumbing

- Feature macros: `-march=x86-64`, `-v2` and `-v3` define the same feature
  macros as Clang 23 but `__FXSR__`, which bcc leaves out (`language-
  standards.md` records it with the other macros of unimplemented features;
  defined since the follow-up below);
  `-march=x86-64-v4`, `haswell`, `skylake` and `znver3` define none, being
  processors bcc ignores (`docs/design/driver-modes.md`), and `-march=native`
  defines what the native detection above finds.
- `__attribute__((target("...")))` gates every intrinsic, as before, and a
  caller without the feature hears each identity's words ("always_inline
  function '_rdrand32_step' requires target feature 'rdrnd'", "inlining
  failed in call to 'always_inline' '_rdrand32_step': target specific option
  mismatch"; "'__builtin_ia32_rdseed64_step' needs target feature rdseed" or
  "needs isa option -mrdseed").
- `#pragma GCC target` and `#pragma clang attribute push
  (__attribute__((target(...))), apply_to = function)` are not implemented:
  under either identity a function in such a region does not get the
  feature, and its intrinsics are refused as above (Clang 23 ignores
  `#pragma GCC target` too). BearSSL uses the pragma only for GCC before 5.
- bcc never emits an instruction the selected target lacks: the new
  intrinsics are plain C, assembly in a feature-gated function, or named
  instructions in a feature-gated function; `__bcc_builtin_elementwise_fma`
  outside an FMA function calls `fmaf` or `fma`.
- WebAssembly targets reject the x86 headers with "This header is only meant
  to be used on x86 and x64 architecture", as Clang does.

## Usage

Uses of each name as an identifier (definitions included) in the sources of
the last campaign's 24 real projects, and in GCC 15.2's testsuite
(`gcc.target/i386`, `gcc.dg`, `c-c++-common`), which tests GCC's own
intrinsics and so weighs every family:

| Family | Real projects | GCC testsuite | Most used in the real projects |
| --- | ---: | ---: | --- |
| sse2 | 488 | 1374 | `_mm_xor_si128` 126, `_mm_loadu_si128` 57, `_mm_storeu_si128` 45 |
| aes | 349 | 119 | `_mm_aesenc_si128` 225, `_mm_aesdec_si128` 60, `_mm_aesenclast_si128` 45 |
| avx | 44 | 1134 | `_mm256_set1_pd` 13, `_mm256_load_pd` 12, `_mm256_store_pd` 10 |
| sse4.1 | 24 | 613 | `_mm_cmpeq_epi64` 9, `_mm_blendv_epi8` 5, `_mm_insert_epi32` 5 |
| ssse3 | 23 | 135 | `_mm_shuffle_epi8` 21, `_mm_abs_epi16` 1, `_mm_alignr_epi8` 1 |
| ia32 | 23 | 104 | `_rotl` 9, `_rotr` 6, `_bit_scan_reverse` 3 |
| pclmul | 13 | 16 | `_mm_clmulepi64_si128` 13 |
| adx | 12 | 87 | `_addcarry_u64` 12 |
| cpuid | 6 | 34 | `__cpuid` 4, `__get_cpuid` 2 |
| mm_malloc | 4 | 2 | `_mm_free` 2, `_mm_malloc` 2 |
| crc32 | 3 | 16 | `__crc32b` 2, `__crc32d` 1 |
| avx2 | 2 | 735 | `_mm256_permute4x64_pd` 2 |
| sse | 2 | 541 | `_mm_prefetch` 2 |
| fma | 2 | 65 | `_mm256_fmsub_pd` 2 |
| xsave | 1 | 19 | `_xgetbv` 1 |
| rdrnd | 1 | 7 | `_rdrand32_step` 1 |
| mmx | 0 | 127 |  |
| bmi2 | 0 | 114 |  |
| bmi | 0 | 84 |  |
| sse3 | 0 | 40 |  |
| f16c | 0 | 32 |  |
| sha | 0 | 20 |  |
| fsgsbase | 0 | 16 |  |
| lzcnt | 0 | 11 |  |
| fxsr | 0 | 10 |  |
| xsaves | 0 | 8 |  |
| popcnt | 0 | 6 |  |
| rdseed | 0 | 6 |  |
| xsavec | 0 | 5 |  |
| xsaveopt | 0 | 4 |  |
| clflushopt | 0 | 2 |  |
| clwb | 0 | 2 |  |
| rdpid | 0 | 1 |  |

Out of scope (not run): AVX-512 (10,392 uses in GCC's testsuite, none in the
real projects), AVX10 (1,019), AMX (133), CMPCCXADD (90), TBM (60), XOP
(53), GFNI (46), AVX-VNNI-INT8 (36), CET (28; 1 in the real projects:
`_get_ssp`), FMA4 (24) and some 30 smaller families, each under 25. They
remain undeclared.

## What was filled

In order of measured use: RDRAND and RDSEED (named instructions on LLVM
and the native back end; the interpreter's modeled processor has neither),
ADX's `_addcarry_*`, `_subborrow_*` and `_addcarryx_*`,
`<ia32intrin.h>` (bit scans, byte swaps, rotates, `__popcnt*`, the `_cast*`
bit casts, `__crc32b/w/d/q`, `__rdtscp`, `__rdpmc`), FMA (all 32, through
Clang's `__builtin_elementwise_fma` under bcc's own spelling, which bcc now
lowers: `llvm.fma`, `vfmadd213ss` natively), F16C (the instructions), SHA
(exact plain C), MOVBE (Clang's identity), and the
XSAVE family, FXSR, FSGSBASE, RDPID, CLFLUSHOPT and CLWB (the instructions,
as assembly). Every one is gated on its feature as in both compilers.

## BearSSL

BearSSL 0.6's default configuration, built by `scripts/real_world_builds.py`
(PR #539's) with this branch's bcc under the Clang personality: `bcc` (LLVM)
and `bcc-native` both build and pass `testcrypto` (24/24) and `testx509`
(53/53), as Clang's build does, with no configure difference. Its
`seeder_rdrand` now compiles to RDRAND.

## Preprocessing cost

`#include <immintrin.h>` and `#include <x86intrin.h>` grow by the new
headers. Median CPU time of the dev-profile compiler over 15 runs each:

| Program | `main` | this branch | ratio |
| --- | ---: | ---: | ---: |
| `#include <immintrin.h>`, `-E` | 243 ms | 243 ms | 1.00 |
| `#include <immintrin.h>`, `-fsyntax-only` | 507 ms | 577 ms | 1.14 |
| `#include <x86intrin.h>`, `-E` | 207 ms | 224 ms | 1.08 |
| `#include <x86intrin.h>`, `-fsyntax-only` | 483 ms | 577 ms | 1.19 |

The machine was shared with other builds, so the times carry some noise; the
`-E` output grows from 4,887 to 5,569 lines (`<immintrin.h>`) and from 4,897
to 5,738 (`<x86intrin.h>`), and `-fsyntax-only` also analyses the new
functions' bodies.

Programs that do not include the intrinsic headers, and programs that
include them but use only the intrinsics bcc had, compile byte-identically
(IR, LLVM IR, assembly from both back ends); their `-E` output grows by the
new headers' text.

## Follow-up (2026-12-18)

The gaps this audit left in target-feature plumbing, each measured against
GCC 14.2 and the pinned Clang 23 on this host:

- **Target pragmas.** `#pragma GCC target` with `push_options`,
  `pop_options` and `reset_options` (GCC identity) and `#pragma clang
  attribute push(__attribute__((target(...))), apply_to = function)` (Clang's
  rules) now give the functions of their regions the features, at the
  region's edges as each compiler does: a function declared in a region and
  defined after it keeps them, one defined in it and called after it is
  compiled with them, an `always_inline` one defined in it and called from
  outside is refused in each compiler's words, and a builtin used after
  `pop` is refused. GCC's pragma redefines the feature macros from the pragma
  on (GCC 14 does so in `-E` too; GCC 13 did not); Clang's does not, and
  Clang ignores `#pragma GCC target` with `-Wunknown-pragmas`, which bcc now
  reports under Clang for the `#pragma GCC` names Clang does not know.
  `language-standards.md`, "Target pragmas", has the details and what is
  left (Clang's other attributes in a region, `arch=`'s processor macros).
- **Feature queries at run time.** The interpreter answers CPUID
  (`<cpuid.h>`, MSVC's `__cpuid`/`__cpuidex`, a program's own `asm`),
  `xgetbv` and libgcc's or compiler-rt's `__cpu_model` from one modeled
  processor (`src/backend/interpreter/processor.rs`), so that a program that
  checks first takes its fallback; RDRAND and the other instructions the
  model lacks still stop the run by name. `tests/fixtures/programs/
  x86_cpu_queries.c` checks that the queries agree on every arm.
  `_mm_malloc` runs in the interpreter (`posix_memalign`). On the compiled
  arms `__cpu_model` comes from libgcc (the GCC personality) or
  compiler-rt's builtins (the bundled Clang's link line), as before.
- **Small ones.** `__FXSR__` is predefined on x86-64 as both compilers
  define it; `-march=native` reads CPUID leaf 7 for FSGSBASE, CLFLUSHOPT,
  CLWB and RDPID; GCC takes a floating constant where an immediate is
  expected, converted to its `int` parameter, and so does bcc's GCC
  identity. The `-mno-` forms of the features #540 added are honoured under
  both identities, and those of the baseline refused by name, as before.

`scripts/x86_intrinsics_differential.py audit --families
cpuid,mm_malloc,xsave` (Clang identity, the dev-profile build of this
follow-up; the other families' code is unchanged), per arm, before (the
table above) and after:

| Family | Intrinsics | I0 before | I0 after | A0, A3, B0 | B1 |
| --- | ---: | --- | --- | --- | --- |
| cpuid | 5 | 0 (5 refused) | 5 | 5 | 0 (5 refused) |
| mm_malloc | 2 | 0 (1 compiled, 1 error) | 1 (1 compiled) | 1 (1 compiled) | 1 (1 compiled) |
| xsave | 6 | 1 (5 compiled) | 1 (5 compiled) | 1 (5 compiled) | 1 (5 refused) |

The direct object writer (B1) still refuses `<cpuid.h>`'s inline
assembly by name, and `_mm_free` and the XSAVE areas stay compiled, not
run, as the method above says.

Not done:

- `__has_builtin(__builtin_ia32_*)` under the GCC identity still answered 1
  for every builtin bcc knows (done since; see "Second follow-up" below). GCC 14 declares a target builtin only once
  something enables its ISA (the command line, a `target` pragma, or a
  `target` attribute the parser has seen, and its own headers through their
  pragmas), and keeps it declared after `pop_options`; a call of one never
  declared is GCC's `implicit declaration` error. Measured over the 412
  builtins of bcc's registry: 153 are declared by default, 224 gated by one
  option (`-mavx` 77, `-mavx2` 75, `-msse4.1` 23, `-msse4.2` 14, `-mssse3`
  13, `-msse3` 9, `-mcrc32` 4, `-mrdrnd` 3, `-mrdseed` 3, `-mf16c` 2,
  `-mxsave` 1), and 35 are Clang's names GCC lacks. Doing it faithfully
  needs bcc's headers to declare builtins as GCC's do (pragma regions under
  the GCC identity), which this follow-up leaves for later.
- Clang words a floating immediate `argument to '...' must be a constant
  integer`; bcc's Clang identity refuses it with its own words.
- `-mno-cx16` with `-march=x86-64-v2` or later is ignored, where GCC drops
  CMPXCHG16B and `__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16`.

## Follow-up: AVX-512, phase 1 (2026-12-19)

The audit left AVX-512, AVX10 and AMX undeclared. A second real-project
campaign (`scratch.realworld2`, PR #549) found that gap to be what most
separates bcc from Clang on SIMD code: libdeflate did not build, zlib-ng's
and libsodium's configure probes for AVX-512, VPCLMULQDQ and VNNI answered
"no", and xxHash dispatched to AVX2. `docs/design/avx512.md` has the design
and the phases; this records the measurements.

**Use.** `usage` over the 42 projects of both campaigns counts 198 uses of
39 AVX512F names, 23 of VPCLMULQDQ, 19 of AVX512BW (11 names), 6 of
AVX512VL VNNI, 5 of AVX512VL BW, 4 of VNNI, 2 of AVX-VNNI and 1 of
AVX512VL (`_mm256_ternarylogic_epi32`); none of DQ, CD, BITALG, VBMI,
VBMI2, IFMA, GFNI, VAES, FP16, BF16, AVX10 or AMX, and no `_round` form,
gather or scatter (the design note lists them by name).

**Coverage.** bcc's headers are its own, generated by
`scripts/generate_avx512_headers.py` in C over GNU vectors and the 128- and
256-bit builtins bcc already implements, so `main` declared none of these
intrinsics (every one "missing" before). After, `audit` under the Clang
identity, per family and arm (the dev-profile build of this branch's tip
with its headers; host: the same AMD EPYC, which has every feature
audited):

| Family | Intrinsics | I0, A0, A3, B0, B1 |
| --- | ---: | --- |
| avx512f | 1408 | 896 (494 missing, 18 unprobed) |
| avx512bw | 318 | 272 (46 missing) |
| avx512vl | 1226 | 778 (445 missing, 3 unprobed) |
| avx512vlbw | 510 | 380 (130 missing) |
| avx512cd | 14 | 14 |
| avx512vlcd | 28 | 28 |
| avx512bitalg | 8 | 8 |
| avx512vlbitalg | 16 | 16 |
| avx512vbmi | 10 | 10 |
| avx512vbmivl | 20 | 20 |
| avx512vbmi2 | 50 | 50 |
| avx512vlvbmi2 | 100 | 100 |
| avx512ifma | 6 | 6 |
| avx512ifmavl | 12 | 12 |
| avx512vnni | 12 | 12 |
| avx512vlvnni | 24 | 24 |
| avxvnni | 8 | 8 |
| avx512vpopcntdq | 6 | 6 |
| avx512vpopcntdqvl | 12 | 12 |
| vpclmulqdq | 2 | 2 |
| vaes | 8 | 8 |
| gfni | 27 | 27 |
| avx512dq, avx512vldq | 401 | 0 (401 missing) |

Every arm gives the same counts, and no intrinsic gives a wrong result or
an error on any arm. The missing ones are the embedded-rounding and SAE
forms (403 names), AVX512DQ, the floating reductions, `getexp`,
`getmant`, `fixupimm`, `scalef`, `rcp14`, `rsqrt14` and `roundscale`, the
conversions to unsigned and 64-bit integers, and some masked scalar and
VL forms. The unprobed ones are cases Clang itself fails on: `getmant`
with immediates past its range after the tool's correction, the scalar
`mask3` FMAs with rounding (Clang's back end: "Cannot select" on
`llvm.x86.avx512.vfmadd.f64`), and `_mm512_i32gather_ps`, whose Clang
build faults on the tool's operands.

Under the GCC identity (the same cases, built by bcc with
`--compiler-identity=gcc`) the counts are the same but for two families:
VAES's intrinsics need AES too (GCC's VAES does not imply it, and bcc's
VAES intrinsics are AES rounds), so a case with only Clang's `avx512f,vaes`
is refused in GCC's words; and the case programs pass the AVX512VL VNNI
intrinsics the operand types Clang's macros cast (`__v32qu`), which GCC's
functions, like bcc's, refuse without `-flax-vector-conversions`.

The tool grew to run these: the AVX-512 vector and mask types, host flags,
the undefined upper lanes of the 512-bit casts, every error of a build at
once (`-ferror-limit=0`), operands a macro forwards to another, rounding
operands Clang takes, small indices for scatters, the masked negating FMAs'
NaN signs (as for the 128- and 256-bit ones), and cases Clang's back end
fails on found by halving.

**Bugs found.** In bcc's new headers, by the tool, before they were
committed: AVX512F's masked 128-bit extracts selected through a helper
with AVX512VL, so a function with AVX512F alone was refused; the masked
narrowing of quadwords to bytes kept the destination's upper eight bytes,
where the instruction clears them; and 128-bit comparisons into masks
used SSE's `movmskps` builtin, which lowering does not expand. In Clang
23.1.5: at `-O1` the zero-masking scalar FMAs (`_mm_maskz_fmadd_ss` and
its kin) give another result than the instruction for some operands,
where Clang at `-O0`, GCC and bcc agree (the tool takes Clang's `-O0`
build as their reference); and `_mm_mask3_fmsub_round_sd` and its kin
stop Clang's back end.

**Projects.** `scripts/real_world_builds.py` (PR #549's), Clang
personality, the dev-profile build of this branch (before: the campaign's
results on `main`):

| Project | Arm | Before | After |
| --- | --- | --- | --- |
| libdeflate | bcc | build-fail | pass: test, test-no-avx512, test-sse2-only, test-generic 8/8 each, 0 configure differences |
| libdeflate | bcc-native | (not run) | pass, the same |
| zlib-ng | bcc | pass, AVX-512, VNNI and VPCLMULQDQ probes "no" | pass 69/69, 0 configure differences |
| zlib-ng | bcc-native | pass | pass 69/69; its AVX-512, VNNI and VPCLMULQDQ probes answer no, returning `__m512i` from an external function, which the native back end refuses by name |
| libsodium | bcc | pass 80/80, `HAVE_AVX512FINTRIN_H` absent | pass 80/80; the AVX512F probe answers as Clang's |
| libsodium | bcc-native | pass 80/80 | build-fail: the Argon2 AVX512F file's `static` helper `muladd` takes `__m512i` in ZMM registers, which the native back end refuses by name (phase 2) |
| xxHash | bcc | pass, dispatch SSE2/AVX2 | pass, dispatch `SSE2, AVX2, AVX512F` as Clang's |
| xxHash | bcc-native | pass | pass, the same dispatch |

libsodium's other configure differences (`cet.h`, the linker path, static
linking) are those of `main`. On the native back end, libsodium's Argon2
AVX512F file passes `__m512i` to and from its own `static` helpers, which
the native back end refuses by name (`a 64-byte vector in a ZMM register,
as a function with AVX512F passes it (in @muladd)`). For a while bcc kept
such helpers' vectors in memory, a convention of its own, and the native
build passed; the second review found that convention given to functions
other code reached (an address taken through an earlier declaration), so
it is gone, and the native arm fails to build libsodium until phase 2
gives it ZMM registers. All eight rows were rerun with that final build.

**Cost for other programs.** A unit that includes `<immintrin.h>` and names
nothing of AVX-512 compiles byte-identically to `main` (`-E`, `-E -dM`,
bcc IR, LLVM IR, assembly from both back ends, objects; checked for the
GCC and Clang identities), since the lazy pass leaves the headers out.
Median CPU time and peak memory of 15 interleaved runs each, `main`
(`bd2fc84c4`) against this branch, dev-profile builds:

| Unit | `main` CPU | branch CPU | ratio | `main` peak | branch peak |
| --- | ---: | ---: | ---: | ---: | ---: |
| `<immintrin.h>`, `-fsyntax-only` | 521 ms | 517 ms | 0.991 | 60.4 MB | 60.5 MB |
| `<immintrin.h>`, `-E` | 204 ms | 216 ms | 1.060 | 31.7 MB | 31.5 MB |
| `<x86intrin.h>`, `-c` | 569 ms | 582 ms | 1.022 | 65.0 MB | 68.3 MB |

The machine was shared (load average 6 to 8 on 8 cores), so the CPU
medians move a few percent between runs of the same pair: an earlier run of
15 measured 0.97, 1.01 and 1.05. The `-c` peak grows by the same 1.5 MB for
any unit, `int f(void) { return 1; }` too, and polling `/proc` shows where:
anonymous memory differs by 40 kB, file-backed pages by 1.5 MB, the
executable being 0.9 MB larger with the embedded headers, whose pages the
kernel maps around the ones LLVM touches. Nothing is allocated for a unit
that does not use AVX-512.

## Follow-up: AVX-512, the review round (2026-12-19)

An independent review of the first version (`114408d`) found these, each
now fixed with a test that fails on it:

| Finding | `114408d` | Now |
| --- | --- | --- |
| Macro operands evaluated once (`avx512_single_evaluation.c`, generated: every intrinsic, each operand counted) | 81 of 2,691 intrinsics evaluate one more than once (the floating comparisons four times) | all once, on every arm |
| Masked-out lanes raise nothing (`avx512_masked_flags.c`, generated: every masked intrinsic, mask 0, signaling NaNs and inexact integers) | 182 of 1,814 raise (Clang strict: 190) | none, on LLVM `-O0` and `-O2` and the native back end |
| Signaling predicates (`x86_avx512_compares.c`, 32 predicates at 512, VL 256, AVX 256 and 128 bits) | no comparison signaled; AVX's `_mm_cmp_ps` ignored bit 4 | each as Clang, on every arm, both identities |
| Immediates out of range | taken modulo their field | each compiler's limits and words, 348 immediates (`scripts/avx512_immediates.tsv`) |
| `static` function reached by `alias`, `.set` or other names | private memory convention, a mixed-toolchain crash | the psABI's ZMM convention |
| `target("avx512f")` with 32-byte vectors under `-mavx2`, 64-byte at the baseline | refused | each compiler's convention |
| GCC identity, VAES without AES | refused | accepted, as GCC 14 |

Where the review's notes and this branch's earlier report differ:

- **xxHash `make test`.** The review ran the project with no personality,
  so `cc` was bcc's own command line, whose `-pedantic -Werror` refuses
  xxHash's `__has_builtin` (`-Wpedantic`) and `__has_include`
  (`-Wc23-extensions`) in its `nostdlibtest` target; `main` does the same,
  and the Clang personality, which these campaigns use, compiles it as
  Clang does. Both runs had the same step; it is not AVX-512's.
- **Named processors.** `-march=skylake-avx512` and `-march=znver4` are
  ignored with a warning under the personalities and refused by bcc's own
  command line, as every named processor is (`docs/design/avx512.md`,
  "Features"); the design note no longer says otherwise.
- **`-march=native`.** On this AMD EPYC (Zen 5) Clang also defines
  `__SSE4A__`, `__AVX512BF16__`, `__AVX512VP2INTERSECT__` and seven more
  macros of features bcc does not implement, which bcc leaves undefined;
  `__builtin_cpu_supports` answers for the processor.

**Coverage after.** `audit` over every AVX-512 family, AVX and AVX512DQ,
both identities, the dev-profile build of this round: the same counts as
the table above in every family and arm, no wrong result and no error but
the eight AVX512VL VNNI cases GCC's own functions refuse; under the GCC
identity VAES now passes its 8 (before: 8 refused).

**Projects.** libdeflate, zlib-ng, libsodium and xxHash, Clang personality,
both back ends, rerun with this round's build, and again with the build
merged with `main` through #549's merged `real_world_builds.py` and its
tracked manifest against the pinned Clang: as the table above (all pass;
libsodium 80/80 and zlib-ng 69/69 on both; configure differences only the
linker's path in libsodium and zlib-ng's three native probes; xxHash
dispatches `SSE2, AVX2, AVX512F` in both arms, as Clang's). The campaign
record's L1 (`real-world-builds-2026-12-18.md`) says so too.

**Cost.** For a unit without AVX-512 the round changes nothing in bcc IR,
LLVM IR, assembly or objects (compared with `114408d` for `int main`, the
two `<immintrin.h>` and `<x86intrin.h>` units above, both identities); the
`-E` text of `<xmmintrin.h>` and `<emmintrin.h>` differs where
`_mm_cmp_ps` and its kin now call their builtins.

## Follow-up: AVX-512, the second review round (2026-12-19)

A second independent review (`144182d`) confirmed the first round's fixes
and an independent random differential (496 to 497 of 498 cases equal to
Clang's, the rest NaN-only lanes of negating FMAs), and found:

| Finding | `144182d` | Now |
| --- | --- | --- |
| A `static` function whose address escapes through an earlier declaration (`fwd_table.c`), or an assembler name after a redeclaration, kept bcc's private memory convention | wrong results (`4 9` for `5 10`), crashes at `-O2`, the interpreter's "wrong signature" | the private convention is gone: every function passes 64-byte vectors as the psABI says for its features; 47 escape routes in `tests/fixtures/programs/avx512_escapes/`, and five of them linked across bcc and Clang objects (`avx512_escapes_link.c`) |
| A call between functions whose `target` attributes give a 64-byte vector other registers (`target("avx2")` calling `target("avx512f")`, and back) | silent wrong values (`3 10`, `3 0`) where `main` refused | refused as Clang refuses it, by the vector's type under Clang's rules and where it travels in registers under GCC's, for 32 and 64 bytes, declared or defined callees and `target_clones` declarations; calls through pointers stay unchecked, as in both compilers |
| `_CMP_FALSE_OQ` and `_CMP_TRUE_UQ` with a signaling NaN | no flag | invalid, as the instruction; `x86_avx512_compares.c` has the four constant predicates on signaling NaNs |
| Without `FENV_ACCESS`, LLVM `-O2` raises masked-out lanes' flags in 44 of 1,062 calls | the design note said exact either way | the note says exact under `FENV_ACCESS`, where the flags are observable |
| NaN sign and payload of negating FMAs | the harness forgave signs only | the harness forgives any NaN-for-NaN lane of those intrinsics, as IEEE 754 leaves the NaN unspecified |
| AVX-512 tests skipped silently on processors without it | `eprintln!` alone | `BCC_REQUIRE_AVX512=1` makes such a skip a failure |
| Statement-expression forms evaluate operands in another order than Clang's calls | | noted as permitted (unsequenced arguments) |

A verification of `4ca7d3b` found the new call check asking for the layout
of a `void` result under the GCC identity, an internal error for a baseline
function calling a `void` kernel with AVX; types without a layout now pass
no register. `scripts/measure_call_features.py` measured Clang 23's and GCC
14's verdicts on 78 calls (`void`, `int`, pointer, structure and 16-, 32-
and 64-byte vector signatures, as parameter and result, `avx2` and
`avx512f`, callee, caller or both with the feature) into
`tests/fixtures/lowering/call-features.matrix`: bcc's Clang identity
compiles exactly what Clang does but one call, a 64-byte result from an
AVX2 callee to a caller without AVX, whose Clang build returns wrong values
(`1 17748 0` for `1 9 16`), which bcc refuses; its GCC identity compiles
each call GCC does but those whose vector the two functions would pass in
other registers, which it refuses by name.

Without the private convention, the native back end refuses every
function passing a 64-byte vector, `static` helpers too, so libsodium's
native build fails on its Argon2 AVX512F file (`muladd`); libdeflate,
zlib-ng and xxHash still pass natively (table above).

## Second follow-up (2026-12-19)

GCC's rule for declaring x86 builtins is now the GCC identity's
(`language-standards.md`, "When GCC declares an x86 builtin"): a gated
builtin is declared from the first command-line option, `#pragma GCC
target` or (when compiling, not under `-E`) function `target` attribute
that enables its extension on, and `__has_builtin` and calls follow. The
gating table, `src/target/x86_features/gcc_builtins.rs`, is generated from
GCC 14 by `scripts/generate_x86_gcc_builtin_isa.py` (one compilation per
`-m` option GCC knows, each asking `__has_builtin` for every registry name)
and checked in CI; it reproduces the measurement above: 153 builtins always
declared, 224 gated (`-mavx` 77, `-mavx2` 75, `-msse4.1` 23, `-msse4.2` 14,
`-mssse3` 13, `-msse3` 7, `-msse3` or `-mmwait` 2, `-mcrc32` 4, `-mrdrnd` 3,
`-mrdseed` 3, `-mf16c` 2, `-mxsave` 1) and 35 Clang names. bcc's headers
open GCC's pragma regions under the GCC identity, empty, so that including
one declares what GCC's does under `-E` too. The same script writes the
matrix `tests/fixtures/preprocessing/gcc-builtin-declarations.matrix` (all
412 names in 24 states, compiled and under `-E`, and direct calls in seven
contexts), which bcc matches with no disagreement.

The registry and the feature table it reads grow with the AVX-512 work:
after that lands, rerun the script (`python3
scripts/generate_x86_gcc_builtin_isa.py gcc-14`) to give the new builtins
their gates and the matrix its new names, and add GCC's regions to the
new headers; a builtin missing from the table is treated as always
declared.

## Follow-up: AVX-512, phase 3 (2026-12-20)

**Use.** `usage` over the manifest's x86 projects and six AVX-512-heavy
candidates (SLEEF 3.6.1, BLAKE3 1.5.4, OpenBLAS 0.3.28, FFTW 3.3.10,
libpopcnt 3.1, SIMDe 0.8.2, archives pinned by SHA-256), then a compile
probe of every used name against bcc's headers: 509 used names were
missing, 460 of them (1,294 uses) only in SIMDe; 49 (681 uses) elsewhere:
OpenBLAS (`_mm512_extractf32x8_ps` 74, `_mm512_and_ps`/`_pd` 44 each,
`_mm512_permutex2var_epi16` 34, `_mm512_inserti32x8` 32,
`_mm256_permutex2var_epi16` 17, `_mm512_shuffle_ps` 17,
`_mm512_insertf32x8` 14, `_mm512_reduce_add_ps`/`_pd` 9 each, the 32x8
and 32x2 broadcasts and extracts, the masked `set1` and `permutexvar`,
`_mm_cvtepi32_epi16`; and BF16, 282), SLEEF (`roundscale` and
`fixupimm` 5 each per type, `getexp` 3, `cvt_roundpd_epi32` 2, `getmant`
and `fmaddsub` 1; FMA4 macros), BLAKE3 (`_mm256_cvtepi64_epi32` 6) and
libsodium (XOP's `_mm_roti_epi64` 35, behind its own probe).

**Filled.** Every one of those but BF16 and FMA4/XOP (30 of the 49, 362
uses), 148 of the 509 names in all (717 uses), and AVX512DQ and its VL
forms beyond what was used (`docs/design/avx512.md`, "Phase 3"). Still
missing, 361 names (1,258 uses): BF16 (12 names, 282 uses, all but a few
in OpenBLAS), FMA4 and XOP outside SIMDe (13 names, 55 uses), and 336
names only SIMDe uses (921 uses; `scalef` 54, `range` 54, `dbsad_epu8`
27, the scalar and `_round` forms of `roundscale` and `fixupimm`,
`cvtepi16_epi8`, the VP2INTERSECT pair).

**Differential.** `audit` per family and arm (dev-profile build of this
branch; the same AVX-512 host), against the phase-1 record above:

| Family | Intrinsics | Before | After (I0, A0, A3, B0, B1) |
| --- | ---: | --- | --- |
| avx512f | 1408 | 896 (494 missing, 18 unprobed) | 958 (430 missing, 20 unprobed) |
| avx512bw | 318 | 272 (46 missing) | 276 (42 missing) |
| avx512vl | 1226 | 778 (445 missing, 3 unprobed) | 918 (305 missing, 3 unprobed) |
| avx512vlbw | 510 | 380 (130 missing) | 388 (122 missing) |
| avx512dq | 224 | 0 (224 missing) | 118 (106 missing) |
| avx512vldq | 177 | 0 (177 missing) | 117 (60 missing) |

449 more intrinsics pass on every arm; none is wrong or an error on any.
The unprobed ones are the `getmant` forms, whose two 2-bit fields the
tool's immediate candidates overflow (Clang refuses them), and the ones
recorded before.

**Exactness.** `scripts/avx512_exact_check.py` (new) checks the operations
the headers compute in C (`getexp`, `getmant`, `roundscale`, `fixupimm`,
`fpclass`, the embedded-rounding and 64-bit conversions, the floating
reductions, `fmaddsub`) on edge and random operands, in all four rounding
modes, with all, no and some lanes selected and boundary immediates,
comparing values and the six MXCSR flags with the pinned Clang's build:
185,856 lines, 0 different at `-O0`, under `--opt=bcc -O2
-frounding-math`, and on the native back end; the interpreter's values to
nearest equal too. On the way it found the hardware's behavior where the
SDM's pseudocode is silent or ordered otherwise (`getmant` of a zero
before the sign control, of an infinity after it; `fixupimm`'s
QNaN(src) response sets the exponent of any source), and that Clang's
`reduce_add` raises the denormal flag for the high half's lanes through
its zero-padded 512-bit first step. (Its first version ran no
denormals-are-zero or flush-to-zero state and put no harmful value in a
masked-off lane or a NaN in two operands of one lane; the review round
below found what that hid, and its claim that bcc's SSE `_mm_max_ps`
raises nothing for a quiet NaN was wrong: the 256- and 512-bit forms did
not, the SSE ones do.)

**Real projects.** BLAKE3 1.5.4 (its testing Makefile; `test.py` runs
every test vector under each of the 128 forced feature sets) and SLEEF
3.6.1 (CMake, one library per ISA; ctest's `tester3` suites compare every
function's outputs with recorded hashes) join the manifest. With
`scripts/real_world_builds.py --personality clang`, on the LLVM arm and
the native back end alike: BLAKE3 builds and `test.py` passes; xxHash
builds, its checks pass and it dispatches to AVX512F; libdeflate's ctest
passes 8/8 with each forced dispatch level; zlib-ng's 69/69; libsodium's
`make check` 80/80; SLEEF's ctest 14/14, `tester3avx512f` and
`tester3avx512fnofma` (whose AVX-512 helpers use `getexp`, `getmant`,
`fixupimm`, `roundscale` and `cvt_roundpd_epi32`) among them. OpenBLAS, the largest user, needs BF16
for its AVX-512 kernels and was not added.

**Cost.** Superseded by the review round below, which loads phase 3's
headers on their own.

### Review round (2026-12-22)

An independent review of the PR (head 291a4e1, its notes and reproducers
in `scratch.avx512/review4`) found two blockers and seven further items;
each is fixed as follows, with the reviewer's reproducers before and after.

- **Denormals-are-zero and flush-to-zero.** The lane helpers computed on a
  denormal lane's bits whatever MXCSR said: under DAZ, `getexp(2^-127)`
  gave -151 where the instruction gives -inf, and `getmant`, `fpclass`,
  `roundscale`, `fixupimm`, the SAE conversions and the max/min reduction
  steps were wrong too; under FTZ the max/min steps raised underflow and
  inexact through the denormal product that raised their denormal flag. A
  new internal builtin, `__bcc_builtin_ia32_denormals_are_zero()` (one IR
  instruction: `stmxcsr` on the LLVM and native back ends, 0 in the
  interpreter, which runs every SSE operation with the bit clear and
  refuses a program's MXCSR write), is read for a denormal lane only, and
  the denormal flag now comes from a product that is zero. The reviewer's
  sweep `d1daz.c` (DAZ, FTZ, both, `FENV_ACCESS ON`): before, 727 of
  2,157 lines differed from Clang's `-O0` build on LLVM `-O0` and `-O2
  -frounding-math` (763 native); after, 0 of 2,158 differ from the
  hardware reference on LLVM `-O0`, `-O2 -frounding-math` and native, where
  Clang's `-O0` build differs in 27 (the masked forms and the `fmaddsub`
  family below). The reference is Clang's build with those intrinsics
  replaced by their instructions in inline assembly (`hwref.h` in
  `scratch.avx512/r5`); `d1.c` likewise: 0 of 720, Clang 9. `daz.c` and
  `ftz.c`: equal to the hardware on every arm.
- **Constant folding of FMAs under `FENV_ACCESS`.** LLVM's code generation
  folded a constrained `fma` of constants whose exact result is zero to
  `+0` rounding downward, in every FMA intrinsic of every width
  (`_mm256_fmaddsub_ps` and the SSE `_mm_fmsub_ps`/`_sd` predate phase 3).
  The LLVM back end now hides the addend (a volatile load for a vector, an
  empty `asm` for a scalar). `fms_rd.c` and `plain_rd.c`: `-0` on every arm
  (before: `+0` at `-O2 -frounding-math` and `--opt=bcc`); the new test
  `dynamic_rounding_fmas_of_constants_round_downward` fails on `main` at
  `-O2` and needs only FMA.
- **`fmaddsub`/`fmsubadd` NaN choice.** Measured, each FMA form returns the
  first NaN of its product's operands in the order it writes them, then the
  addend's (132: D, R, V; 213: V, D, R; 231: V, R, D), quieted, never
  negated, and the default NaN `0xffc00000` from an invalid operation. bcc
  now returns the first NaN of A, B and C on every arm, which the forms
  Intel documents for the intrinsics and Clang's encodings give; Clang's
  `fmsubadd` negates C first and so flips a NaN C's sign. `fsa3.c`: before,
  bcc `-O0` and `-O2` disagreed (c's NaN at `-O2`, `7fc00000` for a folded
  `inf * 0 + 1`); after, every arm, the interpreter included, equals the
  instructions in the documented encodings (Clang differs in the two
  `fmsubadd` lanes whose only NaN is C).
- **GCC's immediates.** `probe_avx512_immediates.py` called each intrinsic
  as `(void)name(...)`, and GCC drops an unused builtin before it checks its
  immediate, so 271 of 434 rows recorded "no check". The probe now returns
  the call's value; with GCC 14.2 (its driver over GCC 13's headers, as
  before) 237 rows gain GCC's check, phase-1 rows included
  (`_mm512_cmp_epi8_mask` and kin, VBMI2, VPCLMULQDQ); 34 keep none because
  GCC 14 accepts any value (`ternarylogic`, `kshift`, which mask it) or lacks
  the intrinsic; Clang's column is unchanged. The reviewer's 31 diagnostic
  cases: before, 9 accepted under the GCC identity where GCC 14 rejects
  them; after, 31 of 31 match both compilers' exit statuses.
- **Tests that need no AVX-512.** `avx512_exact_operations_match_the_hardware`
  now checks its record on any host with AVX, FMA and SSE4.1 through the
  native back end (whose code for it has no AVX-512 instruction) and the
  interpreter's values to nearest everywhere; the LLVM arms stay
  conditional. The fixture runs every case under DAZ and FTZ too, and has
  a case of every NaN pairing for `fmaddsub`. `scripts/test_avx512_exact_check.py`
  covers the checker.
- **Lazy loading.** Phase 3's headers come through `__bcc_avx512_more.h`, a
  second lazy level. Median of 9 interleaved runs, user+sys CPU, dev builds
  of `main` (2da654f19) and the branch, on a shared 4-vCPU host:
  `<immintrin.h>` with no AVX-512 name 0.53 s / 0.50 s, 60.6 / 61.2 MB,
  264,207 / 264,207 bytes of `-E`; with `_mm512_add_epi32` 1.98 s / 1.97
  s, 144.3 / 145.0 MB, 1,021,409 / 1,021,409 bytes; with a phase-3
  intrinsic (`_mm512_and_ps`) the branch takes 2.37 s, 159 MB and 1,183,927
  bytes. Byte identity with `main` (202 program fixtures, minus the
  generated AVX-512 ones, × LLVM IR, native assembly and `-O2` assembly ×
  no feature, `-mavx2` and the GCC identity): 1,785 of 1,800 outputs
  identical; the other 15 are `x86_fma_rounding.c`'s volatile FMA addend
  and `x86_intrinsics_avx2.c`'s signaling `_mm256_max_ps` comparisons, the
  two fixes above.
- **Diagnostics.** The rounding-operand note lost its line continuation;
  and a missing-feature error named a macro intrinsic's helper
  (`__bcc_fpclass_ps512`, and phase 1's `__bcc_avx512f_d`), now the
  intrinsic the program wrote.
- **Max and min.** `_mm256_max_ps`, `_mm512_max_ps` and their `min`/`pd` kin
  raised nothing for a quiet NaN on every arm (`maxps/` reproducers; same
  on `main`): `__builtin_ia32_maxps256`'s lowering compared quietly. It now
  compares signaling; test `wide_maxima_and_minima_signal_on_quiet_nans`
  fails on `main`.
- **References.** For a masked form whose masked-off lanes Clang's `-O0`
  build computes unmasked, the checker's flags come from a second call
  with those lanes quiet; the masked instructions themselves, in inline
  assembly, agree with bcc on every arm and differ from Clang's intrinsics
  in 16 of 16 hashes (`hw.c`).

**The checker after the round.** `scripts/avx512_exact_check.py`, 48
trials, four MXCSR control states, four rounding modes, the references
above: 0 of 743,424 lines differ on LLVM `-O0`, on `--opt=bcc -O2
-frounding-math` and on the native back end; the interpreter's values to
nearest, 0 of 185,856.

**Projects on the final head** (archives re-fetched, SHA-256 checked;
`--personality clang`; LLVM and native arms alike): BLAKE3 `test.py`
passes; xxHash builds, checks and tests pass and it dispatches to AVX512F;
libdeflate 8/8 at each forced level; zlib-ng 69/69; libsodium 80/80;
SLEEF ctest 14/14.

### Second review round (2026-12-22)

The reviewer's verification (`scratch.avx512/review5`) confirmed both
blockers fixed and asked for the following.

- **The DAZ fix's cost.** Reading MXCSR inside the lane loop stopped LLVM
  vectorizing it. Now `getexp` and `getmant` take the bit from the product
  of a `volatile` scale factor, and the others read MXCSR once per call,
  only when a vector test finds a denormal lane, then run a copy of the
  loop with the bit constant (`docs/design/avx512.md`). Reviewer's
  `perf/hot_*.c`, 40M normal lanes, LLVM -O2, median of 7 (head before the
  DAZ fix / previous head / now): `getexp` 0.06 / 0.45 / 0.06 s, `getmant`
  0.07 / 0.85 / 0.08 s, `roundscale` 0.76 / 0.73 / 0.77 s, `hot.c` 0.88 /
  1.98 / 0.92 s; ZMM instructions 52 / 30 / 48, 57 / 30 / 52, 81 / 38 / 76.
  The native back end, which runs the lane code as scalar branches:
  `hot.c` 15.3 / 15.0 / 19.8 s (median of 5); the normal-first forms that
  keep it at 15 s cost LLVM 15–20%, so this round keeps LLVM's. Two -O2
  pitfalls found on the way, both now covered by
  `avx512_denormals_are_zero_at_every_optimization_level` (plain -O2, no
  `FENV_ACCESS`): a product with a constant denormal folded at compile
  time, and LLVM rewriting `(bits & 0x7fffffff) != 0` as a floating
  comparison, which a denormal fails under DAZ. Correctness after:
  `d1daz.c` 0 of 2,158 against the hardware on LLVM -O0, -O2
  -frounding-math and native; `daz.c`, `ftz.c`, `mxdaz.c` equal to Clang's
  -O0 build on -O0, -O2, -O2 -frounding-math, `--opt=bcc` and native;
  `dazb/hoist.c` right on all six arms; the checker 0 of 743,424 lines on
  LLVM -O0, -O2 -frounding-math and native, the interpreter 0 of 185,856.
- **Reserved names.** `__bcc_builtin_ia32_denormals_are_zero` is callable
  from user code and a user macro of that name changes the headers, as for
  the other internal builtins (`__bcc_builtin_ia32_immediate`,
  `__bcc_builtin_elementwise_fma`): `NamingPolicy::Internal` only hides a
  name from `__has_builtin`; there is no header-only mechanism. The names
  are in the implementation's reserved space (C99 §7.1.3).
- **Line markers.** The attribute macros only phase 3 uses moved into
  `__bcc_avx512_more.h`, so `__bcc_avx512.h` differs from `main` by one
  `#include` after the others: a unit naming only phase-1/2 intrinsics
  preprocesses (`-E`, `--tokens`) byte-identically to `main` unless it
  uses an intrinsic whose immediate check changed. The review counted 70
  of 322 programs that differ, all through the third argument of
  `__bcc_builtin_ia32_immediate` or the new `clmulepi64_epi128` guard;
  both changes are intended.
- **Follow-ups** (the same on `main` when this audit was written):
  - Fixed: `nearbyint(0.5)` rounding upward gave 0 under `-O2
    -frounding-math` with constant operands (`review5/fold/`). LLVM's
    `InferFunctionAttrs` declares `nearbyint`, `nearbyintf`, `nearbyintl`
    and the `cbrt` family `memory(none)`, so GVN merged the call with the
    same call made earlier rounding to nearest, across `fesetround`; the
    LLVM back end now declares those functions `nobuiltin` where the
    floating environment is observable. A sweep of `nearbyint`, `rint`,
    `lrint`, `llrint`, `roundeven` and `cbrt` in their three widths, 14
    operands each, in all four rounding modes, constant against volatile
    operands, on LLVM `-O0`, `-O2`, `-O2 -frounding-math`, `--opt=bcc`
    (with and without `-frounding-math`) and the native back end at `-O0`
    and `-O2`: before, 98 of 1,012 results differed from Clang `-O0` (the
    hardware's library results), all `nearbyint` and `cbrt` at `-O2` with
    constants; after, none. Clang 23's own `-O2 -frounding-math` build
    gets 56 of them wrong.
  - Fixed: an out-of-range immediate inside an operand the program never
    evaluates around the intrinsic is accepted, as Clang (whose range
    check is a warning it gives only where the code runs) and GCC (which
    checks an immediate when it expands the builtin) accept it; Clang's
    scale and rounding-operand errors stay errors there, as in Clang.
    Whether a `sizeof` or `typeof` operand is evaluated follows from its
    type (C99 §6.5.3.4p2): GCC's when it has variable-length array type
    (variably modified, under `typeof`), Clang's the same but only for an
    expression operand, never a type name. Measured against Clang 23 and
    GCC 13.3 on 110 programs (two review rounds' `imm/` sets): every
    `sizeof`, `typeof`, `_Alignof` and `_Generic` form agrees under both
    identities. The differences that remain are the same on `main`: a
    variable-length array declaration's bound, where Clang accepts the
    immediate; and `_mm512_add_round_ps`, which bcc does not provide.
  - Fixed later ([regression sweep of 2026-12-24](regression-sweep-2026-12-24.md),
    F1): an immediate in code a constant condition leaves out. Clang's
    range check waits for its control-flow graph (`0 && E`, `1 ? 0 : E`,
    `if (0)` and code after `return` pass; a `__builtin_constant_p`
    operand and a selection's operands still report it, as in Clang), and
    under the GCC identity the checks skip what GCC folds away before it
    expands a builtin, at the level bcc runs at (GCC reads an object only
    when it optimizes; without optimization bcc decides only integer
    constant expression conditions). Still refused under the GCC
    identity, which GCC accepts: the forms the sweep's O3 lists, among
    them an unselected `_Generic` association. Under the Clang identity
    an out-of-range immediate in a type name's variable-length array
    bound compiles only for the immediates the header generator lists as
    used as Clang's instruction uses them (`EXACT_OUT_OF_RANGE`).
  - Open: a floating immediate such as `1.5`, which GCC and Clang convert
    to `int` (`review5/bad/b8`). bcc's headers use the immediate in
    integer arithmetic: `__BCC_IMM` (`(I) & 0`) and the index arithmetic
    of 131 of the 410 macros that check an immediate, so accepting it means
    rewriting those generator templates.
