//! The attribute spellings bundled Clang (LLVM 23.1.1) recognizes in C on
//! each target bcc supports: the GNU `__attribute__` spelling, the
//! `[[gnu::...]]` and `[[clang::...]]` scoped spellings and the
//! `__declspec` spelling. Clang gives most of its own attributes a
//! `clang::` scope and GCC's attributes a `gnu::` scope, so
//! `[[clang::weak]]` is unknown while `[[gnu::weak]]` is `weak`. Some names
//! exist only for one target family. The table answers `__has_attribute`
//! and `__has_c_attribute` for scoped names, and decides which spellings the
//! catalog treats as known.
//!
//! `scripts/clang_attribute_spellings.py` generates the table from the
//! pinned Clang itself: every name of Clang's `AttributeSpellingList.inc`
//! is queried with `__has_attribute`, `__has_c_attribute(gnu::...)`,
//! `__has_c_attribute(clang::...)` and `__has_declspec_attribute` under
//! `-std=c23 -fdeclspec` for each target bcc supports, and for other targets
//! whose attributes Clang parses everywhere, and CI checks it.
//! Unscoped C23 standard attributes are not listed; `catalog::standard`
//! owns them.
//! Clang extension: Clang Attributes Reference.
//! <https://clang.llvm.org/docs/AttributeReference.html>
//! Clang extension: Clang Language Extensions, "`__has_attribute`".
//! <https://clang.llvm.org/docs/LanguageExtensions.html#has-attribute>
//! C23: §6.7.13.2p1-3, pp. 142-143; PDF pp. 155-156 (vendor prefixes are
//! implementation-defined).

use crate::target::Target;

/// The spellings of `name` that Clang recognizes for `target`, or `None`
/// when Clang knows no attribute of that name there.
pub(in crate::translation_phases::semantic_analysis) fn clang(
    name: &str,
    target: Target,
) -> Option<Spellings> {
    let index = CLANG
        .binary_search_by(|(entry, _)| (*entry).cmp(name))
        .ok()?;
    let spellings = Spellings(CLANG[index].1);
    let windows = matches!(target, Target::WindowsGnu | Target::WindowsMsvc);
    let available = if spellings.contains(Spellings::OTHER_TARGETS_ONLY) {
        false
    } else if spellings.contains(Spellings::WINDOWS_ONLY) {
        windows
    } else if spellings.contains(Spellings::GLIBC_ONLY) {
        target == Target::LinuxGnu
    } else if spellings.contains(Spellings::WASM_ONLY) {
        target.is_wasm()
    } else if spellings.contains(Spellings::X86_ONLY) {
        !target.is_wasm()
    } else {
        true
    };
    available.then_some(spellings)
}

/// The spellings of `name` that Clang recognizes for some target, or
/// `None` when Clang knows no attribute of that name.
pub(in crate::translation_phases::semantic_analysis) fn clang_anywhere(
    name: &str,
) -> Option<Spellings> {
    let index = CLANG
        .binary_search_by(|(entry, _)| (*entry).cmp(name))
        .ok()?;
    Some(Spellings(CLANG[index].1))
}

/// Whether Clang knows `name` for any target bcc supports. A GCC
/// attribute Clang knows only elsewhere (`target_version`) is not listed:
/// it keeps GCC's spellings under GCC's identity and is unknown under
/// Clang's (`catalog::rule`).
pub(in crate::translation_phases::semantic_analysis) fn listed(name: &str) -> bool {
    clang_anywhere(name).is_some_and(|spellings| !spellings.contains(Spellings::OTHER_TARGETS_ONLY))
}

/// A set of attribute spellings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::translation_phases::semantic_analysis) struct Spellings(u16);

