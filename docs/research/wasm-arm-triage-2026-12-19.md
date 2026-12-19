Research date: 2026-12-19.

# WebAssembly arm triage

The surveys ran GCC's `gcc.c-torture/execute` through bcc's WebAssembly back
end and counted 1,481 passing tests under the Clang identity and 1,547 under
`--compiler-identity=gcc` (of 1,677; the
[2026-12-18 record](gcc-torture-execute-linux-2026-12-18.md)), but nobody
had classified the failures. This record classifies every failing test of
the torture and `gcc.dg` run suites, the program fixtures and the
differential generators on the WebAssembly arm against Clang 23 targeting
the same `wasm32-wasip1` runtime, fixes what bcc should do as Clang does,
and lists what remains with estimates.

**Result.** Of the torture tests that Clang's `wasm32-wasip1` build passes,
every one now passes on bcc's unoptimized WebAssembly arm but one, which
fails on all six x86 arms too (`20021127-1.c`, which expects GCC to fold
`llabs`). Unoptimized, the Clang identity passes 1,572 (was 1,493 with the
same runner; 1,481 by the old survey script) and the GCC identity 1,641
(was 1,560; 1,547). One invalid module (`size_t` of an object-size query
on wasm32) and one superlinear back-end stage were found and fixed. No
test passes on every x86 arm and gives a wrong result on WebAssembly
because of a bcc miscompile; the two that do are environment differences
(a 1 MiB shadow stack; frames kept out of linear memory).

## Method

- **Compiler.** bcc dev-profile builds of `main` at `bd2fc84c4` (before)
  and of this branch (after; `b3` is the branch before `<fenv.h>`,
  `posix_memalign` and `-mtail-call`, `final` its head).
- **Runtime.** Node 26.13.1's WASI preview 1 through
  `scripts/wasm/run.mjs`, as the survey and the tests use it; a trap exits
  132 with the engine's message, `abort` 134. Modules were validated by
  Node's `WebAssembly.Module` (`run.mjs --validate`, as the tests do).
- **Reference.** wasi-sdk 34 (`clang version 23.1.0-wasi-sdk`, wasi-libc
  sysroot), installed under `~/.local/wasi-sdk-34` on this machine, at
  `-O0` with each test's applied options and `-lm`, run by the same
  `run.mjs` (`build/scratch.wasm/tools/clang_ref.py`, `clang_ref_dg.py`).
  Its default stack is 64 KiB against bcc's 1 MiB.
- **Corpus.** GCC 15.2.0's testsuite, the 1,677 top-level execute sources
  and the 2,117 `gcc.dg` and `gcc.dg/torture` run tests the `gcc.dg`
  runner selects.
