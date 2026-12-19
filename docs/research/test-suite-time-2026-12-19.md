Research date: 2026-12-19.

Where the time of `cargo test --all-targets` goes, in CI and on the shared
development machine, and what cut it without dropping a test or weakening
an assertion.

**Result.** Two changes do almost all of it: the test binaries keep
transparent huge pages out of their processes, and the `test` profile
builds at `opt-level = 1` (with an interpreter fix the optimized build
needed, and one memory test rewritten to measure in process). On the
development machine a whole run of the unit and integration tests took
770 s of processor time against 2,313 s, and 229 s of wall time against
676 s, for a build of every test target that takes about a fifth more
processor time. In CI the Linux test step took 13.8 to 18.1 minutes
against 32 to 41, and the whole Linux job 17.5 to 22.8 against 45 to 58.

## Method

- Commits: `main` at `b812986db` for the first measurements, and `main` at
  `dd31da7e6` (with #549) against this branch merged with it for the final
  before and after. #551 merged later; CI's run of the final head
  includes it.
- CI: the Linux and Windows test jobs of three runs of `main` on 18 and 19
  December (runs 50408916351, 50473452064 and 50477026029), split from the
  step timings and the timestamps of cargo's `Finished` line and of each
  test binary's `test result` line.
- Locally: an 8-processor, 16 GB machine shared with other agents, with
  builds under the shared build lock at `CARGO_BUILD_JOBS=2` (the CI value)
  and no debug information unless stated (the local wrapper's setting).
  Builds were timed with `--timings` and `/usr/bin/time -v`; summed resident
  memory of every `rustc`, `clang` and `ld.lld` process was sampled every
  2 s.
- Per test: each test of the unit and integration binaries run on its own
  (`--exact`, one thread) under `/usr/bin/time`, four at a time, recording
  the user and system time of the test process and every child it waited
  for. The machine was loaded throughout; processor time is what the load
  does not inflate.
- Attribution: one more per-test run with the compiler under test replaced
  by a script that runs it under `/usr/bin/time` and logs its processor
  time, and the same for `gcc`/`cc`/`clang` on the path. The script adds
  about 1.4 ms per compilation, which the per-test table below does not
  include.
- Whole runs: each test binary run as `cargo test` runs it, four test
  threads, under `/usr/bin/time`.

## Where CI's time went

Linux job, minutes (step durations; the test step split at cargo's
`Finished` line and the `test result` lines):

| Run (19 Dec unless noted) | Setup | Build tests | Unit tests | Integration tests | Test step | Allocation counts | Site IR check |
|---|---:|---:|---:|---:|---:|---:|---:|
| 50408916351 (18 Dec) | 0.8 | 9.7 | 5.6 | 17.1 | 32.4 | 6.1 (build 3.6) | 3.6 (build 3.5) |
| 50473452064 | 0.6 | 11.1 | 6.6 | 17.8 | 35.7 | 6.4 (build 4.0) | 4.1 (build 4.0) |
| 50477026029 | 0.5 | 11.3 | 7.5 | 22.3 | 41.4 | 7.5 (build 4.3) | 4.4 (build 4.3) |

Windows job (the same runs): build 13.0, 10.9 and 12.8 minutes; unit tests
8.0, 5.7 and 8.0; integration tests 7.2, 5.6 and 7.2; test step 28.3, 22.4
and 28.1.

Both test binaries keep four processors busy to their end: run whole on
this machine with four test threads, the integration binary used 3.7
processors on average. So
the step's time is about its processor time divided by four, and only less
processor time shortens it. The site check rebuilt in the dev profile the
compiler the test step had just built in the test profile, and the
allocation-count step rebuilds the library with its feature.

The CI runner's processors did about 2.5 times less work per second than
this machine's: its two binaries ran about 7,200 processor-seconds against
2,300 here.

## Where the processor time went

Baseline (`b812986db`, unoptimized, huge pages on), per-test processor
time: the unit tests 1,170 s over 3,470 tests, the integration tests
1,735 s over 1,364. A whole run, as `cargo test` runs it, took 704 s and
1,609 s.

Of the integration tests' time, 1,717 s was the compiler under test
(48,538 compilations), 11 s GCC (967 runs), and the rest the tests' own
processes, the reference Clang, linkers and the programs they ran. The
reference compilers cost little: recording their output as fixtures would
save almost nothing.

By module, integration tests (processor seconds per test summed; "after" is the final tree, which has #549's tests too):

| Module | Before | After | Tests before |
|---|---:|---:|---:|
| `compile_resources` | 174.6 | 45.4 | 26 |
| `x86_intrinsics` | 167.0 | 53.9 | 32 |
| `diagnostic_pragmas` | 117.8 | 18.8 | 37 |
| `bit_int` | 108.2 | 37.5 | 7 |
| `local_statics` | 100.9 | 49.4 | 47 |
| `half_precision` | 100.7 | 40.5 | 8 |
| `error_limit_corpus` | 88.7 | 14.8 | 2 |
| `identity_programs` | 81.4 | 22.7 | 36 |
| `personality_cli` | 75.4 | 24.7 | 258 |
| `record_layout_sweep` | 70.4 | 13.5 | 1 |
| `code_generation_cli` | 67.0 | 19.2 | 114 |
| `native_section_parity` | 41.9 | 20.3 | 1 |
| `stdbit` | 40.2 | 9.0 | 5 |
| `atomic_compound` | 39.8 | 8.1 | 5 |
| `extension_marks` | 35.8 | 13.0 | 3 |
| others | 424.9 | 116.5 | |
| **total** | **1734.7** | **507.3** | 1364 → 1370 |

By module, unit tests:

| Module | Before | After | Tests before |
|---|---:|---:|---:|
| `backend::wasm` | 277.7 | 45.0 | 66 |
| `translation_phases::semantic_analysis` | 175.9 | 9.6 | 749 |
| `backend::native` | 172.6 | 48.8 | 259 |
| `pipeline::tests` | 140.2 | 33.7 | 219 |
| `backend::difftest` | 116.7 | 10.8 | 19 |
| `lowering::tests` | 81.8 | 8.2 | 345 |
| `translation_phases::parsing` | 45.8 | 1.2 | 433 |
| `translation_phases::preprocessing` | 36.1 | 0.9 | 338 |
| `abi::tests` | 26.9 | 9.0 | 68 |
| `optimizer::tests` | 26.6 | 3.3 | 380 |
| `translation_phases::preprocessor_tokenizer` | 22.1 | 0.5 | 24 |
| `float_parsing::soft` | 14.8 | 0.7 | 5 |
| `decimal_float::tests` | 9.7 | 5.4 | 7 |
| `backend::interpreter` | 6.6 | 2.1 | 140 |
| `c_ir_study::tests` | 5.7 | 0.8 | 9 |
| others | 10.7 | 2.9 | |
| **total** | **1169.9** | **182.8** | 3470 → 3474 |

The 60 slowest tests, with what each spends its time on. "Without THP" is
the same unoptimized binary with huge pages off; "opt-level 1" the
optimized binary with huge pages on; "after" both, on the final tree. A
compilation count comes from the attribution run; unit tests compile in
process.

| # | Binary | Test | Before | No THP | Opt-level 1 | After | Compilations | In bcc | In GCC |
|---:|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | unit | `backend::wasm::execution::every_lowering_program_runs_under_wasi_with_its_status` | 114.2 | 73.1 | 51.2 | 19.7 | in process | – | – |
| 2 | integration | `diagnostic_pragmas::clang_extension_pragma_matrix` | 86.5 | 31.8 | 55.6 | 13.4 | 5568 | 44.8 | 0.0 |
| 3 | integration | `half_precision::conversion_matrix_matches_each_compiler` | 85.5 | 84.9 | 47.8 | 35.5 | 12 | 94.9 | 0.0 |
| 4 | unit | `backend::difftest::closing_queries_preserves_generated_programs` | 72.2 | 25.1 | 14.4 | 5.0 | in process | – | – |
| 5 | integration | `record_layout_sweep::records_of_variable_size_never_stop_the_compiler` | 70.4 | 33.4 | 63.8 | 13.5 | 2812 | 58.1 | 0.0 |
| 6 | integration | `bit_int::wide_bit_int_programs_match_clang_and_gcc` | 49.7 | 48.8 | 26.8 | 17.9 | 6 | 46.3 | 0.0 |
| 7 | integration | `error_limit_corpus::the_limit_only_cuts_the_unlimited_output` | 46.4 | 19.1 | 36.1 | 7.9 | 4446 | 33.3 | 0.0 |
| 8 | integration | `error_limit_corpus::mixed_units_are_cut_where_the_unlimited_output_is` | 42.3 | 17.5 | 31.5 | 6.9 | 3840 | 31.5 | 0.0 |
| 9 | integration | `native_section_parity::c_section_attribute_parity_table` | 41.9 | 30.6 | 61.8 | 20.3 | 2438 | 31.1 | 0.0 |
| 10 | integration | `bit_int::bit_int_programs_match_clang_and_gcc` | 35.0 | 31.6 | 20.5 | 13.7 | 12 | 38.7 | 0.0 |
| 11 | unit | `backend::difftest::optimizer_preserves_generated_programs` | 33.0 | 12.3 | 6.5 | 3.1 | in process | – | – |
| 12 | integration | `stdbit::stdbit_programs_match_clang_and_gcc` | 31.2 | 37.4 | 10.2 | 7.1 | 18 | 32.5 | 0.0 |
| 13 | integration | `x86_intrinsics::avx2_intrinsics_match_gcc_and_clang` | 29.7 | 37.6 | 11.5 | 11.8 | 14 | 35.0 | 0.9 |
| 14 | integration | `compile_resources::huge_functions_stay_linear_in_the_native_back_end` | 27.8 | 30.3 | 10.5 | 6.5 | 10 | 31.6 | 0.0 |
| 15 | integration | `extension_marks::extension_marks_silence_what_each_compiler_silences` | 26.7 | 15.0 | 16.6 | 7.0 | 2678 | 24.7 | 0.0 |
| 16 | unit | `backend::native::unwind_tables::programs_without_unwind_tables_keep_their_code` | 24.8 | 10.9 | 20.8 | 5.4 | in process | – | – |
| 17 | integration | `local_statics::aggregate_value_and_ignored_results_use_distinct_conditional_visitors` | 24.4 | 14.4 | 22.2 | 11.5 | 776 | 19.2 | 0.0 |
| 18 | integration | `compile_resources::always_inline_calls_stay_linear` | 23.2 | 24.9 | 9.1 | 5.6 | 8 | 27.1 | 0.0 |
| 19 | integration | `hardbool::invalid_patterns_trap_on_every_back_end` | 21.4 | 18.4 | 14.0 | 4.6 | 99 | 25.0 | 0.0 |
| 20 | integration | `x86_intrinsics::avx_vectors_link_with_gcc_and_clang` | 19.3 | 24.5 | 7.4 | 7.2 | 32 | 21.7 | 2.3 |
| 21 | unit | `backend::native::debug_info::c_programs_describe_themselves_without_changing_their_code` | 18.0 | 8.2 | 7.9 | 5.1 | in process | – | – |
| 22 | integration | `compile_resources::functions_with_a_switch_stay_linear` | 17.5 | 18.9 | 6.2 | 4.5 | 4 | 21.6 | 0.0 |
| 23 | unit | `translation_phases::semantic_analysis::builtin_names::builtin_names_match_the_recognition_snapshot` | 16.1 | 2.5 | 10.3 | 0.6 | in process | – | – |
| 24 | integration | `compile_resources::error_limit_stops_the_phases` | 16.0 | 18.3 | 7.2 | 4.7 | 24 | 19.6 | 0.0 |
| 25 | unit | `translation_phases::semantic_analysis::statements::emission_model_queries_stay_linear` | 15.6 | 9.9 | 7.1 | 2.6 | in process | – | – |
| 26 | unit | `pipeline::middle_end::vla::vla_native_arms_match_clang` | 15.4 | 6.9 | 14.9 | 6.8 | in process | – | – |
| 27 | integration | `diagnostic_pragmas::clang_c2y_pragma_matrices` | 15.1 | 5.5 | 10.5 | 2.4 | 852 | 7.2 | 0.0 |
| 28 | integration | `diagnostics_golden::diagnostics_match_golden_files` | 14.9 | 5.9 | 9.2 | 2.4 | 1271 | 9.7 | 0.0 |
| 29 | integration | `compile_resources::discarded_results_stay_linear` | 14.8 | 17.0 | 6.4 | 4.1 | 4 | 18.6 | 0.0 |
| 30 | integration | `diagnostics_golden::diagnostics_never_leak_internal_representations` | 14.8 | 5.9 | 9.2 | 2.4 | 1271 | 9.8 | 0.0 |
| 31 | unit | `translation_phases::preprocessor_tokenizer::random_sources_lex_to_their_end` | 14.5 | 0.6 | 6.3 | 0.3 | in process | – | – |
| 32 | integration | `compile_resources::conditional_operands_stay_linear` | 14.3 | 15.9 | 6.7 | 4.3 | 6 | 17.2 | 0.0 |
| 33 | unit | `float_parsing::soft::differential::conversions_match_the_c_library` | 14.3 | 1.0 | 10.9 | 0.4 | in process | – | – |
| 34 | unit | `backend::native::landing_pads::every_call_site_record_covers_one_call_alone` | 14.2 | 6.2 | 3.0 | 1.7 | in process | – | – |
| 35 | integration | `x86_intrinsics::avx_target_functions_link_with_gcc_and_clang` | 12.7 | 16.0 | 6.2 | 5.5 | 20 | 12.1 | 2.4 |
| 36 | integration | `atomic_compound::integer_objects_match_gcc_under_every_identity` | 12.2 | 9.2 | 4.4 | 2.1 | 22 | 12.4 | 0.1 |
| 37 | integration | `compile_resources::long_conditions_stay_linear` | 11.8 | 12.5 | 4.2 | 2.7 | 4 | 12.8 | 0.0 |
| 38 | integration | `atomic_compound::complex_objects_match_gcc_under_every_identity` | 11.6 | 8.7 | 4.3 | 2.1 | 24 | 11.6 | 0.1 |
| 39 | unit | `backend::native::end_to_end::every_value_spilled_passes_the_checker_under_both_conventions` | 11.6 | 4.4 | 3.2 | 1.0 | in process | – | – |
| 40 | unit | `abi::conformance::aggregate_varargs::aggregates_cross_variadic_boundaries` | 11.5 | 6.3 | 4.2 | 3.2 | in process | – | – |
| 41 | integration | `x86_intrinsics::bmi_and_lzcnt_intrinsics_match_gcc_and_clang` | 11.3 | 14.1 | 2.9 | 2.9 | 14 | 14.4 | 0.2 |
| 42 | unit | `translation_phases::semantic_analysis::pointers::pointer_defaults_match_clang_across_modes_and_targets` | 11.3 | 1.8 | 10.1 | 0.3 | in process | – | – |
| 43 | unit | `translation_phases::preprocessing::language_modes::lexical_and_operator_truncations_recover_in_every_revision` | 10.9 | 1.5 | 6.9 | 0.4 | in process | – | – |
| 44 | unit | `backend::native::unwind_tables::windows_programs_without_unwind_tables_keep_their_code` | 10.9 | 5.6 | 10.4 | 2.6 | in process | – | – |
| 45 | unit | `backend::native::unwind_tables::debug_information_keeps_the_frames_in_debug_frame` | 10.5 | 5.6 | 10.2 | 2.7 | in process | – | – |
| 46 | integration | `identity_programs::float_classes_match_the_claimed_compiler` | 10.1 | 9.9 | 6.4 | 3.0 | 16 | 11.2 | 0.0 |
| 47 | integration | `bench_corpus::every_program_passes_its_own_check_in_the_interpreter` | 10.1 | 9.6 | 2.0 | 1.7 | 34 | 9.8 | 0.0 |
| 48 | integration | `explorer::every_view_matches_the_command_line` | 10.0 | 3.7 | 6.0 | 1.4 | 374 | 5.3 | 0.0 |
| 49 | integration | `x86_intrinsics::named_instructions_match_gcc_and_clang` | 9.7 | 11.6 | 2.2 | 2.4 | 14 | 12.3 | 0.2 |
| 50 | unit | `decimal_float::every_routine_matches_libgcc_bit_for_bit` | 9.7 | 9.6 | 5.7 | 5.4 | in process | – | – |
| 51 | integration | `x86_intrinsics::processor_state_follows_the_instructions` | 9.3 | 14.0 | 2.4 | 2.7 | 20 | 13.6 | 0.0 |
| 52 | integration | `atomic_compound::half_objects_match_the_claimed_compiler` | 9.2 | 6.9 | 4.5 | 2.4 | 40 | 9.2 | 0.3 |
| 53 | integration | `extension_marks::the_matrix_records_the_installed_compilers` | 9.1 | 7.0 | 10.4 | 6.0 | 0 | 0.0 | 0.0 |
| 54 | integration | `bit_int::bit_int_programs_match_clang_on_wasm32` | 9.1 | 8.0 | 4.5 | 1.9 | 3 | 10.2 | 0.0 |
| 55 | unit | `backend::wasm::runtime::binary_prefixes_follow_the_language_standard` | 8.7 | 5.3 | 3.8 | 1.2 | in process | – | – |
| 56 | integration | `local_statics::aggregate_visitors_fold_only_constant_automatic_initializers` | 8.6 | 6.2 | 8.8 | 4.5 | 326 | 7.5 | 0.0 |
| 57 | unit | `backend::wasm::clang_parity::calls_of_another_type_reach_the_function` | 8.5 | 5.7 | 3.2 | 1.3 | in process | – | – |
| 58 | integration | `x86_intrinsics::sse2_intrinsics_match_gcc` | 8.4 | 13.6 | 2.5 | 2.8 | 12 | 12.2 | 0.1 |
| 59 | integration | `compile_resources::nested_blocks_stay_linear` | 8.4 | 9.3 | 2.9 | 2.5 | 4 | 10.2 | 0.0 |
| 60 | integration | `compile_resources::annotated_cases_stay_linear` | 8.3 | 8.9 | 4.0 | 2.6 | 2 | 9.8 | 0.0 |

What the slowest spend it on:

- `every_lowering_program_runs_under_wasi_with_its_status` compiles 41
  programs twice in process for WebAssembly and runs each under Node; the
  compilation is the cost.
- `conversion_matrix_matches_each_compiler` compiles a 1.1 MB generated
  program 12 times (two identities, the interpreter before and after
  optimization, LLVM at `-O0` and `-O2`, the native back end without and
  with bcc's optimizer). LLVM's `-O2` pipeline on it took 10 s of a 15 s
  compilation in the unoptimized build; bcc's own pipeline the rest.
- `bit_int_programs_match_clang_and_gcc` and the wide variant compile 0.9
  and 1.2 MB generated programs the same way.
- The matrices and sweeps (`clang_extension_pragma_matrix`,
  `records_of_variable_size_never_stop_the_compiler`, both error-limit
  corpus tests, `c_section_attribute_parity_table`,
  `extension_marks_silence_what_each_compiler_silences`, the golden
  diagnostics) run 1,000 to 5,600 small compilations each; their cost was
  each compilation's fixed cost, most of it huge pages (below).
- `compile_resources` (26 tests, 175 s) compiles inputs of 20,000 to
  100,000 functions, cases or nesting levels, each twice or four times, to
  bound growth ratios.

## The changes

### 1. No transparent huge pages in the test processes

bcc advises every arena region as transparent huge pages. The first write
to a region makes the kernel find and zero a 2 MiB page (and with the
`defrag` setting `madvise`, which Ubuntu and this machine use, compact
memory for it when none is free). A compilation of an empty unit took
about 15 ms of processor time against 4 ms for `--version`, 10 ms of it in
the kernel; with the process's huge pages off (`PR_SET_THP_DISABLE`), a
small unit took 5 ms against 11.5 ms. System calls were not the cost
(`strace -c` counted under 1 ms).

`tests/support/huge_pages.rs` sets the switch from an `.init_array` entry
before any test starts. Children inherit it and keep it across `execve`, so
it covers the unit tests' in-process compilations and every compiler,
reference compiler and program the tests run. `madvise` still accepts the
advice, so bcc commits whole huge pages as before: the compiler takes the
same paths and no test checks the backing. `compile_resources` already ran
its compilations this way.

Saving (whole runs, unoptimized): unit tests 704 → 510 s of processor time
(−28%), 239 → 138 s of wall time; integration tests 1,609 → 1,243 s
(−23%), with the same results. Kernel time fell from 260 to 90 s and from
619 to 288 s.

Coverage: no test or assertion changed; every test gave the same result
with and without the switch (the four known host failures below, nothing
else).

The cost is real outside the tests: every compilation of a small file pays
about 6 ms for huge pages it does not need. Advising a region only once it
has grown past a few huge pages would save that for every user; that is a
compiler change with its own measurements to make, left for later.

### 2. Optimized tests: `opt-level = 1`

The tests run the compiler tens of thousands of times, so its speed sets
the suite's. The `test` profile now builds at `opt-level = 1`; assertions
and overflow checks stay on (they do not depend on the optimization
level).

Run side, whole runs, huge pages off: unit tests 510 → 188 s of processor
time and 138 → 54 s of wall time; integration tests 1,243 → 582 s and 412 →
175 s.

Build side, every test target at two jobs, no debug information: 446 s of
processor time and 3:57 of wall time unoptimized, 541 s and 4:42 at
`opt-level = 1`; the largest process 4.5 and 5.0 GB, all processes together
8.2 and 8.6 GB at their peak. The unit-test binary took 162 s against 228 s,
the integration binary 82 s against 79 s, the compiler 70 s against 49 s
(fat LTO's code generation has less to do).

The optimized build failed four tests at first:

- Three interpreter tests (`a_rounded_library_call_in_a_cleanup_scope_unwinds_on_every_arm`,
  `every_arm_runs_in_the_constant_mode`,
  `every_arm_keeps_the_programs_environment`): `rint(2.5)` under
  `FE_UPWARD` gave 2. The interpreter calls the host's C library between
  two `asm!` blocks that load the program's rounding mode and restore the
  host's; LLVM takes `rint` to read no memory in the default environment
  and moved the call out from between them. This is a bug of every
  optimized build, the release build included. The call is now tied to
  the blocks by its data (`on_program` in `floating_environment/hardware.rs`):
  the first block receives the address of the closure holding the call's
  inputs and the second the address of its result, and a block without
  `nomem` may read and write whatever its operands point to, so the call
  must read its inputs after the first and write its result before the
  second. That hides only data, so each interpreter call site (the libm
  wrappers and `strtof`, `strtod`, `strtold`) calls the host through a
  function pointer the closure holds, which the optimizer can neither
  identify nor evaluate. The three tests pass. (The first version relied
  on `std::hint::black_box`, an optimization hint with no guarantee;
  review showed that with it replaced by the identity the bug came back.)
- `compile_resources::the_parser_stack_is_returned_before_analysis`
  compared the compiler's peak with and without a function nested 2^15
  levels deep, and needed the function to add at most three quarters of
  its own cost. An optimized parser's frames are about a fifth of a debug
  build's (the stack of 2^15 levels measured 55 MiB unoptimized and 12 MiB
  optimized, against 72 MiB of the function's syntax and analysis in
  either), so the function added 72 of its 79 MiB with the stack returned:
  the test could not tell the stack from the syntax.
  It is replaced by `pipeline::tests::memory::the_parser_stack_is_returned_before_analysis`,
  which reads the worker stack's resident bytes after the pipeline's parse
  and after the parser alone (which returns nothing), as a ratio of the
  same recursion in any build.

Debug information: CI built full debug information (the dev profile's
default; the local wrapper builds none). Its link of the unit-test binary
needed rustc's 3.1 GB and ld.lld's 6.2 GB at once and could not finish
under this machine's 9 GB build limit even at one job. The profile now asks
for line tables only, which keep backtraces readable: the optimized build
with line tables at two jobs took 4:57 and 565 s of processor time, peaking
at 8.6 GB summed, 6.1 GB for its largest process.

### 3. CI

- The site's LLVM IR check built the compiler again in the dev profile
  after the tests had built it: 3.5 to 4.3 minutes of each Linux job. It
  now runs right after the test step on the compiler that step left at
  `target/<host>/debug/bcc-rust`, before the allocation counts put their
  own build there. (Building it with `--profile test` was no saving: `cargo
  test` unifies the dev-dependencies' features, so a plain build is another
  compiler.) `generate.sh --check` still compares its output with the
  committed IR, so it checks the optimized compiler's IR too.
- The hang deadline is about twice the slowest new step: 37 minutes, with
  every process still alive at 32 listed oldest first (the old listing
  kept the 30 newest, which could leave out an old hung process).

### Results

CI, this branch's runs (50519048105 and 50532330600, then 50551271777, after review on the final head), minutes:

| Job | Build tests | Unit tests | Integration tests | Test step | Allocation counts | Site IR check | Job |
|---|---:|---:|---:|---:|---:|---:|---:|
| Linux, before (three runs above) | 9.7-11.3 | 5.6-7.5 | 17.1-22.3 | 32.4-41.4 | 6.1-7.5 | 3.6-4.4 | 45-58 |
| Linux, after | 6.6 / 8.0 / 6.5 | 1.4 / 2.1 / 1.5 | 5.7 / 7.8 / 5.8 | 13.8 / 18.1 / 13.9 | 2.7 / 3.6 / 2.8 | 0.0 / 0.0 / 0.0 | 17.6 / 22.8 / 17.5 |
| Windows, before | 10.9-13.0 | 5.7-8.0 | 5.6-7.2 | 22.4-28.3 | | | |
| Windows, after | 11.4 / 8.2 / 10.0 | 4.8 / 2.9 / 4.6 | 5.1 / 3.4 / 4.8 | 21.4 / 14.5 / 19.4 | | | 23.9 / 16.5 / 22.3 |

The third run is the measurement after merging `main` with #549, #550
and #551, whose tests it includes; its Windows job failed one new unit
test (`strtod` rounds to nearest in every mode on Windows; fixed, see the
coverage proof), so its Windows figures count one failing test.

Windows gains least: it has no transparent huge pages to keep out, and
most of the tests that compile the most run only on Linux; its build is
about as long as before.

This machine, whole runs of the unit and integration binaries (processor
seconds, wall seconds):

| Tree | Unit tests | Integration tests | Together |
|---|---:|---:|---:|
| `b812986db`, quiet machine | 704, 239 | 1,609, 437 | 2,313, 676 |
| the same, huge pages off | 510, 138 | 1,243, 412 | 1,753, 550 |
| this branch before merging #549 | 188, 54 | 582, 175 | 770, 229 |
| `dd31da7e6` (with #549), loaded machine, two runs | 790-922, 278-436 | 1,767-1,909, 494-684 | 2,557-2,831 |
| this branch on `dd31da7e6`, between them | 190, 55 | 776, 232 | 966, 287 |

Per test, summed: unit tests 1,170 → 183 s, integration tests 1,735 →
507 s (the after column includes #549's tests). Building every test target
locally (no debug information, two jobs): 3:57 and 446 s of processor time
before, 4:42 and 541 s after; a full `cargo test --all-targets` with the
build took 8:38 on the loaded machine.

## Coverage proof

Test names: one test moved. `compile_resources::tests::the_parser_stack_is_returned_before_analysis`
(integration) became `pipeline::tests::memory::the_parser_stack_is_returned_before_analysis`
(unit), for the reason above. After review two tests were added,
`floating_environment::tests::library_calls_run_in_the_programs_mode` and
`compile_resources::tests::arena_regions_are_eligible_for_huge_pages`, and
`personalities_read_their_own_compilers_limit` gained an assertion. No test
was removed, renamed or ignored, and no assertion was weakened.

| Change | Test | Demonstration |
|---|---|---|
| Huge pages off | all | Every test passed or failed alike with and without the switch, per test and in whole runs. |
| Rounding-mode barrier | the three interpreter tests above | At `opt-level = 1` without the fix they fail (`rint 2` against `rint 3`, `0x1p+1` against `0x1.8p+1`); with it they pass. |
| Rounding-mode barrier | `floating_environment::tests::library_calls_run_in_the_programs_mode` (new) | Calls `rint`, `nearbyint` and `lrint` directly on a captured 2.5 in the upward mode, and on glibc `strtod` on "0.3" (Windows' C libraries round `strtod` to nearest in any mode). Mutation: both blocks given a dummy operand instead of the closure and the result. The test fails (`rint(2.5)` upward gave 2); without the mutation it passes. |
| Exit status | `personalities_read_their_own_compilers_limit` | Mutation (the review's): a compiler that closes its input, prints the expected diagnostic for `--gcc-mode -ferror-limit=2` and kills itself. The test, which accepted it before, fails (`None` against `Some(1)`). |
| Huge pages in one test | `compile_resources::tests::arena_regions_are_eligible_for_huge_pages` (new) | Holds the compiler mid-read with huge pages allowed and checks its source region in `/proc/<pid>/smaps`: advised (`hg`) and eligible, and not eligible when refused (the control). Mutation: `advise_huge_pages` returning false. The test fails in 2.4 s (`advised: false, eligible: false`). On this host the kernel backed none of the region with huge pages in these short runs, which the test reports without asserting. |
| Stack test moved | `the_parser_stack_is_returned_before_analysis` | Mutation: the pipeline's `release_unused()` call removed. The test fails at `opt-level = 1` (41,443,328 bytes resident after the pipeline's parse against 41,439,232 after the parser alone) and at `opt-level = 0` (111,190,016 against 111,185,920); without the mutation it passes. |
| `opt-level = 1` | the complexity tests | Mutation: `Context::error_count` recounting every queued diagnostic each time, the quadratic count `many_warnings_stay_linear` was written for (20 times as long in a debug build, bound six). At `opt-level = 1` it took 25 times as long (7.07 s against 0.28 s, and 6.91 s against 0.27 s) and failed. |

The complexity tests were calibrated in unoptimized builds. Optimization
speeds a quadratic loop and the linear work around it alike, and the fixed
cost of each compilation fell more than either, so a regression's ratio
does not shrink: the one measured grew from 20 to 25 times. The other
complexity tests were not each shown failing again at `opt-level = 1`;
that remains a risk for any whose regression only just exceeded its bound.

Runs of the final tree: `cargo test --all-targets --no-fail-fast` three
times on this branch (before merging #549, after merging it, and again),
each with only the four known host failures below, and a fourth after
merging #551, which hit the flake described below (fixed); CI's Linux
and Windows jobs passed. `compile_resources` (the resource tests) ran ten times in a
row with four test threads at a load average of 10 to 12: 25 of 25 passed
each time, in 11.3 to 12.9 s (45 to 48 s of processor time) per run.

### A flake the faster tests uncovered

`error_limit_cli::tests::personalities_read_their_own_compilers_limit`
failed once in the full run after merging #551, with `Broken pipe` from
writing the compiler's input. Under `--gcc-mode`, `-ferror-limit=2` is an
unrecognized option, which the GCC personality reports before it reads its
input, so when it exited before the test wrote, the write failed. Running
the error-limit tests 30 times with 32 threads failed 1 time on `main`'s
unoptimized build and 4 times on this branch's: the race is old, and faster
tests made it likelier. The write now accepts a closed pipe, and the
assertions on what the compiler said decide as before; 30 runs with 32
threads passed. Review found that accepting a closed pipe also let a
compiler that died of a signal pass, so each invocation must now exit with
status 1, as the real compiler does in all four.

## What was not changed, and why

- Recording reference-compiler output: GCC took 11 s of 1,735 s, and the
  reference Clang's share was of the same order; nothing to gain.
- Smaller inputs for the growth-ratio tests: optimization and huge pages
  already cut `compile_resources` from 175 s to 45 s, and each
  shrunk test would need its regression rebuilt and shown failing again.
- `--lto-partitions` for the test binaries' fat-LTO links, which are their
  build's critical path: the setting would reach the release build too
  (target rustflags cannot depend on the profile).
- The allocation-count step's rebuild with `benchmarking-internals`: its
  library differs by the feature, so it cannot reuse the test step's.
- Per-compilation huge pages in the compiler itself (above).

## Remaining known failures

Four tests fail on this machine before and after, for its host toolchains:
`coff_direct_objects_link_with_both_bundled_windows_linkers`,
`default_windows_native_fallback_reports_shared_failures_plainly`,
`every_target_definition_equals_live_clang_minus_documented_exclusions` and
`every_mode_and_target_claims_the_gnu_and_clang_identity_clang_claims`.