impl Spellings {
    /// `[[clang::name]]`: Clang's own attributes that allow a C spelling.
    pub(in crate::translation_phases::semantic_analysis) const CLANG_SCOPE: Self =
        Self(CLANG_SCOPE);
    /// `__declspec(name)` (Microsoft extensions).
    pub(in crate::translation_phases::semantic_analysis) const DECLSPEC: Self = Self(DECLSPEC);
    const GLIBC_ONLY: Self = Self(GLIBC_ONLY);
    /// `__attribute__((name))`, which `__has_attribute` reports.
    pub(in crate::translation_phases::semantic_analysis) const GNU: Self = Self(GNU);
    /// `[[gnu::name]]`: GCC's attributes.
    pub(in crate::translation_phases::semantic_analysis) const GNU_SCOPE: Self = Self(GNU_SCOPE);
    const OTHER_TARGETS_ONLY: Self = Self(OTHER_TARGETS_ONLY);
    const WASM_ONLY: Self = Self(WASM_ONLY);
    const WINDOWS_ONLY: Self = Self(WINDOWS_ONLY);
    const X86_ONLY: Self = Self(X86_ONLY);

    pub(in crate::translation_phases::semantic_analysis) const fn contains(
        self,
        other: Self,
    ) -> bool {
        self.0 & other.0 == other.0
    }
}

const GNU: u16 = 1;
const GNU_SCOPE: u16 = 1 << 1;
const CLANG_SCOPE: u16 = 1 << 2;
const DECLSPEC: u16 = 1 << 3;
/// Known only for the Windows targets (`dllimport`, `dllexport`, `guard`).
const WINDOWS_ONLY: u16 = 1 << 4;
/// Known only for glibc's Linux target (`ifunc`).
const GLIBC_ONLY: u16 = 1 << 5;
/// Known only for the WebAssembly targets (`import_module`, `export_name`).
const WASM_ONLY: u16 = 1 << 6;
/// Known only for the x86-64 targets (`interrupt`, `nocf_check`).
const X86_ONLY: u16 = 1 << 7;
/// Known only for targets bcc does not support (`target_version`), which
/// Clang still reports out of place on bcc's.
const OTHER_TARGETS_ONLY: u16 = 1 << 8;