- **Runners.** This branch adds two WebAssembly arms to
  `scripts/run_gcc_torture_execute.py` and `scripts/run_gcc_dg_execute.py`:
  W0 (bcc's default level) and W1 (`--opt=bcc`), selected only by `--arms`,
  so the default six arms and their counts are unchanged. They compile for
  `wasm32-wasip1` whatever `--target` says, apply the source's options as
  the x86 arms do (the old `scripts/wasm/survey_torture.py` passed every
  `-f` option, so 13 tests failed there on an option bcc does not take), run
  under Node without the address-space cap (Node's WebAssembly memories
  reserve far more than they commit), classify the back end's refusals as
  `wasm-unsupported`, an undefined symbol as `link-error`, and a trap as a
  wrong result whose `trap_kind` is the engine's message. The `gcc.dg`
  runner refuses `--target-selectors` with them, whose evaluator decides
  selectors for x86-64 Linux LP64. Three workers, a 60-second deadline per
  compile and run, each run in a `systemd-run` scope capped at 3 GB.

```sh
python3 scripts/run_gcc_torture_execute.py --source <gcc-15.2.0> --bcc <bcc> \
    --target x86_64-unknown-linux-gnu --arms W0,W1 [--bcc-option=--compiler-identity=gcc] \
    --output <dir> --output-anywhere --jobs 3 --timeout 60
python3 scripts/run_gcc_dg_execute.py --source <gcc-15.2.0> --bcc <bcc> \
    --target x86_64-unknown-linux-gnu --arms W0 --bcc-option=--compiler-identity=gcc \
    --output <dir> --output-anywhere --jobs 3 --timeout 60
```

The x86 comparison takes each test's six arms from the 2026-12-18 sweep
(`build/scratch.sweep1218/execute-top*`, `dg-noflags`), whose binary
differs from `main` only outside the WebAssembly back end and lowering's
WebAssembly paths. The old survey script on `main` reproduced the sweep's
1,481 for the Clang identity test for test; its GCC-identity run on `main`
was cut off by a time limit and is not counted again (the sweep's 1,547
stands).

## Torture execute, before and after

| | Clang W0 | Clang W1 | GCC W0 | GCC W1 |
| --- | ---: | ---: | ---: | ---: |
| `main` | 1,493 | 1,489 | 1,560 | 1,556 |
| branch | 1,572 | 1,568 | 1,641 | 1,637 |

Classes on `main` and on the branch (`b3`; `final` changes no torture
test):

| Class | Clang W0 main | after | Clang W1 main | after | GCC W0 main | after | GCC W1 main | after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| pass | 1,493 | 1,572 | 1,489 | 1,568 | 1,560 | 1,641 | 1,556 | 1,637 |
| frontend-error | 90 | 88 | 90 | 88 | 12 | 10 | 12 | 10 |
| lowering-unsupported | 3 | 3 | 3 | 3 | 11 | 11 | 11 | 11 |
| wasm-unsupported | 77 | 4 | 77 | 4 | 85 | 11 | 85 | 11 |
| wrong-result | 12 | 10 | 16 | 14 | 7 | 4 | 11 | 8 |
| link-error | 2 | 0 | 2 | 0 | 2 | 0 | 2 | 0 |

### Every failure on `main`, classified

Unoptimized (W0; 184 failures under the Clang identity, 117 under GCC's),
with what Clang's `wasm32-wasip1` build does with the same test; W1
differs only where noted.

| Root cause | Clang id. | GCC id. | Clang wasm32 | Now |
| --- | ---: | ---: | --- | --- |
| Inline assembly with an empty template (`asm ("" : "+r" (x))`), refused | 71 | 71 | passes | runs (fix 1) |
| Inline assembly with x86 instructions or registers | 2 | 3 | fails to compile | refused by name |
| `asm` operand of an x86 register class (lowering) | 1 | 1 | fails | unchanged |
| Call of a known function through another type traps (`function signature mismatch`) | 3 | 3 | passes | runs (fix 2) |
| the same, then a stack overflow (`921208-2.c`) | 1 | 1 | overflows its 64 KiB stack | runs |
| Indirect call through a pointer of another type (`pr67037.c`) | 1 | 1 | traps the same way | traps by design |
| Program defines a C library function (`div` in `20090711-1.c`): `duplicate symbol` | 1 | 1 | passes | links (fix 3) |
| `restrict` in the bundled headers under `-std=gnu89` | 2 | 2 | passes | compiles (fix 4) |
| `setjmp`/`longjmp`: `undefined symbol` | 2 | 2 | `#error` in wasi-libc's `<setjmp.h>` | `#error` likewise (fix 5) |
| `__builtin_setjmp`/`__builtin_longjmp` | 3 | 4 | refused | refused |
| `__builtin_return_address`, `__builtin_frame_address` above 0 | 3 | 3 | refused | refused |
| Nested function's address or a jump out of one (GCC identity) | 0 | 13 | no nested functions | refused |
| `__builtin_apply` (GCC identity) | 0 | 1 | unknown builtin | refused |
| Bit-field and other Clang-identity semantics (fail on x86 too) | 5 | 0 | fails | unchanged |
| `-finstrument-functions` not applied by the runner (fails on x86 too) | 1 | 1 | traps | unchanged |
| Stack overflow at 1 MiB (`pr23135.c`, 1.4 MB of by-value copies; passes at W1) | 1 | 1 | overflows | unchanged |
| Front-end errors Clang's front end also gives (decimal floating point among them) | 86 | 8 | same errors | unchanged |
| `20021127-1.c`: defines `llabs`, `duplicate symbol` (it expects GCC to fold `llabs`, and aborts on every x86 arm) | 1 | 1 | passes | links, aborts as on x86 |

W1 adds the four `*printf-chk-1.c` tests and `990208-1.c`, which fail the
same way on the x86 `--opt=bcc` arms, and refuses `pr84521.c` for "a
conversion" before its `__builtin_longjmp`.

The four GCC-identity tests the 2026-12-17 sweep saw reach the 20-second
deadline of the old script (`pr61375`, `pr61517`, `pr61673`, `pr61682`) are
not slow: each takes 0.84 to 0.92 s of CPU, the same as an empty `main`,
because every `wasm32-wasip1` compilation compiles the bundled C runtime
(about 160 KB of C, optimized) once per process in a dev build; their
3 to 8 s of wall time were the machine's load (15 to 30). See "Deadlines"
below for the stage that is superlinear.

## `gcc.dg` run tests

GCC identity, no runner flags, W0 (the x86 sweep's `dg-noflags` counting):

| | pass | frontend-error | wasm-unsupported | lowering-unsupported | link-error | wrong-result |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `main` | 1,687 | 194 | 131 | 18 | 46 | 41 |
| branch | 1,800 | 186 | 17 | 18 | 43 | 53 |

The x86 arms pass 1,988 (A0) and 1,990 (B0); Clang's `wasm32-wasip1`
build passes 1,566. No test that passed on `main` fails on the branch; the
wrong results rise from 41 to 53 because tests refused for their inline
assembly now run and fail as they do on the x86 arms (the object-size
tests) or as Clang's wasm32 code does. Of the tests Clang passes, 13 still
fail: the 16-byte atomics (2), `-fstack-protector*` (3),
`-fnon-call-exceptions` (1), `builtins-8.c` (`pow`), `sibcall-7.c`,
`<sys/types.h>` (1), `torture/pr100053.c` (`setjmp`, which Clang's
optimizer deletes before it would refuse it), `pr107385.c` (`asm goto` with
outputs, whose label stubs make the template non-empty), `pr91734.c`
(`optimize ("Ofast")`, refused), and `c11-complex-1.c`: a static
`_Complex long double` initialized by a binary128 complex division, which
lowering cannot fold (on x86 `long double` is the x87 format, which it
folds).

On `main`, by cause (each test once):

| Cause | Tests | Clang wasm32 passes | x86 arms pass |
| --- | ---: | ---: | ---: |
| Inline assembly refused (any template), Clang passes | 70 | 70 | 70 |
| Inline assembly refused (any template), Clang fails | 44 | 0 | 33 |
| Missing `<fenv.h>` | 68 | 9 | 68 |
| Missing `<sys/mman.h>` 12, `<sys/types.h>` 10, `<pthread.h>` 5, `<signal.h>` 2 | 29 | 1 | 22 |
| Other front-end errors (Clang's too: `_Float16`, `__bf16`, `_Float128x`, decimal types, GIMPLE tests, `issignaling`; one `restrict` header case) | 84 | 1 | 49 |
| Link errors of multi-file and `link_error` tests | 37 | 0 | 0 |
| `nexttoward*` missing from the bundled C library | 3 | 0 | 3 |
| `ifunc` (refused on WebAssembly) | 3 | 0 | 3 |
| `setjmp` (link error) | 2 | 0 | 2 |
| `posix_memalign` missing | 1 | 1 | 1 |
| Duplicate C library names (`strnlen`, `free`) | 2 | 2 | 2 |
| `-fstack-protector*` refused on WebAssembly | 6 | 3 | 6 |
| `-fnon-call-exceptions` refused on WebAssembly (GCC identity) | 5 | 1 | 5 |
| 16-byte atomics (`atomic-compare-exchange-5.c`, `atomic-op-5.c`, `atomic-store-6.c`) | 3 | 2 | 3 |
| Other refusals: nested functions, `__builtin_apply`, calling conventions, naked functions, `-fexceptions` cleanups, `setjmp`, `optimize` | 32 | 3 | 28 |
| `lp64` tests and object sizes at 32 bits (wrong results Clang's wasm32 code gives too) | 8 | 0 | 8 |
| Runtime `pow` accuracy (`builtins-8.c`) | 1 | 1 | 1 |
| Stack addresses across recursion (`sibcall-7.c`) | 1 | 1 | 1 |
| Other wrong results (fail on x86 too) | 31 | 0 | 0 |
| Total | 430 | 95 | 305 |

`builtins-8.c` is the runtime library: bcc's `pow` is `exp (y * log (x))`
with an integer-power path, `pow (1e10, 0.5)` is 4 ulp from `sqrt`, while
wasi-libc's (musl's) is correctly rounded in these cases. `sibcall-7.c`
compares the address of a local in a function called at two recursion
depths: bcc keeps the recursing function's scalars in WebAssembly locals,
so it has no shadow-stack frame and the two addresses are equal; Clang's
frames hold them in linear memory.

## Program fixtures

`tests/fixtures/programs/*.c` (192 programs), each through bcc W0 and W1
and wasi-sdk's Clang, comparing status and output
(`build/scratch.wasm/tools/fixtures.py`). Before the `<fenv.h>`,
object-size and `-mtail-call` changes 37 behaved as Clang's, 119 failed to
build under both (x86 intrinsics and `x87`, Windows and glibc specifics), 6
ran under bcc only (Clang lacks `__atomic_*` library calls or a
declaration), 16 built under Clang only and 14 differed; at the branch's
head 38 behave as Clang's and 15 build under Clang only
(`musttail_frame_argument.c` now ignores `musttail` and overflows its
stack as Clang's build does). Of these:

- **Invalid module** (fixed, fix 6): `gcc_dg_object_size_dynamic.c`,
  `local.set expected type i64, found call of type i32`.
- **Missing runtime functions** (16): the `long double` functions of
  `<math.h>` but `fabsl`, `fmodl`, `nanl` and `nextafterl` (`ceill`,
  `powl`, `sinl`, ...), most `float` functions (`acosf`, `coshf`, `erff`,
  ...), `erf`, `tgamma`, the inverse hyperbolic functions, `cabs` and
  `carg`, `__errno_location`, glibc's `__isoc99_sscanf`, and the headers
  `<wchar.h>`, `<pthread.h>`, `<sys/stat.h>`.
- **Differences that are not bcc's**: `bit_int_abi.c` sums `_BitInt`
  variadic arguments; bcc gives the right sum and Clang 23's wasm32 code a
  wrong one. The object-size fixtures pin GCC's answers, which bcc gives
  where Clang answers "unknown". `binary128_complex.c` differs in the NaN
  payload `__multc3`/`__divtc3` choose. `signaling_conversions.c`: Clang
  folds `long double a = (double) __builtin_nans ("")` and quiets it; bcc
  converts at run time with `__extenddftf2`, which, like compiler-rt's,
  keeps a signaling NaN signaling (so does Clang's own run-time conversion).
  `gcc_dg_stack_smash.c` depends on frame layout.

## Differential generators

`scripts/gcc_identity_differential.py` already has WebAssembly arms
(`--wasm`, W0 and W1 under Node, for the second round's shapes). With
`--shapes r2 --count 150 --seed 1 --arms I1,A0 --wasm`, 72 of the 150
programs ran on W0 and W1 under the Clang identity, and neither `main` nor
the branch had a finding in any arm. `scripts/tail_call_differential.py`
generates `musttail` pairs, which bcc refused on WebAssembly and Clang
ignores there without `-mtail-call`; a WebAssembly arm needs `-mtail-call`
in both compilers and is left for a follow-up.
`scripts/rounding_differential.py` tests `fesetround` and the exception
flags, which WebAssembly does not have (`FE_TONEAREST` is the only
direction), so it has no WebAssembly arm.

## Fixes

1. **Empty inline assembly** (`codegen/assembly.rs`). Programs use
   `asm ("" : "+r" (x))` and `asm volatile ("" ::: "memory")` as
   optimization barriers; the back end refused every `asm`. An empty
   template runs nothing: a tied output takes its input's value, an untied
   register output reads as zero, as a WebAssembly local nothing wrote
   does. A template with instructions (bcc assembles no WebAssembly text)
   and an operand constrained to an x86 register (Clang rejects those
   constraints there) stay refused by name. 71 torture and 70 `gcc.dg`
   tests.
2. **Calls of another type** (`codegen/adapted_calls.rs`). A call through
   a declaration without a prototype, or through a converted pointer to a
   known function, is lowered as `call_indirect` of `func_addr`, which
   traps on the signature. LLVM's `WebAssemblyFixFunctionBitcasts` calls
   such a function through a wrapper; bcc now does what the wrapper does:
   extra arguments are dropped, missing ones and a missing result are
   zero, a same-width bit cast converts, and any other difference traps.
   `20051012-1.c`, `920501-1.c`, `921202-1.c`, `921208-2.c`.
3. **Program definitions replace the runtime's** (`link.rs`). wasm-ld loads
   no archive member for a symbol an object defines; bcc reported
   `duplicate symbol`. `20090711-1.c` (`div`), `strlenopt-46.c`,
   `torture/pr59330.c`.
4. **`__restrict` in the bundled headers**. `restrict` is an identifier
   before C99, so `<stdio.h>` failed under `-std=gnu89`.
5. **`setjmp` refused by name**. The bundled `<setjmp.h>` is an error
   without `__wasm_exception_handling__`, as wasi-libc's is, and a program
   that declares `setjmp` itself is refused for the construct instead of
   for an undefined symbol.
6. **`size_t` of a dynamic object size** (`optimizer/object_size.rs`). The
   object-size pass declared `strlen` with an `i64` result on every target;
   on wasm32 the module was invalid. Found by the fixture comparison; no
   other target's output changes.
7. **Linear switch selection** (`codegen.rs`, `codegen/control.rs`); see
   "Deadlines".
8. **`<fenv.h>` and `posix_memalign`**, as wasi-libc (musl) has them: 10
   `gcc.dg` tests Clang passes.
9. **`-mtail-call`**; see the feature table.

The tests are in `src/backend/wasm/tests/clang_parity.rs` (each compiled,
validated by Node and run, unoptimized and optimized),
`tests/integration/compile_resources.rs` and
`tests/integration/error_limit_cli.rs`.

## Deadlines

Nothing in the four deadline tests is slow; they pay, like every
`wasm32-wasip1` compilation, for compiling the bundled runtime once per
process (0.85 s of CPU in a dev build). To look for superlinear stages,
inputs of the shapes the native back end's audits used were compiled for
`wasm32-unknown-unknown` (no runtime) at sizes N/4 and N, CPU time
(`build/scratch.wasm/tools/growth.py`, dev build of `main`):

| Shape | N | `--opt=none` ratio | `--opt=bcc` ratio |
| --- | ---: | ---: | ---: |
| `switch`, cases 3 apart | 16,384 | 11.4 | 10.0 |
| `case` labels on one statement | 16,384 | 13.1 | 3.4 |
| calls | 32,768 | 4.0 | 4.0 |
| functions in a table | 16,384 | 4.4 | 4.9 |
| initialized globals | 16,384 | 3.9 | 3.7 |
| `if`/`else` chain | 16,384 | 3.8 | 3.6 |
| loops | 8,192 | 3.7 | 3.8 |
| `goto`s | 4,096 | 3.9 | 4.6 |
| nested `if`s | 2,048 | 3.3 | 4.7 |
| address-taken locals | 8,192 | 4.1 | 3.9 |

The `switch` was quadratic three times: listing a switch's distinct edges
compared each case's with every earlier edge, selecting found each case's
edge by scanning them all, and a dense `br_table` looked up each value
among all the cases. All three now use a map or index directly;
`huge_switches_stay_linear_in_the_webassembly_back_end` checks the ratio
(below 8) for both shapes at both levels, and took 4 s.

## Features against Clang 23

Clang 23's default CPU for `wasm32` (`generic`) has `bulk-memory`,
`bulk-memory-opt`, `call-indirect-overlong`, `multivalue`,
`mutable-globals`, `nontrapping-fptoint`, `reference-types` and
`sign-ext`; bcc defines the same `__wasm_*__` macros (frozen from Clang),
uses mutable globals, sign extension, non-trapping conversions and bulk
memory, and needs none of the others.

| Feature | Clang 23 (`wasm32-wasip1`, default) | bcc before | bcc now |
| --- | --- | --- | --- |
| `setjmp`/`longjmp` | `<setjmp.h>` `#error` unless `-mllvm -wasm-enable-sjlj` (exception handling) | link error | `#error`; the EH proposal is not emitted (estimate below) |
| `alloca`, VLAs | yes | yes | yes |
| Computed `goto`, labels as values | yes | yes | yes |
| Call through a pointer of another type | `call_indirect` traps | traps | traps (a known callee is called directly, fix 2) |
| `musttail` | unknown attribute (ignored, warning) without `-mtail-call`; `return_call` with it | refused, `__has_attribute` 1 | as Clang: unknown without, `return_call`/`return_call_indirect` with `-mtail-call`, `__wasm_tail_call__` |
| `-mtail-call`, `-mno-tail-call` | accepted; other targets: "unsupported option" | unknown argument | as Clang |
| Sibling calls (`tail`) under `-mtail-call` | `return_call` at `-O2` | ordinary call | ordinary call (bcc's inliner also drops `musttail`, below) |
| `__builtin_return_address(0)`, `__builtin_frame_address(n>0)` | error ("Non-Emscripten WebAssembly hasn't implemented") | refused | refused |
| `__builtin_frame_address(0)` | yes | yes | yes |
| Nested functions | none (C extension of GCC) | calls work; address and non-local jumps refused | unchanged (trampolines need writable code) |
| Thread-local storage | yes (one thread) | yes | yes |
| Atomics | lock-free sizes inline, 16 bytes through compiler-rt | plain accesses; 16-byte RMW and odd-size compare-exchange refused | unchanged (2 `gcc.dg` tests) |
| `-pthread`, `-matomics`, shared memory | accepted (threads proposal) | `-pthread` misread as an input; `-matomics` unknown | unchanged; needs the threads proposal (estimate below) |
| SIMD128 (`-msimd128`, `<wasm_simd128.h>`) | off by default | unknown option | unknown option (estimate below) |
| `-mnontrapping-fptoint`, `-msign-ext`, `-mbulk-memory`, `-mmultivalue`, `-mreference-types`, `-mcpu=` | on by default; options accepted | unknown options; features used | unchanged: the defaults are what bcc emits; turning one off is unsupported |
| `target_features` custom section | in linked modules | none | none (estimate below) |
| `-fstack-protector*` | implemented | refused for wasm | unchanged (3 `gcc.dg` tests) |
| x86 intrinsic headers | rejected | rejected | rejected |

## Remaining, with estimates

- **libm accuracy and coverage** (`builtins-8.c`; 16 fixtures): port musl's
  `exp`, `exp2`, `log`, `log2`, `pow` with their tables and the `float`
  functions, about 1,500 lines of C; the `long double` (binary128)
  functions are musl's `ld128` set, about 3,000 lines more.
- **`setjmp`/`longjmp`** through the exception-handling proposal (`try_table`,
  `throw`, a tag per `jmp_buf`, as LLVM's `-wasm-enable-sjlj` lowers them):
  new instructions, an exceptions section and a lowering of returns-twice
  calls; about 1,200 lines. 4 torture and 4 `gcc.dg` tests.
- **SIMD128**: `v128` values, the `-msimd128` feature and macro, and
  `<wasm_simd128.h>` (about 300 intrinsics); 3,000 lines or more.
- **Threads** (`-pthread`, `-matomics`): shared memory, atomic
  instructions, a `wasm32-wasip1-threads` runtime with `pthread`s; 2,000
  lines or more. Meanwhile `-pthread` should be refused by name rather than
  read as an input file.
- **`target_features` section** listing the features bcc uses; about 60
  lines and every test that pins module bytes.
- **`-fstack-protector`** on WebAssembly (a canary in the shadow-stack
  frame, `__stack_chk_guard` and `__stack_chk_fail` in the runtime); about
  250 lines.
- **16-byte atomics** as plain pair accesses (`atomic-op-5.c`) and
  compare-exchange of any size (`atomic-compare-exchange-5.c`); about 120
  lines.
- **WASI headers** wasi-libc has: `<sys/types.h>`, `<sys/stat.h>`,
  `<wchar.h>`, `<signal.h>` and `<sys/mman.h>` (emulated); `nexttoward*`,
  `cabs`/`carg`; tens of lines each.
- **Optimizer**: bcc's inliner makes every `musttail` call it copies an
  ordinary one, also when it inlines at a `musttail` call site, where
  LLVM's keeps them (on every target: with `--opt=bcc` the `even`/`odd`
  pair of `clang_parity.rs` loses its tail calls). Fixing it changes x86
  output, so it was left out of this branch.
- **Constant folding of binary128 complex division** in a static
  initializer (`c11-complex-1.c`); `asm goto` whose template is empty
  (`pr107385.c`); `optimize ("Ofast")` (`pr91734.c`).
- **Runtime build per process**: 0.85 s of CPU in a dev build for every
  `wasm32-wasip1` compilation; caching the compiled runtime would remove
  it.
