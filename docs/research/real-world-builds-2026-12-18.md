Research date: 2026-12-18.

# Real-world builds, second campaign: larger projects with bcc as `CC`

The [first campaign](real-world-builds-2026-12-17.md) built 21 small and
medium projects. This one goes after larger and harder ones: run-time CPU
dispatch and `target` attributes (zstd, libdeflate, zlib-ng, xxHash, Opus,
libsodium, Mbed TLS), inline and stand-alone assembly (zstd, musl, Mbed TLS,
libsodium), atomics and threads (libuv, Redis, CPython), computed gotos
(CPython), heavy macro programming and GNU C (BusyBox, musl), Kconfig,
hand-written configure scripts (nginx, musl), gnulib (grep, GNU make) and
CMake. Reproducers for what is left are under
[`real-world-builds-reproducers-2026-12-18/`](real-world-builds-reproducers-2026-12-18/).

## Summary

- **18 projects, 21 configurations, 78 runs.** Under bcc's Clang
  personality with the LLVM back end, every project but libdeflate builds and
  passes exactly the tests its reference passes (the same failures where the
  reference fails), with no wrong output, crash, internal error or hang; so
  does the native back end for every project but libdeflate and musl, and the
  GCC personality, compared with GCC 13.3, for the eight projects it ran
  (zstd, libsodium, nginx, Redis, grep, zlib-ng without SIMD, Opus without
  intrinsics, jq). Redis passes 1,771 of 1,771 tests in all three bcc arms,
  CPython 48 of 50 (the reference's 48), libjpeg-turbo 590 of 590, BusyBox
  904 of 914 (the reference's 904). No configure answer differs from the
  reference's except the bundled linker's path, the compilers' own version
  strings, GCC 14.2's `<stdckdint.h>` under the GCC identity, and the
  AVX-512 probes (L1); Mbed TLS takes the same AES-NI path, and xxHash the
  AVX2 path where the reference takes AVX-512 (L1).
- **Eight bcc bugs found and fixed**, each with a regression test that fails
  before the fix:
  - three that stopped builds: numbered `asm` clobbers (Mbed TLS, F1),
    `__has_warning` (Opus, F4), and the alignment of an address computed
    from an opaque `char *` (libuv's `container_of`, which sent an atomic
    exchange to libatomic, F5);
  - five wrong configure answers: `<cet.h>` (libsodium, F2), `-pie` beside
    `-static` (libtool's static-flag check, F3), links to `/dev/null`
    (musl, ten answers, F6), `#pragma weak` (gnulib, F7) and GCC's
    `-fno-tree-loop-distribute-patterns` under the Clang identity (musl, F8).
- **Left, with reproducers and estimates:** AVX-512, VPCLMULQDQ and AVX-VNNI
  intrinsics (libdeflate did not build; L1, since resolved by #553's first
  phase), a Clang 23 warning bcc did not
  give (L2), `#pragma weak NAME = TARGET`, refused by name (L3), Clang's
  order for a use before `#pragma weak` (L4), the native back end's refusal of
  asm operands fixed in `%r10` or `%r11` (musl's system calls; L5), two
  driver options no project passed (L6), and `-fcf-protection` for assembly
  sources (L7). L2-L4 and L7 were fixed after the campaign.
- **No by-name refusal of the front end or the LLVM back end** was met by any
  build (L5 is the native back end's).
- **Compile time and memory.** The debug bcc takes a median 2.0 to 16.6 times
  the reference's CPU time per translation unit, per project and arm; no
  unit is more than 20 times its run's median, and the largest peak is
  443 MB (CPython's `unicodedata.c`, both back ends).

## Method

The driver is the first campaign's `scripts/real_world_builds.py`, with its
manifest `scripts/real_world_builds.json` (18 more projects, 21 more
configurations) and its tests `scripts/test_real_world_builds.py`. Its method
is unchanged (pinned archives checked before unpacking, a logging `CC`
wrapper, every step in a memory-capped `systemd-run` scope under a deadline
and in a user and network namespace without network, `-j3`, configure
products compared answer by answer, work trees removed on every exit); see
the [first record](real-world-builds-2026-12-17.md#method). This campaign
added to it:

- **`capture`**: a step keeps what its output says, such as the code path a
  run-time dispatch selected, and `compare` and `report` set it beside the
  reference's (`[SSE2, AVX2; reference: SSE2, AVX2, AVX512F]`).
- **`loopback`**: a step whose tests talk to themselves over 127.0.0.1
  (libuv, nginx, Redis) runs with the namespace's loopback interface up: a
  namespace whose root raises it, then a nested one in which the step runs
  as the invoking user again. Nothing outside the namespace is reachable.
- **`short_path`**: a step sees its work tree at `/mnt` in a mount namespace
  of its own, for Redis, whose test servers' Unix socket paths pass the
  108-byte limit below the output directory.
- **`config.mak`**: a hand-written configure script's makefile fragment (musl,
  tcc) is compared variable by variable, beside `config.h`, the configure
  cache and the CMake cache (nginx's `ngx_auto_config.h` and BusyBox's
  `autoconf.h` are headers like any other).
- **`volatile_answers`**: answers that change from run to run whatever the
  compiler (BusyBox's `AUTOCONF_TIMESTAMP`) are left out.
- **`compiler_sha256`**: each result names the compiler binary that ran.

Arms, as before: **clang** (the reference: the pinned Clang 23.1.5, linking
with the system's GNU ld 2.42), **gcc** (host GCC 13.3.0, the reference of
the GCC personality), **bcc (clang)** (`--clang-mode`, LLVM back end, the
project's own optimization level), **bcc-native (clang)** (`--clang-mode
-Xbcc --backend=native`) and **bcc (gcc)** (`--gcc-mode`). bcc is the debug
(`dev`) build of this branch; the preamble forbids `--release` builds, so
compile-time ratios compare a debug bcc with a release Clang.

Host: Ubuntu 24.04, glibc 2.39, Linux 6.8, an AMD EPYC with AVX-512 (F, BW,
VL, VNNI), VAES, VPCLMULQDQ, GFNI, SHA, BMI2 and RDRAND, 8 processors shared
with other agents (load averages of 8 to 21 during the runs, which only the
wall-clock times feel).

Reproduce, from the repository root (`SRC` holding the archives):

```sh
python3 scripts/real_world_builds.py fetch --sources SRC zstd libuv redis
python3 scripts/real_world_builds.py run --sources SRC --output OUT \
    --cc BCC --reference-cc CLANG --project redis --arm clang
python3 scripts/real_world_builds.py run ... --project redis --arm bcc --personality clang
python3 scripts/real_world_builds.py run ... --project redis --arm bcc-native --personality clang
python3 scripts/real_world_builds.py run ... --reference-cc /usr/bin/gcc --project redis --arm gcc
python3 scripts/real_world_builds.py run ... --project redis --arm bcc --personality gcc
python3 scripts/real_world_builds.py report OUT
```

## Manifest

| Project | Version | Build system | What it exercises | Tests run |
| --- | --- | --- | --- | --- |
| zstd | 1.5.6 | Makefiles | BMI2 dispatch by `target` attributes, x86-64 Huffman decoder in a `.S` file through `CC` | `test-zstd` (playTests), fuzzer and zstream 60 s each, invalid dictionaries, legacy, decodecorpus, pool; the fuzzer again with `-DZSTD_DISABLE_ASM -DDYNAMIC_BMI2=0` |
| libdeflate | 1.22 | CMake | dispatch over SSE2, PCLMULQDQ, AVX2, BMI2, AVX-512, VPCLMULQDQ, AVX-VNNI | ctest (8), and again with `LIBDEFLATE_DISABLE_CPU_FEATURES` forcing the AVX2, SSE2 and generic paths |
| xxHash | 0.8.2 | Makefile | `xxh_x86dispatch.c` (SSE2, AVX2, AVX-512) | `check`, `test` (C90, namespace, no-stdlib, no-XXH3 builds), the detected dispatch path |
| libsodium | 1.0.20 | Autoconf, libtool | a probe per x86 instruction family, run-time dispatch, `.S` files | `make check` (80) |
| Mbed TLS | 3.6.2 | CMake | AES-NI by inline assembly, PCLMUL, SHA | ctest (130 suites), `selftest` with its AES-NI note |
| zlib-ng | 2.2.2 | CMake | probes for every intrinsic family; dispatch | ctest without GoogleTest (69); and with `WITH_OPTIM=OFF` |
| Opus | 1.5.2 | Autoconf, libtool | SSE to AVX2 intrinsics, run-time CPU detection | `make check` (15); with `-DFUZZING` (each call takes a random supported path); with `--disable-intrinsics` |
| libuv | 1.49.2 | CMake | threads, atomics, epoll and io_uring | its runner (440 tests) over loopback |
| nginx | 1.26.2 | its own `configure` | its compiler probes, system OpenSSL, PCRE2, zlib | a loopback smoke test (8 checks: static, gzip, PCRE2 rewrite, 404, proxy) |
| Redis | 7.2.6 | Makefiles, bundled jemalloc's Autoconf | threads, atomics, jemalloc, Lua | 18 Tcl unit suites (1,771 tests) over loopback |
| musl | 1.2.5 | its own `configure` | probes flag by flag, inline assembly, `.s` sources | a static program against the built `libc.a`, output compared |
| BusyBox | 1.36.1 | Kconfig (`defconfig` without `tc`) | GNU C throughout | its testsuite (914) |
| CPython | 3.13.1 | Autoconf | computed gotos, atomics, bundled libmpdec, expat, HACL* | 50 regression-test modules |
| jq | 1.7.1 | Autoconf, bundled oniguruma's Autoconf | decNumber, oniguruma | `make check` (29) |
| GNU make | 4.4.1 | Autoconf, gnulib | | its Perl test suite |
| GNU grep | 3.11 | Autoconf, gnulib | several hundred gnulib probes | `make check` (297) |
| libxml2 | 2.13.5 | Autoconf, libtool | threads | `make check` (runtest, testapi, testchar, the fuzzer seeds), totals compared |
| libjpeg-turbo | 3.0.4 | CMake, `WITH_SIMD=0` | the C codec without NASM | ctest (590 MD5-checked round trips) |

The hashes and URLs are in `scripts/real_world_builds.json`. Three manifest
choices apply to every arm: nginx is configured with `-Wno-error` and Mbed TLS
with `MBEDTLS_FATAL_WARNINGS=OFF`, since the reference Clang 23 itself warns
of their sources (`-Wunterminated-string-initialization`) under the
projects' `-Werror`; Redis builds with `OPTIMIZATION=-O2`, since its default
`-O3 -flto` needs an LLVM linker plugin the system's `ld` lacks, as QuickJS's
did in the first campaign.

## Results

Each bcc row is compared with the reference of its identity (the `clang`
row, or `gcc` for `bcc (gcc)`), in the first campaign's format: tests are
passed/run with skips apart, "exit status" marks a step only its exit status
judges, `[...]` is the dispatch path the step reported (the reference's after
`;` when it differs), and the ratio is the median over the project's
translation units of bcc's CPU time over the reference's.

| Project | Arm | Status | Configure differences | Tests (reference → arm) | Compile CPU ratio (median) |
| --- | --- | --- | ---: | --- | ---: |
| busybox | bcc (clang) | test-fail | 0 | check: 904/914 (10 fail) → 904/914 (10 fail) | 14.4 |
| busybox | bcc-native (clang) | test-fail | 0 | check: 904/914 (10 fail) → 904/914 (10 fail) | 14.8 |
| busybox | clang | test-fail | | check: 904/914 (10 fail) | |
| cpython | bcc (clang) | test-fail | 0 | test: 48/50 (2 fail) → 48/50 (2 fail) | 11.8 |
| cpython | bcc-native (clang) | test-fail | 0 | test: 48/50 (2 fail) → 48/50 (2 fail) | 14.4 |
| cpython | clang | test-fail | | test: 48/50 (2 fail) | |
| grep | bcc (clang) | pass | 0 | check: 295/297 (56 skip, 2 xfail) → 295/297 (56 skip, 2 xfail) | 8.9 |
| grep | bcc (gcc) | pass | 3 | check: 295/297 (56 skip, 2 xfail) → 295/297 (56 skip, 2 xfail) | 7.6 |
| grep | bcc-native (clang) | pass | 0 | check: 295/297 (56 skip, 2 xfail) → 295/297 (56 skip, 2 xfail) | 10.5 |
| grep | clang | pass | | check: 295/297 (56 skip, 2 xfail) | |
| grep | gcc | pass | | check: 295/297 (56 skip, 2 xfail) | |
| jq | bcc (clang) | pass | 1 | check: 29/29 → 29/29 | 3.5 |
| jq | bcc (gcc) | pass | 1 | check: 29/29 → 29/29 | 3.8 |
| jq | bcc-native (clang) | pass | 1 | check: 29/29 → 29/29 | 4.3 |
| jq | clang | pass | | check: 29/29 | |
| jq | gcc | pass | | check: 29/29 | |
| libdeflate | bcc (clang) | build-fail | 0 |  | 5.1 |
| libdeflate | clang | pass | | test: 8/8; test-no-avx512: 8/8; test-sse2-only: 8/8; test-generic: 8/8 | |
| libjpeg-turbo | bcc (clang) | pass | 0 | test: 590/590 → 590/590 | 4.6 |
| libjpeg-turbo | bcc-native (clang) | pass | 0 | test: 590/590 → 590/590 | 5.1 |
| libjpeg-turbo | clang | pass | | test: 590/590 | |
| libsodium | bcc (clang) | pass | 2 | check: 80/80 → 80/80 | 9.1 |
| libsodium | bcc (gcc) | pass | 2 | check: 80/80 → 80/80 | 9.3 |
| libsodium | bcc-native (clang) | pass | 2 | check: 80/80 → 80/80 | 7.7 |
| libsodium | clang | pass | | check: 80/80 | |
| libsodium | gcc | pass | | check: 80/80 | |
| libuv | bcc (clang) | test-fail | 0 | test: 429/440 (11 fail) → 429/440 (11 fail) | 16.6 |
| libuv | bcc-native (clang) | test-fail | 0 | test: 429/440 (11 fail) → 429/440 (11 fail) | 13.9 |
| libuv | clang | test-fail | | test: 429/440 (11 fail) | |
| libxml2 | bcc (clang) | pass | 1 | check: 6/6 → 6/6 (same output) | 5.7 |
| libxml2 | bcc-native (clang) | pass | 1 | check: 6/6 → 6/6 (same output) | 6.5 |
| libxml2 | clang | pass | | check: 6/6 | |
| make | bcc (clang) | pass | 0 | check: 1/1 → 1/1 | 4.1 |
| make | bcc-native (clang) | pass | 0 | check: 1/1 → 1/1 | 4.9 |
| make | clang | pass | | check: 1/1 | |
| mbedtls | bcc (clang) | test-fail | 0 | test: 129/130 (1 fail) → 129/130 (1 fail); selftest: exit status → exit status (same output) [AES note: AESNI code present (assembly implementation)., AES note: using AESNI.] | 8.0 |
| mbedtls | bcc-native (clang) | test-fail | 0 | test: 129/130 (1 fail) → 129/130 (1 fail); selftest: exit status → exit status (same output) [AES note: AESNI code present (assembly implementation)., AES note: using AESNI.] | 7.7 |
| mbedtls | clang | test-fail | | test: 129/130 (1 fail); selftest: pass [AES note: AESNI code present (assembly implementation)., AES note: using AESNI.] | |
| musl | bcc (clang) | pass | 0 | smoke: 13/13 → 13/13 (same output) | 3.0 |
| musl | bcc-native (clang) | build-fail | 0 |  | 3.3 |
| musl | clang | pass | | smoke: 13/13 | |
| nginx | bcc (clang) | pass | 1 | smoke: 8/8 → 8/8 | 16.1 |
| nginx | bcc (gcc) | pass | 1 | smoke: 8/8 → 8/8 | 13.9 |
| nginx | bcc-native (clang) | pass | 1 | smoke: 8/8 → 8/8 | 14.3 |
| nginx | clang | pass | | smoke: 8/8 | |
| nginx | gcc | pass | | smoke: 8/8 | |
| opus | bcc (clang) | pass | 1 | check: 15/15 → 15/15 | 7.3 |
| opus | bcc-native (clang) | pass | 1 | check: 15/15 → 15/15 | 6.4 |
| opus | clang | pass | | check: 15/15 | |
| opus-no-intrinsics | bcc (clang) | pass | 1 | check: 15/15 → 15/15 | 8.3 |
| opus-no-intrinsics | bcc (gcc) | pass | 1 | check: 15/15 → 15/15 | 8.1 |
| opus-no-intrinsics | bcc-native (clang) | pass | 1 | check: 15/15 → 15/15 | 7.1 |
| opus-no-intrinsics | clang | pass | | check: 15/15 | |
| opus-no-intrinsics | gcc | pass | | check: 15/15 | |
| opus-random-arch | bcc (clang) | pass | 1 | check: 15/15 → 15/15 | 8.7 |
| opus-random-arch | bcc-native (clang) | pass | 1 | check: 15/15 → 15/15 | 7.5 |
| opus-random-arch | clang | pass | | check: 15/15 | |
| redis | bcc (clang) | pass | 0 | test: 1771/1771 → 1771/1771 | 8.6 |
| redis | bcc (gcc) | pass | 0 | test: 1771/1771 → 1771/1771 | 6.3 |
| redis | bcc-native (clang) | pass | 0 | test: 1771/1771 → 1771/1771 | 10.5 |
| redis | clang | pass | | test: 1771/1771 | |
| redis | gcc | pass | | test: 1771/1771 | |
| xxhash | bcc (clang) | pass | 0 | check: exit status → exit status; test: exit status → exit status; dispatch: exit status → exit status [SSE2, AVX2; reference: SSE2, AVX2, AVX512F] | 4.8 |
| xxhash | bcc-native (clang) | pass | 0 | check: exit status → exit status; test: exit status → exit status; dispatch: exit status → exit status [SSE2, AVX2; reference: SSE2, AVX2, AVX512F] | 4.7 |
| xxhash | clang | pass | | check: pass; test: pass; dispatch: pass [SSE2, AVX2, AVX512F] | |
| zlib-ng | bcc (clang) | pass | 3 | test: 69/69 → 69/69 | 6.0 |
| zlib-ng | bcc-native (clang) | pass | 3 | test: 69/69 → 69/69 | 6.0 |
| zlib-ng | clang | pass | | test: 69/69 | |
| zlib-ng-generic | bcc (clang) | pass | 0 | test: 69/69 → 69/69 | 7.0 |
| zlib-ng-generic | bcc (gcc) | pass | 0 | test: 69/69 → 69/69 | 5.0 |
| zlib-ng-generic | bcc-native (clang) | pass | 0 | test: 69/69 → 69/69 | 6.3 |
| zlib-ng-generic | clang | pass | | test: 69/69 | |
| zlib-ng-generic | gcc | pass | | test: 69/69 | |
| zstd | bcc (clang) | pass | 0 | test-zstd: exit status → exit status; test-fuzzer: exit status → exit status; test-zstream: exit status → exit status; test-misc: exit status → exit status; test-no-asm: exit status → exit status | 3.7 |
| zstd | bcc (gcc) | pass | 0 | test-zstd: exit status → exit status; test-fuzzer: exit status → exit status; test-zstream: exit status → exit status; test-misc: exit status → exit status; test-no-asm: exit status → exit status | 2.0 |
| zstd | bcc-native (clang) | pass | 0 | test-zstd: exit status → exit status; test-fuzzer: exit status → exit status; test-zstream: exit status → exit status; test-misc: exit status → exit status; test-no-asm: exit status → exit status | 2.9 |
| zstd | clang | pass | | test-zstd: pass; test-fuzzer: pass; test-zstream: pass; test-misc: pass; test-no-asm: pass | |
| zstd | gcc | pass | | test-zstd: pass; test-fuzzer: pass; test-zstream: pass; test-misc: pass; test-no-asm: pass | |

Which compiler ran: every `bcc (clang)` and `bcc-native (clang)` row ran the
debug build of `e15937770` (compiler sources as of `ff13027c2`, after
merging `main` at `bd2fc84c4`, PR #547; binary SHA-256 `33f9f6fe...`); the
`bcc (gcc)` rows ran `8797d193d` (`d36c3c4e...`), which differs from it only in
F8's Clang-identity change. Each result file records its binary's SHA-256.
The first runs, at `main` (`cb7216096`) and at intermediate commits, found the
findings below; the table is the reruns.

CPython's summary counts subtests too: 10,030 run in every arm, with 320
skipped under Clang and the LLVM arm and 322 under the native arm. The two
extra skips are not named in the non-verbose log, and no module's result
differs; they are left unidentified.

**Programs the fixes do not touch.** The Lua 5.4.7 and zlib 1.3.1 sources
(34 and 15 files) were compiled by `main` (`bd2fc84c4`) and this branch in
five ways each: bcc's IR and LLVM IR at `-O2`, native assembly, `-E`, and an
`-O2` object. 233 of the 245 outputs are byte-identical. Six are Lua's IR
and LLVM IR for `ldebug.c`, `lgc.c` and `ltm.c`, which differ only in the
`align` of accesses through pointers converted from `char *` arithmetic (F5:
`align 1` became the type's 8, as Clang gives it). The other six are
`gzlib.c`, `gzread.c` and `gzwrite.c` under `--clang-mode`, which neither
compiler compiles without zlib's configure definitions (`lseek` undeclared),
the same error from both.

## Findings

Each fix has a regression test that fails before it (checked by running it
on the tree without the fix) and passes after; tests that need no host
toolchain pass an explicit `--target` or use `-###`, `-nostdlibinc` or
`-fsyntax-only`.

### F1. Numbered clobbers (fixed, 7bf0798fd, beab82d12)

Mbed TLS 3.6.2's `library/aesni.c` (its inline-assembly AES-NI key
expansion, chosen when the build does not pass `-maes -mpclmul`) clobbers
`"0"`:

```c
asm ("..." : : "r" (rk), "r" (key) : "memory", "cc", "0");
```

GCC and Clang accept a register's index in their x86 register table as its
name; `"0"` is `%rax` in both. bcc refused it (`unknown register name in
asm`), and Mbed TLS did not build under any bcc arm. The two tables share
their first 18 entries and then differ (GCC 14: `fpsr`, `frame`, `xmm0`...;
Clang 23: `fpcr`, `fpsr`, `dirflag`, `frame`, `xmm0`..., up to the APX
registers at 180), and Clang reads the number in the radix its prefix
gives (`0x16`, `026` and `0b10110` are all `xmm0`). Each identity now reads
its compiler's table, after a `%` or `#`, which both take. After the
review, the Clang identity also takes the registers Clang's code never
allocates, by number or name (`argp`, `frame`, the control, debug, bound
and tile registers, `r16`-`r31`), as clobbers that change nothing, where GCC
and the GCC identity refuse them. One difference is left: GCC 14 refuses
indices 52-75 (`xmm16`-`xmm31`, `k0`-`k7`) without `-mavx512f`, and bcc's GCC
identity takes them, as it takes those registers by name. Regression test:
`semantic_analysis::tests::assembly::clobbers_name_registers_by_their_number_in_each_compilers_table`,
whose expectations were read from Clang 23's `~{...}` clobbers and GCC 13's
errors for every index.

### F2. `<cet.h>` (fixed, b3c1a9c69)

libsodium's `AC_CHECK_HEADERS([cet.h])` answered `no` under bcc and `yes`
under Clang and GCC, which both ship the header (macros for Control-flow
Enforcement in assembly sources, nothing in C). bcc now ships Clang's,
for its own, GCC and Clang identities, and not for MSVC's and TCC's, which
ship none. Regression test:
`build_system_probes::autoconf_finds_cet_h_where_the_compiler_ships_it`.

### F3. `-pie` beside `-static`, `-shared` or `-r` (fixed, 6178ddd7a)

libtool's check of the static flag links with the project's `LDFLAGS` and
`-static` and counts any warning as failure. libsodium puts `-pie` in
`LDFLAGS`; Clang's link reads neither `-pie` nor `-no-pie` beside `-static`,
`-shared` or `-r` (`getPIE`) and warns `argument unused during compilation:
'-pie'`, so libtool answers `lt_cv_prog_compiler_static_works=no`. bcc's
Clang identity was silent (`yes`), and refused `-shared -pie` outright
with clap's conflict error. It now warns as Clang does, in order, and drops
the option from the link. Regression test:
`build_system_probes::clang_reads_no_pie_option_beside_static_shared_or_r`
(seven command lines, through `-###`). After the review, the GCC identity
links what the last of `-shared`, `-pie` and `-no-pie` asks for, as GCC 13's
`-v` link lines show (`-shared -pie` a position-independent executable,
`-pie -shared` a shared library), where it refused the pairs; four more
cases in the same test.

### F4. `__has_warning` (fixed, 4b5a2cab1, 75c15ed18)

Opus 1.5.2's `celt/x86/x86cpu.h` tells Clang 8 and later apart with
`__has_warning("-Wextra-semi-stmt")` under `__clang__`; bcc's Clang identity
had no such query, so the `#if` was a function call and every Opus
configuration with intrinsics stopped at its first file. The Clang
identities now define `__has_warning` and answer from Clang 23's warning
group table (`clang-warning-groups.list`, which the driver already read for
`-Wunknown-warning-option`; the table moved to `configuration` so the
preprocessor reads it in the WebAssembly build too): every group in it,
those with no warnings included, answers 1; a negated option, `-Weverything`
and unknown names 0; the operand is one or more concatenated ordinary string
literals, not macro-replaced (`__has_warning(WW)` with `#define WW
"-Wunused"` is Clang's error, which the review found bcc answered 1 for),
anything else Clang's error. The review also found the one group of the
1,186 that `__has_warning` answers 1 for and the Clang identity's command line
did not take: `-Wreturn-local-addr`, Clang's alias of
`-Wreturn-stack-address`, which bcc knew as GCC's alone; the Clang identity
now maps it, on the command line and in pragmas. Regression tests:
`preprocessing_cli::every_group_has_warning_knows_is_an_option_clang_takes`
(each group as `-W`, `-Wno-`, `-Werror=` and a pragma) and
`preprocessing_cli::has_warning_answers_as_clang_does`, Clang 23's `-E -P`
output. bcc does not give Clang's `-Wmalformed-warning-check` warning for an
operand that is not `-W...` (it answers 0 silently). The entity snapshot
(`tests/fixtures/semantic/entity-policy.snap`) moved by one string cache
identifier, since the new name is interned at start-up.

### F5. Addresses from opaque pointer arithmetic (fixed, 8844978c9)

libuv 1.49.2's test runner did not link under bcc's LLVM arm:

```text
ld.lld: error: undefined symbol: __atomic_exchange
>>> referenced by async.c.o:(uv__async_io) in archive libuv.a
```

`uv__async_io` reaches its handle through `container_of`, `(uv_async_t *)
((char *) q - offsetof(uv_async_t, queue))`, then exchanges an `_Atomic int`
member. Lowering kept the pointee alignment of `char` as a fact about the
address `(char *) q - 16`, so the member's address promised one byte, and an
exchange below its size's alignment went to libatomic's generic
`__atomic_exchange`. That is a link failure here, and where libatomic is
linked a lock-based exchange of an object that other code updates with
`lock xchg`, which is not atomic with respect to it. C99 6.3.2.3p7 makes a
pointer converted to `uv_async_t *` aligned for that type, and Clang
accesses the member with its type's alignment. An address computed from an
opaque pointer now stays opaque; known storage (a local `char` array) keeps
its own alignment, so `*(int *)(buf + 1)` on a stack buffer is still a
one-byte-aligned load. Regression test:
`lowering::tests::complex::pointers_converted_from_opaque_arithmetic_promise_their_type`.
This changes the alignment bcc gives a load or store through a pointer
converted from `char *` arithmetic in every program that does so, to what
Clang gives it.

### F6. Links to `/dev/null` (fixed, 4a717b038)

musl's configure checks each linker option by `$CC -nostdlib -shared
OPTION -o /dev/null conftest.c`. bcc compiles the source to a temporary
object beside the output, `/dev/null.bcc-PID-N.o`, which the user cannot
create, so every such link failed (`cannot build '/dev/null': Permission
denied`) under every personality and back end, and musl's `config.mak`
lost `--sort-section`, `--sort-common`, `--gc-sections`, `--hash-style=both`,
`--no-undefined`, `--exclude-libs=ALL`, `--dynamic-list` and `-lgcc
-lgcc_eh` (10 answers). The temporary object now goes to the temporary
directory when the output's directory refuses it. Regression test:
`build_system_probes::links_to_dev_null_as_configure_scripts_do` (three
command lines, both back ends; Linux only, since it links).

### F7. `#pragma weak NAME` (fixed, e9815946b)

gnulib's check whether imported symbols can be declared weak (GNU grep 3.11,
`gl_cv_have_weak`, `HAVE_WEAK_SYMBOLS`) links

```c
extern void xyzzy ();
#pragma weak xyzzy
int main (void) { xyzzy (); return 0; }
```

which links only if the reference is weak. bcc read `#pragma weak` only to
keep the name out of constant folding; the symbol stayed strong (`U xyzzy`),
the link failed, and grep's configure answered `no` where Clang and GCC
answer `yes`. The pragma now makes the external entity weak, defined or not.
GCC applies it wherever it appears; Clang leaves strong a definition it has
emitted before the pragma (`void f(void) {}` then `#pragma weak f` is `T f`
with Clang, `W f` with GCC), which bcc follows by the definition's place.
Clang replaces macros in the pragma's operand and GCC does not (`#define N15
m15` then `#pragma weak N15` makes `m15` weak under Clang only), and GCC
refuses a pragma naming a `static` entity declared before it (`weak
declaration of 'f' must be public`) where Clang leaves the entity local;
bcc follows each identity in both since the review. The weak alias form,
`#pragma weak NAME = TARGET`, which bcc accepted and emitted no alias for,
is refused by name (L3). Regression test:
`semantic_analysis::tests::entity_attributes::weak_pragmas_make_their_entities_weak`,
ten placements whose expected answers are `nm` of Clang 23's and GCC 13's
objects, and GCC's error.

### F8. `-fno-tree-loop-distribute-patterns` under the Clang identity (fixed, ff13027c2)

musl's configure keeps `-fno-tree-loop-distribute-patterns` for
`CFLAGS_MEMOPS` if the compiler takes it under
`-Werror=unknown-warning-option`. Clang 23 reports it as an unknown argument;
bcc took it in both identities (mapping it to `-fno-builtin-memset` and the
like, GCC's meaning). The Clang identity now refuses it as Clang does.
Regression check in `personality_cli::no_builtin_keeps_library_calls_as_written` (the test that already
pinned the GCC mapping).

### Explained differences

- **The linker** (every libtool project): `lt_cv_path_LD` names the bundled
  `ld.lld`, as in the first campaign.
- **nginx's `NGX_COMPILER`**: the compiler's own version string (`clang 23.1.5
  (bcc 0.1.0, a Clang-compatible C compiler; not Clang)`, `gcc 14.2.0 (bcc
  0.1.0)`).
- **GCC 14.2 against GCC 13.3** (`bcc (gcc)` rows): bcc's GCC identity claims
  GCC 14.2, which ships `<stdckdint.h>` (grep's `HAVE_STDCKDINT_H`).
- **AVX-512** (L1): zlib-ng's `HAVE_AVX512_INTRIN`, `HAVE_AVX512VNNI_INTRIN`
  and `HAVE_VPCLMULQDQ_INTRIN`, libsodium's `HAVE_AVX512FINTRIN_H`, and the
  dispatch path xxHash selects; since #553 only zlib-ng's three, on the
  native arm.
- **Reference failures, the same tests in every arm**: libuv's 11 (`fs_chown`,
  `fs_copyfile`, `fs_event_watch_file_twice`, `fs_read_bufs`,
  `fs_readdir_file`, `fs_scandir_early_exit`, `fs_scandir_file`,
  `pipe_connect_to_file`, `spawn_setgid_fails`, `spawn_setuid_fails`,
  `thread_priority`: the sandbox's user namespace, its single mapped user and
  its scheduling limits), BusyBox's 10, CPython's 2 (`test_unicode`, which
  3.13 no longer has, and `test_os`), and Mbed TLS's `psa_crypto` suite
  (persistent keys under `ctest -j3`).

### L1. AVX-512, VPCLMULQDQ and AVX-VNNI intrinsics (resolved: #553, phase 1)

**Resolved (2026-12-19).** #553 gives the intrinsics these projects use
(`docs/design/avx512.md`: bcc's own generated headers, loaded only for a
unit that names them, the ZMM convention, the features and macros). Rerun
through this tool and its manifest, Clang personality, against the pinned
Clang:

| Project | bcc | bcc-native |
| --- | --- | --- |
| libdeflate | pass: test, test-no-avx512, test-sse2-only, test-generic 8/8 each; 0 configure differences | the same |
| zlib-ng | pass 69/69; 0 configure differences | pass 69/69; its `HAVE_AVX512_INTRIN`, `HAVE_AVX512VNNI_INTRIN` and `HAVE_VPCLMULQDQ_INTRIN` probes answer no: each returns `__m512i` from an external function, which the native back end refuses by name until it has ZMM registers (the design note's phase 2) |
| libsodium | pass 80/80; `HAVE_AVX512FINTRIN_H` as Clang's; only the linker's path differs | build-fail: the Argon2 AVX512F file passes `__m512i` to its `static` helper `muladd` in ZMM registers, which the native back end refuses by name (phase 2) |
| xxHash | pass; dispatch `SSE2, AVX2, AVX512F` as Clang's | the same |

What phase 1 leaves (the `_round` forms, AVX512DQ, FP16, BF16) none of
these projects uses; the native back end's ZMM registers (phase 2) are
what libsodium's native build and zlib-ng's native probes wait for. The
original finding follows.

[`avx512-intrinsics.c`](real-world-builds-reproducers-2026-12-18/avx512-intrinsics.c):
libdeflate 1.22 compiles its CRC-32 and Adler-32 variants for
`vpclmulqdq,avx2`, `avx512bw,avx512vl` and `avxvnni` whenever the compiler
claims Clang 6 or GCC 8 (`_mm256_clmulepi64_epi128`,
`_mm256_ternarylogic_epi32`, `_mm256_dpbusd_avx_epi32`, `_mm512_*`); bcc's
headers have none of them, so libdeflate does not build under any bcc arm.
The same gap makes zlib-ng's and libsodium's probes answer no and xxHash's
dispatch take AVX2 where Clang's build takes AVX-512F (the tests pass on
both paths). Clang 23's `avx512*intrin.h`, `vpclmulqdqintrin.h`,
`avxvnniintrin.h` and their friends are some 40,000 lines over more than
1,000 builtins, each needing IR, LLVM lowering, native instruction selection
with EVEX encoding and mask registers, and interpreter answers: a new
instruction family, as the brief anticipates, not attempted. A staged start
that would build libdeflate is the 256-bit VPCLMULQDQ and AVX-VNNI forms
plus `vpternlogd` on 256-bit vectors (about 10 intrinsics, 1,500-2,500
lines with both back ends), but libdeflate also compiles its 512-bit
variants, so a usable subset still needs `__m512i` and `__mmask` types.

### L2. Clang 23's `-Wunterminated-string-initialization` (fixed after the campaign)

[`unterminated-string-initialization.c`](real-world-builds-reproducers-2026-12-18/unterminated-string-initialization.c):
Clang 23 warns under `-Wextra` of a character array initialized by a string
whose terminating null does not fit (`char a[5] = "\x84\xaa\x63\x55\xe7"`);
bcc did not. nginx (which configures `-Werror` for Clang) and Mbed TLS
(`MBEDTLS_FATAL_WARNINGS`) stop with Clang 23 itself and built with bcc; the
campaign turns `-Werror` off for every arm. bcc's Clang identities now give
the warning as Clang does, in `-Wextra`, at the string, except where the last
character kept is a null character or GNU `nonstring` marks the array.
GCC 14 has no such warning in C. With
`-Werror` left on (the manifest's `-Wno-error` and `MBEDTLS_FATAL_WARNINGS=OFF`
removed in a copy), Clang 23 and bcc's Clang personality now stop at the same
units: nginx's `ngx_http_v2_filter_module.c` and Mbed TLS's
`tests/src/psa_exercise_key.c`, with the same lines and columns. The manifest
keeps `-Werror` off, so the projects' tests still run.
Regression tests: `tests/integration/unterminated_strings.rs`.

### L3. `#pragma weak NAME = TARGET` (fixed after the campaign)

[`weak-pragma-alias.c`](real-world-builds-reproducers-2026-12-18/weak-pragma-alias.c):
a weak alias (`W a` beside `T b` with Clang and GCC). bcc refused it by name.
It is now a weak alias on every target, back end and the interpreter, through
the `alias` machinery, each identity as its compiler does: GCC applies the
pragma to `NAME`'s declaration wherever it is and declares a `NAME` the unit
does not; Clang carries the pragma out where it is read when a file-scope
declaration answers `TARGET`, and otherwise at `TARGET`'s first later
declaration with external linkage, declaring `NAME` with `TARGET`'s type
(`semantic_analysis/attributes/weak_pragmas.rs`). A generated differential of
222 units (the alias against a defined, declared, static or tentative
function or object, `NAME` undeclared, declared, defined or called, in six
orders, and fourteen plain-form placements) compares `readelf -s` of Clang
23's and GCC 14's objects (accept or reject, binding, and which symbol each
weak alias shares its address with) with bcc's under each identity on the
LLVM and native back ends: no disagreement under GCC, and under Clang only
the cases bcc refuses by name, an alias whose `NAME` is declared with
another kind than `TARGET` (`extern int a;` beside a function `b`), which
Clang declares twice over and accepts. An independent review's matrix of
155 units (GCC 14.2 and Clang 23, three arms) then found an `inline` `NAME`
reaching the IR verifier, Clang's second declaration of a `NAME` declared
already (whose later use is ambiguous there, and whose label, visibility and
`static` linkage are its own), pragmas carried out within a body or a
declaration, and code Clang emits as it reads it (`extern inline`, `used`);
after the fixes it disagrees with GCC 14.2 nowhere but in a pre-existing
section difference of the native back end, and with Clang only where bcc
refuses by name (`NAME` declared `static`, or with another kind than
`TARGET`). Regression tests: `tests/integration/weak_pragmas.rs`.

### L4. Clang's order for a use before `#pragma weak` (fixed after the campaign)

[`weak-pragma-order.c`](real-world-builds-reproducers-2026-12-18/weak-pragma-order.c):
Clang 23 leaves an undefined reference strong when a function that uses it
is emitted before the pragma (`U f`); GCC makes it weak (`w f`). bcc now
follows each: under the Clang identities an undefined entity that an external
function's body or an external object's initializer referenced before the
pragma stays strong, as Clang generates those as it reads them; a static
function's body, which Clang defers to the end of the unit, and a pragma
inside the function that uses the entity leave it weak. A declaration only
in a block before the pragma does not answer it under Clang either (`U f`,
with the warning below). bcc now also gives Clang's `weak identifier 'x' never
declared` (no group: `-w`, `-Wno-everything` or a pragma ignoring
`-Weverything` silence it) after the unit, before Clang's other reports
there, and its `-Wmalformed-warning-check` for `__has_warning("foo")`.

### L5. The native back end's scratch registers (left)

[`native-r10-operand.c`](real-world-builds-reproducers-2026-12-18/native-r10-operand.c):
musl's system calls of four or more arguments pass the fourth in `%r10`
through a local register variable (`register long r10 __asm__("r10")`).
The native back end keeps `%r10` and `%r11` for reloading spilled values
(`conv::SCRATCH`) and refuses any asm operand fixed in them ("inline
assembly with operands that need the same register"), so musl does not
build with `--backend=native`; the LLVM back end builds and passes. Lifting
it needs the reloads around such a statement to use other registers: a
per-function choice of scratch registers (two callee-saved ones, saved in
the prologue, when a function's asm names `%r10` or `%r11`), threaded through
`regalloc/rewrite.rs`, the prologue and the allocation checker, about 200-300
lines with tests. Any Linux system-call wrapper with four or more arguments
written this way (musl, glibc's inline system calls, the kernel's nolibc)
hits it.

### L6. Driver options no project passed (left)

[`driver-options.sh`](real-world-builds-reproducers-2026-12-18/driver-options.sh):
`-static-pie`, which Clang and GCC link, is an unknown argument under both
identities; no build passed it. The review found `-emit-llvm` worse than this
record first said: both personalities read it as `-e mit-llvm`, so `-c
-emit-llvm -o m.bc` wrote a native object named `m.bc` with only an
unused-input warning, and `-emit-llvm m.c -o e.out` linked an executable
whose entry point is 0 (Clang: `-emit-llvm cannot be used when linking`).
Both personalities now refuse `-emit-llvm` by name and write nothing
(`personality_cli::emit_llvm_is_refused_by_name`), until it is implemented.

### L7. Control-flow Enforcement in assembly sources (fixed after the campaign)

[`cet-assembly.S`](real-world-builds-reproducers-2026-12-18/cet-assembly.S):
`clang -fcf-protection -c cet-assembly.S` defines `__CET__` while
preprocessing the source, so `<cet.h>` adds the IBT and SHSTK property note;
bcc handed a `.S` file to the bundled assembler without
`-fcf-protection`, so `__CET__` was undefined there and the object lacked
the note. bcc now passes the identity's reading of the options (Clang's last
`-fcf-protection` replaces the earlier ones, GCC 14's adds to them) to the
preprocessing of an assembly input, so `__CET__` is 3, 1 or 2 as with each
compiler and the object has the note; a `.s` input takes nothing from the
option, as in Clang. For C, the LLVM back end already put `endbr64` at
function entries, indirect-jump targets and `setjmp` return points and
`notrack` on jump-table jumps as Clang 23 does, and the native back end
refuses `-fcf-protection` by name. Regression test:
`assembler_cli::tests::cf_protection_defines_cet_for_preprocessed_assembly`.

### Fixed after the review, beyond the findings

- **Outputs that name a directory.** The native back end's assembler
  replaced an empty directory given as `-o` with the object; every output is
  now refused with the system's error, and the directory stays
  (`personality_cli::outputs_never_replace_a_directory`). Pre-existing.
- **The driver.** A compiler path that does not exist stops the run before
  anything is created or removed; a finished step's scope and process group
  are stopped, so nothing a step started (nginx's daemon) outlives it; the
  nginx smoke test's requests time out after 10 seconds. With unit tests.

## Refusals and gaps real code hits

No bcc arm of either personality met a by-name refusal of the front end,
lowering or the LLVM back end in any project's build or configure run (the
`unknown argument` lines in the logs are Autoconf's `-V`, `-qversion` and
`-version` probes, which Clang answers the same way). What real code hit,
ranked by the projects it stopped or changed:

| Gap | Projects | Effect |
| --- | --- | --- |
| AVX-512, VPCLMULQDQ, AVX-VNNI intrinsics (implicit declarations, L1; resolved by #553) | libdeflate; zlib-ng, libsodium, xxHash | libdeflate did not build; three probe answers in zlib-ng, one in libsodium; xxHash dispatched to AVX2. Since #553: all build and pass as Clang's on the LLVM arm; on the native arm zlib-ng's three probes answer no and libsodium does not build (ZMM registers, phase 2) |
| Native back end: asm operands fixed in `%r10`/`%r11` (by name, L5) | musl | the native arm does not build |
| `-Wunterminated-string-initialization` not given (L2, since fixed) | nginx, Mbed TLS | bcc built where Clang 23 stops under `-Werror` |
| Fixed in this campaign: numbered clobbers (F1), `__has_warning` (F4), opaque-pointer alignment (F5) | Mbed TLS; Opus (3 configurations); libuv | did not build or link |
| Fixed in this campaign: `<cet.h>`, `-pie` beside `-static`, `/dev/null` links, `#pragma weak`, `-fno-tree-loop-distribute-patterns` (F2, F3, F6-F8) | libsodium; musl; grep | wrong configure answers |

## Not attempted

- curl, OpenSSL `no-asm`, LibreSSL, libevent, nghttp2, jemalloc and mimalloc
  on their own (Redis builds its bundled jemalloc, whose configure answers
  match), dash, coreutils, findutils, diffutils, tar, ncurses, readline,
  Ruby, Perl, PostgreSQL, Git, TinyCC bootstrapping itself, c-ares, LMDB,
  Duktape, MicroPython, Wren, mruby, the stb libraries, cmark and
  libarchive: not run, for time. libjpeg-turbo's SIMD needs NASM, which the
  host lacks, so only its C build ran.
- The full test suites of CPython (50 modules of about 480), Redis (18 unit
  suites of its 70-odd, no cluster or sentinel tests) and BusyBox's
  `make check` only; zstd's fuzzers ran 60 s each instead of their
  defaults, and Mbed TLS's `ssl-opt.sh` and `compat.sh` (network) did not
  run.
- Forced dispatch paths: libdeflate's (`LIBDEFLATE_DISABLE_CPU_FEATURES`)
  are in the manifest but its bcc arms do not build (L1); Opus's random
  downgrade (`-DFUZZING`) stands in for forcing each of its paths; zstd's
  BMI2 and assembly paths are covered by its default and `test-no-asm` runs.
  xxHash, zlib-ng, libsodium and Mbed TLS have no run-time switch.
- `--opt=bcc` arms and bcc's own command line, which the first campaign
  covered.
- A release build of bcc, so no like-for-like compile-time comparison.
- The Windows targets.