/// Clang's attribute names in byte order, with their spellings.
const CLANG: &[(&str, u16)] = &[
    // clang-spellings:start
    // 404 names, sha256 of the sorted names:
    // a05cb0aa0f01d596198c4674763f46a3adcf3554eb9a02f554a0dc3d6f9d58ba
    ("NSObject", GNU | CLANG_SCOPE),
    ("aarch64_sve_pcs", GNU | CLANG_SCOPE),
    ("aarch64_vector_pcs", GNU | CLANG_SCOPE),
    ("abi_tag", GNU),
    ("acquire_capability", GNU),
    ("acquire_handle", GNU | CLANG_SCOPE),
    ("acquire_shared_capability", GNU),
    ("acquired_after", GNU),
    ("acquired_before", GNU),
    ("address_space", GNU | CLANG_SCOPE),
    ("alias", GNU | GNU_SCOPE),
    ("align", DECLSPEC),
    ("align_value", GNU),
    ("aligned", GNU | GNU_SCOPE),
    ("alloc_align", GNU | GNU_SCOPE),
    ("alloc_size", GNU | GNU_SCOPE),
    ("allocate", DECLSPEC),
    ("allocating", GNU | CLANG_SCOPE),
    ("allocator", DECLSPEC),
    ("always_destroy", GNU),
    ("always_inline", GNU | GNU_SCOPE | CLANG_SCOPE),
    ("amdgpu_flat_work_group_size", GNU),
    ("amdgpu_kernel", GNU | CLANG_SCOPE),
    ("amdgpu_max_num_work_groups", GNU),
    ("amdgpu_num_sgpr", GNU),
    ("amdgpu_num_vgpr", GNU),
    ("amdgpu_waves_per_eu", GNU),
    ("analyzer_noreturn", GNU),
    ("annotate", GNU | CLANG_SCOPE),
    ("annotate_type", CLANG_SCOPE),
    ("argument_with_type_tag", GNU | CLANG_SCOPE),
    ("arm_sve_vector_bits", GNU),
    ("artificial", GNU | GNU_SCOPE),
    ("assert_capability", GNU),
    ("assert_exclusive_lock", GNU),
    ("assert_shared_capability", GNU),
    ("assert_shared_lock", GNU),
    ("assume", GNU | CLANG_SCOPE),
    ("assume_aligned", GNU | GNU_SCOPE),
    ("atomic", GNU | CLANG_SCOPE),
    ("availability", GNU | CLANG_SCOPE),
    ("available_only_in_default_eval_method", GNU | CLANG_SCOPE),
    ("blocking", GNU | CLANG_SCOPE),
    ("blocks", GNU | CLANG_SCOPE),
    ("bounded", GNU),
    ("bpf_fastcall", GNU | CLANG_SCOPE | OTHER_TARGETS_ONLY),
    ("btf_decl_tag", GNU | CLANG_SCOPE),
    ("btf_type_tag", GNU | CLANG_SCOPE),
    ("builtin_alias", CLANG_SCOPE),
    ("callable_when", GNU),
    ("callback", GNU | CLANG_SCOPE),
    ("called_once", GNU | CLANG_SCOPE),
    ("capability", GNU),
    ("carries_dependency", GNU),
    ("cdecl", GNU | GNU_SCOPE),
    ("cf_audited_transfer", GNU | CLANG_SCOPE),
    ("cf_consumed", GNU | CLANG_SCOPE),
    ("cf_returns_not_retained", GNU | CLANG_SCOPE),
    ("cf_returns_retained", GNU | CLANG_SCOPE),
    ("cf_unknown_transfer", GNU | CLANG_SCOPE),
    ("cfi_canonical_jump_table", GNU | CLANG_SCOPE),
    ("cfi_salt", GNU | CLANG_SCOPE),
    ("cfi_unchecked_callee", GNU | CLANG_SCOPE),
    ("clang_builtin_alias", GNU),
    ("cleanup", GNU | GNU_SCOPE),
    ("clspv_libclc_builtin", GNU | CLANG_SCOPE),
    ("cluster_dims", GNU),
    ("cmse_nonsecure_call", GNU | OTHER_TARGETS_ONLY),
    ("cmse_nonsecure_entry", GNU | OTHER_TARGETS_ONLY),
    ("code_align", GNU | CLANG_SCOPE),
    ("code_seg", DECLSPEC),
    ("cold", GNU | GNU_SCOPE),
    ("common", GNU | GNU_SCOPE),
    ("const", GNU | GNU_SCOPE),
    ("constant", GNU),
    ("constructor", GNU | GNU_SCOPE),
    ("consumable", GNU),
    ("consumable_auto_cast_state", GNU),
    ("consumable_set_state_on_read", GNU),
    ("convergent", GNU | CLANG_SCOPE),
    ("coro_await_elidable", GNU | CLANG_SCOPE),
    ("coro_await_elidable_argument", GNU | CLANG_SCOPE),
    ("coro_disable_lifetimebound", GNU | CLANG_SCOPE),
    ("coro_lifetimebound", GNU | CLANG_SCOPE),
    ("coro_only_destroy_when_complete", GNU | CLANG_SCOPE),
    ("coro_return_type", GNU | CLANG_SCOPE),
    ("coro_wrapper", GNU | CLANG_SCOPE),
    ("counted_by", GNU | CLANG_SCOPE),
    ("counted_by_or_null", GNU | CLANG_SCOPE),
    ("cpu_dispatch", GNU | CLANG_SCOPE | DECLSPEC),
    ("cpu_specific", GNU | CLANG_SCOPE | DECLSPEC),
    ("cudart_builtin", GNU),
    ("deprecated", GNU | GNU_SCOPE | DECLSPEC),
    ("destructor", GNU | GNU_SCOPE),
    ("device", GNU),
    ("device_builtin", GNU),
    ("device_builtin_surface_type", GNU),
    ("device_builtin_texture_type", GNU),
    ("device_kernel", GNU | CLANG_SCOPE),
    ("diagnose_as_builtin", GNU | CLANG_SCOPE),
    ("diagnose_if", GNU),
    ("disable_sanitizer_instrumentation", GNU | CLANG_SCOPE),
    ("disable_tail_calls", GNU | CLANG_SCOPE),
    ("dllexport", GNU | GNU_SCOPE | DECLSPEC | WINDOWS_ONLY),
    ("dllimport", GNU | GNU_SCOPE | DECLSPEC | WINDOWS_ONLY),
    ("empty_bases", DECLSPEC),
    ("enable_if", GNU),
    ("enforce_read_only_placement", GNU | CLANG_SCOPE),
    ("enforce_tcb", GNU | CLANG_SCOPE),
    ("enforce_tcb_leaf", GNU | CLANG_SCOPE),
    ("enum_extensibility", GNU | CLANG_SCOPE),
    ("error", GNU | GNU_SCOPE),
    ("exclude_from_explicit_instantiation", GNU | CLANG_SCOPE),
    ("exclusive_lock_function", GNU),
    ("exclusive_locks_required", GNU),
    ("exclusive_trylock_function", GNU),
    ("export_name", GNU | CLANG_SCOPE | WASM_ONLY),
    ("ext_vector_type", GNU | CLANG_SCOPE),
    ("external_source_symbol", GNU | CLANG_SCOPE),
    ("fallthrough", GNU | GNU_SCOPE),
    ("far", GNU | GNU_SCOPE | OTHER_TARGETS_ONLY),
    ("fastcall", GNU | GNU_SCOPE),
    ("flag_enum", GNU | CLANG_SCOPE),
    ("flatten", GNU | GNU_SCOPE),
    ("force_align_arg_pointer", GNU | GNU_SCOPE | X86_ONLY),
    ("format", GNU | GNU_SCOPE),
    ("format_arg", GNU | GNU_SCOPE),
    ("format_matches", GNU | GNU_SCOPE),
    ("function_return", GNU | GNU_SCOPE | X86_ONLY),
    ("gcc_struct", GNU | GNU_SCOPE),
    ("global", GNU),
    ("gnu_inline", GNU | GNU_SCOPE),
    ("grid_constant", GNU),
    ("guard", GNU | CLANG_SCOPE | DECLSPEC | WINDOWS_ONLY),
    ("guarded_by", GNU),
    ("guarded_var", GNU),
    ("host", GNU),
    ("hot", GNU | GNU_SCOPE),
    ("ibaction", GNU | CLANG_SCOPE),
    ("iboutlet", GNU | CLANG_SCOPE),
    ("iboutletcollection", GNU | CLANG_SCOPE),
    ("ifunc", GNU | GNU_SCOPE | GLIBC_ONLY),
    ("import_module", GNU | CLANG_SCOPE | WASM_ONLY),
    ("import_name", GNU | CLANG_SCOPE | WASM_ONLY),
    ("init_priority", GNU),
    ("intel_ocl_bicc", GNU),
    ("intel_reqd_sub_group_size", GNU),
    ("internal_linkage", GNU | CLANG_SCOPE),
    ("interrupt", GNU | GNU_SCOPE | X86_ONLY),
    ("interrupt_save_fp", GNU | OTHER_TARGETS_ONLY),
    ("launch_bounds", GNU),
    ("layout_version", DECLSPEC),
    ("leaf", GNU | GNU_SCOPE),
    ("lifetime_capture_by", GNU | CLANG_SCOPE),
    ("lifetime_capture_by_global", GNU | CLANG_SCOPE),
    ("lifetime_capture_by_this", GNU | CLANG_SCOPE),
    ("lifetime_capture_by_unknown", GNU | CLANG_SCOPE),
    ("lifetimebound", GNU | CLANG_SCOPE),
    ("likely", CLANG_SCOPE),
    ("loader_uninitialized", GNU | CLANG_SCOPE),
    ("lock_returned", GNU),
    ("lockable", GNU),
    ("locks_excluded", GNU),
    ("long_call", GNU | GNU_SCOPE | OTHER_TARGETS_ONLY),
    ("lto_visibility_public", GNU | CLANG_SCOPE),
    ("m68k_rtd", GNU | CLANG_SCOPE),
    ("malloc", GNU | GNU_SCOPE),
    ("malloc_span", GNU | CLANG_SCOPE),
    ("managed", GNU),
    ("matrix_type", GNU | CLANG_SCOPE),
    ("may_alias", GNU | GNU_SCOPE),
    ("maybe_undef", GNU | CLANG_SCOPE),
    ("mig_server_routine", GNU | CLANG_SCOPE),
    ("min_vector_width", GNU | CLANG_SCOPE),
    ("minsize", GNU | CLANG_SCOPE),
    ("mode", GNU | GNU_SCOPE),
    ("model", GNU | GNU_SCOPE | X86_ONLY),
    ("modular_format", GNU | CLANG_SCOPE),
    ("ms_abi", GNU | GNU_SCOPE),
    ("ms_struct", GNU | GNU_SCOPE),
    ("musttail", GNU | CLANG_SCOPE),
    ("naked", GNU | GNU_SCOPE | DECLSPEC),
    ("near", GNU | GNU_SCOPE | OTHER_TARGETS_ONLY),
    ("neon_polyvector_type", GNU | CLANG_SCOPE),
    ("neon_vector_type", GNU | CLANG_SCOPE),
    ("no_address_safety_analysis", GNU | GNU_SCOPE),
    ("no_builtin", GNU | CLANG_SCOPE),
    ("no_caller_saved_registers", GNU | GNU_SCOPE | X86_ONLY),
    ("no_cluster", GNU),
    ("no_destroy", GNU),
    ("no_field_protection", GNU | CLANG_SCOPE),
    ("no_init_all", DECLSPEC),
    ("no_instrument_function", GNU | GNU_SCOPE),
    ("no_outline", GNU | CLANG_SCOPE),
    ("no_profile_instrument_function", GNU | GNU_SCOPE),
    ("no_randomize_layout", GNU | GNU_SCOPE),
    ("no_sanitize", GNU | GNU_SCOPE | CLANG_SCOPE),
    ("no_sanitize_address", GNU | GNU_SCOPE),
    ("no_sanitize_memory", GNU | CLANG_SCOPE),
    ("no_sanitize_thread", GNU | GNU_SCOPE),
    ("no_specializations", GNU),
    ("no_speculative_load_hardening", GNU | CLANG_SCOPE),
    ("no_split_stack", GNU | GNU_SCOPE),
    ("no_stack_protector", GNU | GNU_SCOPE | CLANG_SCOPE),
    ("no_thread_safety_analysis", GNU | CLANG_SCOPE),
    ("noalias", DECLSPEC),
    ("nocf_check", GNU | GNU_SCOPE | X86_ONLY),
    ("nocommon", GNU | GNU_SCOPE),
    ("noconvergent", GNU | CLANG_SCOPE | DECLSPEC),
    ("nodebug", GNU | GNU_SCOPE),
    ("noderef", GNU | CLANG_SCOPE),
    ("noduplicate", GNU | CLANG_SCOPE),
    ("noescape", GNU | CLANG_SCOPE),
    ("noinline", GNU | GNU_SCOPE | CLANG_SCOPE | DECLSPEC),
    ("nomerge", GNU | CLANG_SCOPE),
    ("nonallocating", GNU | CLANG_SCOPE),
    ("nonblocking", GNU | CLANG_SCOPE),
    ("nonnull", GNU | GNU_SCOPE),
    ("nonstring", GNU | GNU_SCOPE),
    ("noreturn", GNU | GNU_SCOPE | DECLSPEC),
    ("nosvm", GNU),
    ("not_tail_called", GNU | CLANG_SCOPE),
    ("nothrow", GNU | GNU_SCOPE | DECLSPEC),
    ("nouwtable", GNU | CLANG_SCOPE),
    ("novtable", DECLSPEC),
    ("ns_consumed", GNU | CLANG_SCOPE),
    ("ns_consumes_self", GNU | CLANG_SCOPE),
    ("ns_error_domain", GNU),
    ("ns_returns_autoreleased", GNU | CLANG_SCOPE),
    ("ns_returns_not_retained", GNU | CLANG_SCOPE),
    ("ns_returns_retained", GNU | CLANG_SCOPE),
    ("nv_weak", GNU),
    ("nvptx_kernel", GNU | CLANG_SCOPE),
    ("objc_arc_weak_reference_unavailable", GNU | CLANG_SCOPE),
    ("objc_boxable", GNU | CLANG_SCOPE),
    ("objc_bridge", GNU | CLANG_SCOPE),
    ("objc_bridge_mutable", GNU | CLANG_SCOPE),
    ("objc_bridge_related", GNU | CLANG_SCOPE),
    ("objc_class_stub", GNU | CLANG_SCOPE),
    ("objc_designated_initializer", GNU | CLANG_SCOPE),
    ("objc_direct", GNU | CLANG_SCOPE),
    ("objc_direct_members", GNU | CLANG_SCOPE),
    ("objc_exception", GNU | CLANG_SCOPE),
    ("objc_externally_retained", GNU | CLANG_SCOPE),
    ("objc_gc", GNU | CLANG_SCOPE),
    ("objc_independent_class", GNU | CLANG_SCOPE),
    ("objc_method_family", GNU | CLANG_SCOPE),
    ("objc_non_runtime_protocol", GNU | CLANG_SCOPE),
    ("objc_nonlazy_class", GNU | CLANG_SCOPE),
    ("objc_ownership", GNU | CLANG_SCOPE),
    ("objc_precise_lifetime", GNU | CLANG_SCOPE),
    (
        "objc_protocol_requires_explicit_implementation",
        GNU | CLANG_SCOPE,
    ),
    ("objc_requires_property_definitions", GNU | CLANG_SCOPE),
    ("objc_requires_super", GNU | CLANG_SCOPE),
    ("objc_returns_inner_pointer", GNU | CLANG_SCOPE),
    ("objc_root_class", GNU | CLANG_SCOPE),
    ("objc_runtime_name", GNU | CLANG_SCOPE),
    ("objc_runtime_visible", GNU | CLANG_SCOPE),
    ("objc_subclassing_restricted", GNU | CLANG_SCOPE),
    ("opencl_constant", GNU | CLANG_SCOPE),
    ("opencl_generic", GNU | CLANG_SCOPE),
    ("opencl_global", GNU | CLANG_SCOPE),
    ("opencl_global_device", GNU | CLANG_SCOPE),
    ("opencl_global_host", GNU | CLANG_SCOPE),
    ("opencl_local", GNU | CLANG_SCOPE),
    ("opencl_private", GNU | CLANG_SCOPE),
    ("opencl_unroll_hint", GNU),
    ("optnone", GNU | CLANG_SCOPE),
    ("os_consumed", GNU | CLANG_SCOPE),
    ("os_consumes_this", GNU | CLANG_SCOPE),
    ("os_returns_not_retained", GNU | CLANG_SCOPE),
    ("os_returns_retained", GNU | CLANG_SCOPE),
    ("os_returns_retained_on_non_zero", GNU | CLANG_SCOPE),
    ("os_returns_retained_on_zero", GNU | CLANG_SCOPE),
    ("overflow_behavior", GNU | CLANG_SCOPE),
    ("overloadable", GNU | CLANG_SCOPE),
    ("ownership_holds", GNU | CLANG_SCOPE),
    ("ownership_returns", GNU | CLANG_SCOPE),
    ("ownership_takes", GNU | CLANG_SCOPE),
    ("packed", GNU | GNU_SCOPE),
    ("param_typestate", GNU),
    ("pascal", GNU | CLANG_SCOPE),
    ("pass_dynamic_object_size", GNU | CLANG_SCOPE),
    ("pass_object_size", GNU | CLANG_SCOPE),
    ("patchable_function_entry", GNU | GNU_SCOPE | X86_ONLY),
    ("pcs", GNU | GNU_SCOPE),
    ("personality", GNU | CLANG_SCOPE),
    ("pointer_field_protection", GNU | CLANG_SCOPE),
    ("pointer_with_type_tag", GNU | CLANG_SCOPE),
    ("preferred_name", GNU),
    ("preferred_type", GNU | CLANG_SCOPE),
    (
        "preserve_access_index",
        GNU | CLANG_SCOPE | OTHER_TARGETS_ONLY,
    ),
    ("preserve_all", GNU | CLANG_SCOPE),
    ("preserve_most", GNU | CLANG_SCOPE),
    ("preserve_none", GNU | CLANG_SCOPE | X86_ONLY),
    (
        "preserve_static_offset",
        GNU | CLANG_SCOPE | OTHER_TARGETS_ONLY,
    ),
    ("property", DECLSPEC),
    ("pt_guarded_by", GNU),
    ("pt_guarded_var", GNU),
    ("ptrauth_vtable_pointer", GNU | CLANG_SCOPE),
    ("pure", GNU | GNU_SCOPE),
    ("randomize_layout", GNU | GNU_SCOPE),
    ("reentrant_capability", GNU | CLANG_SCOPE),
    ("regcall", GNU | GNU_SCOPE),
    ("regparm", GNU | GNU_SCOPE),
    ("reinitializes", GNU),
    ("release_capability", GNU),
    ("release_generic_capability", GNU),
    ("release_handle", GNU | CLANG_SCOPE),
    ("release_shared_capability", GNU),
    ("reqd_work_group_size", GNU),
    ("require_constant_initialization", GNU),
    ("require_explicit_initialization", GNU | CLANG_SCOPE),
    ("requires_capability", GNU),
    ("requires_shared_capability", GNU),
    ("restrict", DECLSPEC),
    ("retain", GNU | GNU_SCOPE),
    ("return_typestate", GNU),
    ("returns_nonnull", GNU | GNU_SCOPE),
    ("returns_twice", GNU | GNU_SCOPE),
    ("riscv_rvv_vector_bits", GNU),
    ("riscv_vector_cc", GNU | CLANG_SCOPE | OTHER_TARGETS_ONLY),
    ("riscv_vls_cc", GNU | CLANG_SCOPE | OTHER_TARGETS_ONLY),
    ("safebuffers", DECLSPEC),
    ("scoped_lockable", GNU),
    ("section", GNU | GNU_SCOPE),
    ("selectany", GNU | GNU_SCOPE | DECLSPEC),
    ("sentinel", GNU | GNU_SCOPE),
    ("set_typestate", GNU),
    ("shared", GNU),
    ("shared_capability", GNU),
    ("shared_lock_function", GNU),
    ("shared_locks_required", GNU),
    ("shared_trylock_function", GNU),
    ("short_call", GNU | GNU_SCOPE | OTHER_TARGETS_ONLY),
    ("signal", GNU | GNU_SCOPE | OTHER_TARGETS_ONLY),
    ("sized_by", GNU | CLANG_SCOPE),
    ("sized_by_or_null", GNU | CLANG_SCOPE),
    ("speculative_load_hardening", GNU | CLANG_SCOPE),
    ("stack_protector_ignore", GNU | CLANG_SCOPE),
    ("standalone_debug", GNU),
    ("stdcall", GNU | GNU_SCOPE),
    ("strict_gs_check", DECLSPEC),
    ("suppress", GNU | CLANG_SCOPE),
    ("swift_async", GNU | CLANG_SCOPE),
    ("swift_async_context", GNU | CLANG_SCOPE),
    ("swift_async_error", GNU | CLANG_SCOPE),
    ("swift_async_name", GNU),
    ("swift_attr", GNU),
    ("swift_bridge", GNU),
    ("swift_bridged_typedef", GNU),
    ("swift_context", GNU | CLANG_SCOPE),
    ("swift_error", GNU),
    ("swift_error_result", GNU | CLANG_SCOPE),
    ("swift_indirect_result", GNU | CLANG_SCOPE),
    ("swift_name", GNU),
    ("swift_newtype", GNU),
    ("swift_objc_members", GNU),
    ("swift_private", GNU),
    ("swift_wrapper", GNU),
    ("swiftasynccall", GNU | CLANG_SCOPE),
    ("swiftcall", GNU | CLANG_SCOPE),
    ("sycl_kernel", GNU | CLANG_SCOPE),
    ("sycl_special_class", GNU | CLANG_SCOPE),
    ("sysv_abi", GNU | GNU_SCOPE),
    ("target", GNU | GNU_SCOPE),
    ("target_clones", GNU | GNU_SCOPE),
    ("target_version", GNU | GNU_SCOPE | OTHER_TARGETS_ONLY),
    ("test_typestate", GNU),
    ("thiscall", GNU | GNU_SCOPE),
    ("thread", DECLSPEC),
    ("tls_model", GNU | GNU_SCOPE),
    ("transparent_union", GNU | GNU_SCOPE),
    ("trivial_abi", GNU),
    ("try_acquire_capability", GNU),
    ("try_acquire_shared_capability", GNU),
    ("type_tag_for_datatype", GNU | CLANG_SCOPE),
    ("type_visibility", GNU | CLANG_SCOPE),
    ("unavailable", GNU | CLANG_SCOPE),
    ("uninitialized", GNU),
    ("unlikely", CLANG_SCOPE),
    ("unlock_function", GNU),
    ("unsafe_buffer_usage", GNU | CLANG_SCOPE),
    ("unused", GNU | GNU_SCOPE),
    ("use_handle", GNU | CLANG_SCOPE),
    ("used", GNU | GNU_SCOPE),
    ("using_if_exists", GNU),
    ("uuid", DECLSPEC),
    ("vec_type_hint", GNU),
    ("vecreturn", GNU),
    ("vector_size", GNU | GNU_SCOPE),
    ("vectorcall", GNU | CLANG_SCOPE),
    ("visibility", GNU | GNU_SCOPE),
    ("warn_unused", GNU | GNU_SCOPE),
    ("warn_unused_result", GNU | GNU_SCOPE),
    ("warning", GNU | GNU_SCOPE),
    ("weak", GNU | GNU_SCOPE),
    ("weak_import", GNU | CLANG_SCOPE),
    ("weakref", GNU | GNU_SCOPE),
    ("work_group_size_hint", GNU),
    ("xray_always_instrument", GNU | CLANG_SCOPE),
    ("xray_log_args", GNU | CLANG_SCOPE),
    ("xray_never_instrument", GNU | CLANG_SCOPE),
    ("zero_call_used_regs", GNU | GNU_SCOPE),
    // clang-spellings:end
];

#[cfg(test)]
mod tests {
    use super::{
        CLANG,
        clang_anywhere,
    };

    /// `clang`, `clang_anywhere` and `listed` find a name by binary search,
    /// so a row out of order would hide it and its neighbours.
    #[test]
    fn the_table_is_sorted_and_every_row_is_found() {
        assert!(CLANG.windows(2).all(|pair| pair[0].0 < pair[1].0), "sorted");
        for &(name, flags) in CLANG {
            assert_eq!(
                clang_anywhere(name).map(|found| found.0),
                Some(flags),
                "{name}"
            );
        }
    }
}
