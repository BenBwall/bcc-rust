//! The integration tests, one module per subject, in one test binary.
//!
//! Most of them drive the compiled `bcc-rust` binary and the pinned
//! toolchain. One binary links once instead of once per subject, and its
//! tests all run in parallel. Select a subject by its module name, as in
//! `cargo test --test integration diagnostics_golden`.
//!
//! `tests/allocation_count.rs` stays a target of its own: it installs a
//! counting global allocator and needs `--features benchmarking-internals`
//! for its measurements.

#[path = "../support/huge_pages.rs"]
mod huge_pages;
#[path = "../support/native.rs"]
mod native;
#[path = "../support/processor_time.rs"]
mod processor_time;

mod assembler_cli;
mod atomic_compound;
mod avx512;
mod bench_corpus;
mod binary128;
mod bit_int;
mod build_system_probes;
mod c_exceptions;
mod call_diagnostics;
mod calling_conventions;
mod case_labels;
mod cast_qual_matrix;
mod cli;
mod code_generation_cli;
mod compile_resources;
mod complex_integers;
mod constant_folding_matrix;
mod convention_codegen;
mod convention_landing;
mod convention_types;
mod conversion_matrix;
mod debug_info;
mod decimal_float;
mod declarator_shapes;
mod diagnostic_order;
mod diagnostic_parity;
mod diagnostic_pragmas;
mod diagnostics_golden;
mod driver_cli;
mod error_limit_cli;
mod error_limit_corpus;
mod excessive_alignment;
mod explorer;
mod extension_marks;
mod fenv_round;
mod file_scope_asm;
mod fortify_glibc;
mod freestanding_cli;
mod gcc_copy;
mod gcc_dg_regressions;
mod gcc_noreturn_order;
mod global_register_variables;
mod half_precision;
mod hardbool;
mod hosted_cli;
mod icx_cli;
mod identity_programs;
mod implicit_fallthrough;
mod inline_asm;
mod inline_asm_vectors;
mod instrument_functions;
mod language_cli;
mod late_builtins;
mod link_temporary_object;
mod llvm_build_cache;
mod local_statics;
mod math_builtins_cli;
mod mingw_target_macros;
mod ms_bitfields;
mod msvc;
mod native_jump_tables;
mod native_runner;
mod native_section_parity;
mod native_shared_libraries;
mod nested_functions;
mod optimization_cli;
mod optimizer_folds;
mod overloadable;
mod overloadable_abi;
mod pedantic_options_cli;
mod personality_cli;
mod pointer_diagnostics;
mod powi;
mod preprocessing_cli;
mod protection_options;
mod reachable_functions;
mod record_layout_sweep;
mod rounding_math;
mod runtime_names;
mod semantic_cli;
mod sibling_calls;
mod signaling_compares;
mod split_stack;
mod static_compound_literals;
mod static_function_designators;
mod static_relocations;
mod static_union_casts;
mod stdbit;
mod stdckdint;
mod survey_wrong_code;
mod target_attribute;
mod target_clones;
mod target_pragmas;
mod target_resource_headers;
mod target_selection;
mod target_versions;
mod thread_local_linkage_cli;
mod torture_regressions;
mod undefined_sanitizer;
mod unterminated_strings;
mod unwind_tables_cli;
mod variable_records;
mod vector_types;
mod vla_builtins;
mod warning_options_cli;
mod weak_pragmas;
mod windows_dll_flow;
mod windows_dll_interop;
mod x86_interrupt;
mod x86_intrinsics;
mod x86_processors;
mod zig_cc_cli;
