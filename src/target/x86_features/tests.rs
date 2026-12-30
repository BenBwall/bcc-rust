//! The feature options and `target` attribute texts as GCC 14.2 and Clang 23
//! read them, measured with the probes of
//! `scripts/measure_x86_target_attribute.py`.
#![expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "Tests compare collected lists and rendered texts."
)]

use super::{
    CodeFeatures,
    LentFeatures,
    TargetFault as F,
    X86Features,
    target_attribute_faults,
};

fn command_line(options: &[&str], clang: bool) -> X86Features {
    X86Features::from_options(&options.iter().copied(), clang)
}

fn faults(text: &str, clang: bool) -> Vec<F<'_>> {
    target_attribute_faults(text, clang).collect()
}

fn llvm(code: &CodeFeatures) -> String {
    code.llvm_features(0)
        .map(|(on, name)| format!("{}{name}", if on { '+' } else { '-' }))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn command_line_features_keep_their_macros_and_llvm_string() {
    let mut buffer = [0; crate::target::LLVM_FEATURES_BYTES];
    let features = command_line(&["-mavx2", "-mno-popcnt"], true);
    assert_eq!(
        features.llvm_features(&mut buffer).to_str().unwrap(),
        "+sse3,+ssse3,+sse4.1,+sse4.2,-popcnt,+crc32,+avx,+avx2,+xsave"
    );
    assert_eq!(
        features.macros().collect::<Vec<_>>(),
        [
            "__SSE3__",
            "__SSSE3__",
            "__SSE4_1__",
            "__SSE4_2__",
            "__CRC32__",
            "__AVX__",
            "__AVX2__",
            "__XSAVE__"
        ]
    );
    // GCC's AVX needs XSAVE; Clang's only brings it by default.
    assert!(!command_line(&["-mavx", "-mno-xsave"], false).avx());
    assert!(command_line(&["-mavx", "-mno-xsave"], true).avx());
    // An option outside those the command line implements stays unknown.
    assert!(!super::is_feature_option("-mamx-tile"));
    assert_eq!(
        command_line(&["-mavx512fp16"], true).unknown_vector_abi(),
        Some(32)
    );
}

/// AVX-512's options turn on what each compiler's needs, define their
/// macros (GCC's EVEX512 and EVEX256 with them) and pass 64-byte vectors in
/// ZMM registers; `-mno-evex512` is refused (`docs/design/avx512.md`).
/// Measured with `gcc-14 -E -dM` and the pinned `clang -E -dM`.
#[test]
fn avx512_options_turn_on_their_features_and_macros() {
    assert!(super::is_feature_option("-mavx512f"));
    assert!(super::is_feature_option("-mvpclmulqdq"));
    assert!(super::is_feature_option("-march=x86-64-v4"));
    assert!(!super::is_feature_option("-mno-evex512"));
    let clang = command_line(&["-mavx512bw"], true);
    assert!(clang.avx512() && clang.avx() && clang.fma());
    assert_eq!(clang.unknown_vector_abi(), None);
    let macros = |features: X86Features| {
        let mut macros = features.macros().collect::<Vec<_>>();
        macros.sort_unstable();
        macros
    };
    assert_eq!(
        macros(clang),
        [
            "__AVX2__",
            "__AVX512BW__",
            "__AVX512F__",
            "__AVX__",
            "__CRC32__",
            "__F16C__",
            "__FMA__",
            "__POPCNT__",
            "__SSE3__",
            "__SSE4_1__",
            "__SSE4_2__",
            "__SSSE3__",
            "__XSAVE__"
        ]
    );
    // GCC's AVX512F needs neither FMA nor F16C, and brings EVEX512.
    let gcc = command_line(&["-mavx512vl"], false);
    assert!(gcc.avx512() && !gcc.fma() && gcc.fast_fma());
    assert_eq!(
        macros(gcc),
        [
            "__AVX2__",
            "__AVX512F__",
            "__AVX512VL__",
            "__AVX__",
            "__CRC32__",
            "__EVEX256__",
            "__EVEX512__",
            "__POPCNT__",
            "__SSE3__",
            "__SSE4_1__",
            "__SSE4_2__",
            "__SSSE3__",
            "__XSAVE__"
        ]
    );
    // Turning AVX2 off takes AVX-512 with it.
    assert!(!command_line(&["-mavx512f", "-mno-avx2"], true).avx512());
    let v4 = command_line(&["-march=x86-64-v4"], false);
    assert_eq!(v4.cpu(), Some(super::Cpu::V4));
    assert!(macros(v4).contains(&"__AVX512CD__") && macros(v4).contains(&"__AVX512DQ__"));
    let mut buffer = [0; crate::target::LLVM_FEATURES_BYTES];
    let all = command_line(
        &[
            "-mavx512f",
            "-mavx512vl",
            "-mavx512bw",
            "-mavx512dq",
            "-mavx512cd",
            "-mavx512vbmi",
            "-mavx512vbmi2",
            "-mavx512vnni",
            "-mavx512bitalg",
            "-mavx512vpopcntdq",
            "-mavx512ifma",
            "-mvpclmulqdq",
            "-mvaes",
            "-mgfni",
            "-mavxvnni",
        ],
        false,
    );
    let text = all.llvm_features(&mut buffer).to_str().unwrap();
    assert!(
        text.contains("+avx512vpopcntdq") && text.ends_with("+evex512"),
        "{text}"
    );
    // A `target` attribute with AVX512F moves 64-byte vectors, so it changes
    // their convention: from 32 bytes on where AVX comes with it, from 64
    // where the command line has AVX. It only turns registers on; one that
    // turns AVX off does not.
    let plain = command_line(&[], true);
    let target = plain.target_attribute("avx512f");
    assert!(plain.target_changes_vector_abi(&target));
    assert_eq!(plain.target_vector_threshold(&target), Some(32));
    assert!(plain.target_turns_vectors_on(&target));
    assert!(target.code().avx512());
    let avx2 = command_line(&["-mavx2"], true);
    assert_eq!(
        avx2.target_vector_threshold(&avx2.target_attribute("avx512f")),
        Some(64)
    );
    assert!(avx2.target_turns_vectors_on(&avx2.target_attribute("avx512f")));
    assert!(!avx2.target_turns_vectors_on(&avx2.target_attribute("no-avx")));
    let v4 = command_line(&["-march=x86-64-v4"], true);
    assert!(!v4.target_turns_vectors_on(&v4.target_attribute("no-avx512f")));
    assert_eq!(
        v4.target_vector_threshold(&v4.target_attribute("no-avx512f")),
        Some(64)
    );
}

#[test]
fn clang_ignores_the_attribute_for_its_first_fault() {
    let none: [F<'_>; 0] = [];
    assert_eq!(faults("avx2,no-bmi,arch=haswell,tune=znver3", true), none);
    // Clang trims each part and the processor's name.
    assert_eq!(faults("  avx2 , bmi2,arch= haswell", true), none);
    assert_eq!(
        faults("sse4,no-sse4,x87,general-regs-only,prefer-256-bit", true),
        none
    );
    assert_eq!(faults("arch=,tune=", true), none);
    assert_eq!(faults("foo", true), [F::Unsupported("foo")]);
    assert_eq!(faults("no-foo", true), [F::Unsupported("foo")]);
    assert_eq!(faults("", true), [F::Unsupported("")]);
    assert_eq!(faults("avx2,,bmi", true), [F::Unsupported("")]);
    assert_eq!(faults("AVX2", true), [F::Unsupported("AVX2")]);
    assert_eq!(faults("3dnow", true), [F::Unsupported("3dnow")]);
    assert_eq!(
        faults("no-arch=haswell", true),
        [F::Unsupported("arch=haswell")]
    );
    assert_eq!(faults("arch=foo", true), [F::UnknownCpu("foo")]);
    assert_eq!(faults("arch=native", true), [F::UnknownCpu("native")]);
    assert_eq!(faults("tune=foo", true), [F::UnknownTune("foo")]);
    assert_eq!(
        faults("arch=haswell,arch=skylake", true),
        [F::Duplicate("arch=")]
    );
    // `fpmath=` comes first, then the processors, then a repeat, then the
    // features in order.
    assert_eq!(
        faults("foo,arch=bar,fpmath=sse", true),
        [F::Unsupported("fpmath=")]
    );
    assert_eq!(
        faults("foo,tune=bar,arch=baz", true),
        [F::UnknownCpu("baz")]
    );
    assert_eq!(
        faults("foo,arch=x86-64,arch=haswell", true),
        [F::Duplicate("arch=")]
    );
    assert_eq!(
        faults("foo", true)[0].to_string(),
        "unsupported 'foo' in the 'target' attribute string; 'target' attribute ignored"
    );
    assert!(!F::UnknownCpu("foo").is_error());
}

#[test]
fn gcc_refuses_every_fault_as_written() {
    let none: [F<'_>; 0] = [];
    assert_eq!(faults("avx2,no-bmi,arch=haswell,tune=znver3", false), none);
    assert_eq!(
        faults(
            "fpmath=sse+387,prefer-vector-width=256,cld,no-recip,3dnow,avx2,",
            false
        ),
        none
    );
    assert_eq!(
        faults("tune=generic,tune=", false),
        [F::UnknownArgument("tune=")]
    );
    assert_eq!(faults(" avx2", false), [F::UnknownArgument(" avx2")]);
    assert_eq!(faults("avx2,,bmi", false), [F::UnknownArgument("")]);
    assert_eq!(
        faults("x87,no-foo", false),
        [F::UnknownArgument("x87"), F::UnknownArgument("no-foo")]
    );
    assert_eq!(faults("arch=foo", false), [F::BadValue("arch", "foo")]);
    assert_eq!(
        faults("arch=native", false),
        [F::BadValue("arch", "native")]
    );
    assert_eq!(
        faults("arch=foo,arch=haswell", false),
        [
            F::AlreadySpecified("arch=haswell"),
            F::BadValue("arch", "foo")
        ]
    );
    assert_eq!(
        faults("no-general-regs-only", false),
        [F::NegatedForm("general-regs-only")]
    );
    assert_eq!(faults("fpmath=foo", false), [F::UnknownValue("fpmath=foo")]);
    assert_eq!(
        faults("arch=foo", false)[0].to_string(),
        "bad value 'foo' for 'target(\"arch=\")' attribute"
    );
    assert!(F::UnknownArgument("foo").is_error());
}

#[test]
fn an_attribute_reads_over_the_command_line() {
    // Clang: AVX2 brings what it needs and, by default, POPCNT, CRC32 and
    // XSAVE; BMI2 needs nothing.
    let code = command_line(&[], true).target_attribute("avx2,bmi2").code();
    assert_eq!(
        llvm(&code),
        "+avx,+avx2,+bmi2,+crc32,+popcnt,+sse3,+sse4.1,+sse4.2,+ssse3,+xsave"
    );
    assert_eq!(code.llvm_cpu(), None);
    // Turning a feature off takes what needs it along and says so to LLVM.
    // Without AVX, Clang's XSAVE no longer comes by default.
    let text = llvm(
        &command_line(&["-mavx2"], true)
            .target_attribute("no-avx")
            .code(),
    );
    assert!(
        text.contains("-avx,") && text.contains("-avx2,") && text.contains("-avx512f,"),
        "{text}"
    );
    assert!(
        text.contains("+sse4.2") && !text.contains("xsave"),
        "{text}"
    );
    // `arch=` sets the processor's features as defaults. Clang keeps what
    // came before; GCC forgets it.
    let clang = command_line(&[], true)
        .target_attribute("avx2,arch=core2")
        .code();
    let gcc = command_line(&[], false)
        .target_attribute("avx2,arch=core2")
        .code();
    assert!(llvm(&clang).contains("+avx2"));
    assert!(!llvm(&gcc).contains("avx2"));
    assert_eq!(gcc.llvm_cpu(), Some("core2"));
    let gcc = command_line(&[], false)
        .target_attribute("arch=core2,avx2")
        .code();
    assert!(llvm(&gcc).contains("+avx2"));
    // A processor LLVM does not know stands as x86-64 with its features.
    let nano = command_line(&[], false)
        .target_attribute("arch=nano")
        .code();
    assert_eq!(
        (nano.llvm_cpu(), llvm(&nano).as_str()),
        (Some("x86-64"), "+sahf,+sse3,+ssse3")
    );
    let tuned = command_line(&[], true)
        .target_attribute(" tune=znver3")
        .code();
    assert_eq!(
        (tuned.llvm_tune(), llvm(&tuned).as_str()),
        (Some("znver3"), "")
    );
    // GCC's `abm` has no LLVM name but brings LZCNT and POPCNT.
    let abm = command_line(&[], false).target_attribute("abm").code();
    assert_eq!(llvm(&abm), "+lzcnt,+popcnt");
}

#[test]
fn baseline_features_cannot_be_turned_off() {
    let features = command_line(&[], true);
    assert!(features.target_attribute("no-sse2").refused());
    assert!(features.target_attribute("general-regs-only").refused());
    assert!(
        !features
            .target_attribute("no-general-regs-only,sse2,x87")
            .refused()
    );
}

/// GCC computes in x87 registers under `fpmath=387`, `sse+387` and `both`,
/// and reads `no-fpmath=` as `fpmath=`; the last one counts. Clang ignores
/// an attribute with `fpmath=`. Measured with GCC 14's `-S` output.
#[test]
fn x87_arithmetic_is_refused() {
    let gcc = command_line(&[], false);
    for text in [
        "fpmath=387",
        "fpmath=sse+387",
        "fpmath=387+sse",
        "fpmath=both",
        "no-fpmath=387",
    ] {
        assert!(gcc.target_attribute(text).x87_math(), "{text}");
    }
    for text in ["fpmath=sse", "fpmath=387,fpmath=sse", "arch=x86-64,avx2"] {
        assert!(!gcc.target_attribute(text).x87_math(), "{text}");
    }
    assert!(
        !command_line(&[], true)
            .target_attribute("fpmath=387")
            .x87_math()
    );
}

#[test]
fn inlining_needs_every_feature_of_the_callee() {
    let plain = command_line(&[], true).target_attribute("");
    let avx2 = command_line(&[], true).target_attribute("avx2");
    let both = command_line(&[], true).target_attribute("avx2,bmi2");
    let haswell = command_line(&[], true).target_attribute("arch=haswell");
    assert_eq!(plain.callee_features(&avx2), Err("avx2"));
    assert_eq!(avx2.callee_features(&both), Err("bmi2"));
    assert_eq!(both.callee_features(&avx2), Ok(LentFeatures::NONE));
    _ = plain.callee_features(&haswell).unwrap_err();
    assert_eq!(haswell.callee_features(&both), Ok(LentFeatures::NONE));
    assert!(both.code().includes(&avx2.code()));
    assert!(!avx2.code().includes(&both.code()));
}

#[test]
fn vector_conventions_change_with_avx_and_avx512() {
    let none = command_line(&[], true);
    let avx = command_line(&["-mavx"], true);
    assert!(none.target_changes_vector_abi(&none.target_attribute("avx")));
    assert!(!none.target_changes_vector_abi(&none.target_attribute("bmi2,arch=core2")));
    assert!(avx.target_changes_vector_abi(&avx.target_attribute("avx512f")));
    assert!(avx.target_changes_vector_abi(&avx.target_attribute("no-avx")));
    assert!(!avx.target_changes_vector_abi(&avx.target_attribute("avx2")));
}

#[test]
fn ir_text_names_round_trip() {
    let code = command_line(&["-mavx2"], false)
        .target_attribute("no-avx2,bmi2,arch=haswell,tune=generic")
        .code();
    let mut read = CodeFeatures::default();
    for (sign, name) in code.parts() {
        assert!(read.add_part(sign, name), "{sign}{name}");
    }
    assert_eq!(read, code);
    assert!(!read.add_part("+", "foo"));
    assert!(!read.add_part("arch=", "foo"));
}

/// The features up to SSE4.2 the personalities lend (`--lent-x86-features=`,
/// for a processor bcc would ignore; every one either compiler takes is now
/// modelled) are borrowed by a function that calls for them, and the macros
/// and the command line's code stay baseline.
#[test]
fn an_ignored_architecture_lends_its_features_up_to_sse4_2() {
    let round = "__builtin_ia32_roundps";
    let shuffle = "__builtin_ia32_pshufb128";
    let mut buffer = [0; crate::target::LLVM_FEATURES_BYTES];
    for clang in [false, true] {
        let haswell = command_line(&[HASWELL_LENT], clang);
        assert_eq!(haswell.macros().count(), 0);
        assert_eq!(haswell.llvm_features(&mut buffer).to_bytes(), b"");
        let caller = haswell.target_attribute("");
        let lent = caller.builtin_feature(round).unwrap();
        assert!(!lent.is_empty());
        assert!(llvm(&caller.code().with(lent)).contains("+sse4.1"));
        assert!(!llvm(&caller.code()).contains("sse4.1"));
        assert!(
            caller
                .callee_features(&haswell.target_attribute("sse4.2"))
                .is_ok_and(|lent| !lent.is_empty())
        );
        // Nothing from AVX on: those change how vectors travel.
        assert_eq!(
            caller.callee_features(&haswell.target_attribute("avx")),
            Err("avx")
        );
        // Core 2 has SSSE3 and no SSE4.1, as both compilers read it.
        let core2 = command_line(&["--lent-x86-features=sse3,ssse3"], clang).target_attribute("");
        _ = core2.builtin_feature(shuffle).unwrap();
        assert_eq!(core2.builtin_feature(round), Err("sse4.1"));
        // An explicit option takes a lent feature back, and a later
        // `-march=` the lending.
        for options in [
            &[HASWELL_LENT, "-mno-sse4.1"][..],
            &["-mno-sse4.1", HASWELL_LENT],
            &[HASWELL_LENT, "-march=x86-64"],
            &[],
        ] {
            let caller = command_line(options, clang).target_attribute("");
            assert_eq!(caller.builtin_feature(round), Err("sse4.1"), "{options:?}");
        }
        // What the command line has needs no lending.
        let own = command_line(&["-msse4.1"], clang).target_attribute("");
        assert_eq!(own.builtin_feature(round), Ok(LentFeatures::NONE));
        // The personalities pass the lent features on by name.
        let option = haswell.lent_features_option().unwrap().to_string();
        assert!(option.starts_with("--lent-x86-features="), "{option}");
        let relayed = command_line(&[&option], clang);
        assert_eq!(relayed.macros().count(), 0);
        _ = relayed.target_attribute("").builtin_feature(round).unwrap();
        let ssse3 = command_line(&["--lent-x86-features=sse3,ssse3"], clang).target_attribute("");
        _ = ssse3.builtin_feature(shuffle).unwrap();
        assert_eq!(ssse3.builtin_feature(round), Err("sse4.1"));
        assert!(command_line(&[], clang).lent_features_option().is_none());
    }
}

/// What a personality lends for a processor up to SSE4.2.
const HASWELL_LENT: &str = "--lent-x86-features=sse3,ssse3,sse4.1,sse4.2,popcnt,crc32";

/// A named processor is modelled: its features, macros and LLVM features,
/// and the processor macros that replace the target's, under each
/// compiler's rules.
#[test]
fn named_processors_have_their_features_and_macros() {
    let mut buffer = [0; crate::target::LLVM_FEATURES_BYTES];
    for clang in [false, true] {
        let haswell = command_line(&["-march=haswell"], clang);
        assert!(haswell.avx() && haswell.fma());
        assert!(haswell.macros().any(|name| name == "__AVX2__"));
        assert!(
            haswell
                .llvm_features(&mut buffer)
                .to_str()
                .unwrap()
                .contains("+avx2")
        );
        assert!(!haswell.lends());
        let (removed, added) = haswell.processor_macros();
        assert!(removed.contains(&"__k8"));
        let added: Vec<_> = added.collect();
        let expected: &[&str] = if clang {
            &["__corei7", "__corei7__", "__tune_corei7__"]
        } else {
            &[
                "__core_avx2",
                "__core_avx2__",
                "__haswell",
                "__haswell__",
                "__tune_core_avx2__",
                "__tune_haswell__",
            ]
        };
        assert_eq!(added, expected, "{clang}");
        // `-mtune=` changes only GCC's tuning macros.
        let tuned = command_line(&["-march=haswell", "-mtune=znver4"], clang);
        let (_, mut added) = tuned.processor_macros();
        assert_eq!(added.any(|name| name == "__tune_znver4__"), !clang);
    }
}

/// A function that an `always_inline` function is expanded into borrows what
/// that function's code borrowed, unless its own `target` attribute turned
/// the feature off: then the first such feature is named.
#[test]
fn an_inlined_function_lends_its_borrowed_features_to_the_caller() {
    let round = "__builtin_ia32_roundps";
    for clang in [false, true] {
        assert!(!command_line(&[], clang).lends());
        let haswell = command_line(&[HASWELL_LENT], clang);
        assert!(haswell.lends());
        let plain = haswell.target_attribute("");
        let wrapper = plain.code().with(plain.builtin_feature(round).unwrap());
        assert!(!plain.code().includes(&wrapper));
        let lent = plain.inlined_code(&wrapper).unwrap();
        assert!(plain.code().with(lent).includes(&wrapper));
        assert_eq!(plain.inlined_code(&plain.code()), Ok(LentFeatures::NONE));
        let targeted = haswell.target_attribute("sse4.1");
        let lent = targeted.inlined_code(&wrapper).unwrap();
        assert!(targeted.code().with(lent).includes(&wrapper));
        assert_eq!(
            haswell.target_attribute("no-sse4.1").inlined_code(&wrapper),
            Err("sse4.1")
        );
    }
}

/// `cl` and TCC lend every feature up to SSE4.2, and nothing after it.
#[test]
fn cl_and_tcc_lend_every_feature_up_to_sse4_2() {
    let all = command_line(&[], true).lending_all();
    let caller = all.target_attribute("");
    for builtin in [
        "__builtin_ia32_haddps",
        "__builtin_ia32_pshufb128",
        "__builtin_ia32_roundps",
        "__builtin_ia32_pcmpistri128",
        "__builtin_ia32_crc32qi",
    ] {
        assert!(
            caller
                .builtin_feature(builtin)
                .is_ok_and(|lent| !lent.is_empty()),
            "{builtin}"
        );
    }
    assert_eq!(
        caller.builtin_feature("__builtin_ia32_vpermilps"),
        Err("avx")
    );
    assert_eq!(all.macros().count(), 0);
    // A function's own `target` attribute keeps its features.
    let own = all.target_attribute("sse4.2");
    assert_eq!(
        own.builtin_feature("__builtin_ia32_roundps"),
        Ok(LentFeatures::NONE)
    );
}

/// `-mcx16` and `-mno-cx16` decide `cmpxchg16b`, the last of them winning
/// over `-march=`, as in both compilers: the macro
/// `__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16` and LLVM's `cx16`.
#[test]
fn cx16_options_decide_compare_and_swap_16() {
    let mut buffer = [0; crate::target::LLVM_FEATURES_BYTES];
    for clang in [false, true] {
        assert!(!command_line(&[], clang).has_compare_and_swap_16());
        assert!(command_line(&["-march=x86-64-v2"], clang).has_compare_and_swap_16());
        let off = command_line(&["-march=x86-64-v2", "-mno-cx16"], clang);
        assert!(!off.has_compare_and_swap_16());
        assert!(
            off.llvm_features(&mut buffer)
                .to_str()
                .unwrap()
                .ends_with("-cx16")
        );
        let on = command_line(&["-mcx16"], clang);
        assert!(on.has_compare_and_swap_16());
        assert_eq!(on.llvm_features(&mut buffer).to_str().unwrap(), "+cx16");
        assert!(command_line(&["-mno-cx16", "-mcx16"], clang).has_compare_and_swap_16());
        assert!(super::is_feature_option("-mno-cx16"));
    }
}

/// A function's `target` keeps the command line's `-mcx16` or `-mno-cx16`
/// unless it decides `cx16` itself.
#[test]
fn cx16_options_reach_target_functions() {
    for clang in [false, true] {
        let off = command_line(&["-march=x86-64-v2", "-mno-cx16"], clang);
        assert!(llvm(&off.target_attribute("sse4.2").code()).contains("-cx16"));
        let on = command_line(&["-mcx16"], clang);
        assert!(llvm(&on.target_attribute("sse4.2").code()).contains("+cx16"));
        assert!(
            !llvm(&command_line(&[], clang).target_attribute("sse4.2").code()).contains("cx16")
        );
    }
}

/// The feature macros bcc leaves undefined where the reference defines them,
/// each promising intrinsics bcc's headers lack
/// (`tests/fixtures/x86_processors/macro-gaps.list`).
fn macro_gaps() -> impl Iterator<Item = &'static str> {
    include_str!("../../../tests/fixtures/x86_processors/macro-gaps.list")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.strip_prefix("option ").unwrap_or(line))
        .map(|line| line.split(' ').next().unwrap())
}

/// The recorded gaps no processor brings ([`macro_gaps`]'s `option` lines):
/// each macro, the identity whose compiler defines it, and the options it
/// defines it with.
fn option_gaps() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    include_str!("../../../tests/fixtures/x86_processors/macro-gaps.list")
        .lines()
        .filter_map(|line| line.strip_prefix("option "))
        .map(|line| {
            let (gap, _) = line.split_once(": ").unwrap();
            let (name, rest) = gap.split_once(' ').unwrap();
            let (identity, options) = rest.split_once(' ').unwrap();
            (name, identity, options)
        })
}

/// The `-mno-` options bcc takes are those each compiler takes, as two
/// measurements agree: the `DISABLES` table and the options the
/// without-lists cover
/// (`tests/fixtures/x86_processors/{gcc,clang}-without.list`),
/// GCC's `-mno-evex512`, which bcc refuses, aside. A later `-mG` of a
/// feature bcc does not implement gives back what it and what it needs an
/// earlier `-mno-F` took, from the processor, and no more.
#[test]
fn taken_disables_are_the_measured_ones() {
    use std::collections::BTreeSet;
    for (fixture, clang) in [
        (
            include_str!("../../../tests/fixtures/x86_processors/gcc-without.list"),
            false,
        ),
        (
            include_str!("../../../tests/fixtures/x86_processors/clang-without.list"),
            true,
        ),
    ] {
        let measured: BTreeSet<&str> = fixture
            .lines()
            .find_map(|line| line.strip_prefix("features "))
            .unwrap()
            .split(' ')
            .collect();
        let taken: BTreeSet<&str> = super::processors::disables(clang)
            .iter()
            .copied()
            .filter(|&name| name != "evex512")
            .collect();
        assert_eq!(measured, taken, "clang: {clang}");
        for name in taken {
            assert!(super::is_feature_option(&format!("-mno-{name}")), "{name}");
        }
    }
    assert!(super::has_disabled_feature("-mno-avx512er", false));
    assert!(!super::has_disabled_feature("-mno-avx10.2", false));
    assert!(super::has_disabled_feature("-mno-3dnow", true));
    assert!(!super::has_disabled_feature("-mno-egpr", true));
    let has = |options: &[&str], clang: bool, name: &str| {
        command_line(options, clang)
            .macros()
            .any(|found| found == name)
    };
    // `-mabm` gives back the processor's LZCNT and POPCNT after `-mno-abm`,
    // and not before it.
    assert!(has(
        &["-march=amdfam10", "-mno-abm", "-mabm"],
        false,
        "__LZCNT__"
    ));
    assert!(has(
        &["-march=amdfam10", "-mno-abm", "-mabm"],
        false,
        "__POPCNT__"
    ));
    assert!(!has(
        &["-march=amdfam10", "-mabm", "-mno-abm"],
        false,
        "__LZCNT__"
    ));
    // AVX512FP16 needs AVX-512 Foundation, which comes back; VAES, which
    // `-mno-avx` took too, does not.
    let back = ["-march=znver4", "-mno-avx", "-mavx512fp16"];
    assert!(has(&back, false, "__AVX512F__") && has(&back, false, "__AVX2__"));
    assert!(!has(&back, false, "__VAES__") && !has(&back, false, "__AVX512BITALG__"));
    // An explicit `-mno-lzcnt` outlasts `-mabm`, which brings LZCNT only by
    // default.
    assert!(!has(
        &["-march=icelake-server", "-mno-lzcnt", "-mabm"],
        false,
        "__LZCNT__"
    ));
    // A later `-mno-G` cancels `-mG`, which then gives nothing back.
    for clang in [false, true] {
        let cancelled = [
            "-march=skylake-avx512",
            "-mno-avx",
            "-mavx512fp16",
            "-mno-avx512fp16",
        ];
        assert!(!has(&cancelled, clang, "__AVX__"), "clang: {clang}");
    }
    // GCC's AVX10.1 of 256 bits gives AVX2 back but not `knl`'s AVX-512,
    // which it brings only by default.
    let avx10 = ["-march=knl", "-mno-avx", "-mavx10.1-256"];
    assert!(has(&avx10, false, "__AVX2__") && !has(&avx10, false, "__AVX512F__"));
    assert!(has(&["-march=knl", "-mavx10.1-256"], false, "__EVEX512__"));
    // GCC's `-mno-avx10.1` takes the AVX-512 features no `-mavx512*`
    // option turned on, once one is given.
    let mixed = [
        "-march=sapphirerapids",
        "-mno-avx10.1-256",
        "-mavx512bitalg",
    ];
    assert!(has(&mixed, false, "__AVX512BITALG__") && !has(&mixed, false, "__AVX512CD__"));
    assert!(has(
        &["-march=sapphirerapids", "-mno-avx10.1-256"],
        false,
        "__AVX512CD__"
    ));
    // Nothing the processor lacks comes on.
    assert!(!has(
        &["-march=x86-64", "-mno-avx", "-mavx512fp16"],
        false,
        "__AVX__"
    ));
    assert_eq!(super::restored_feature_option("-mabm"), Some("abm"));
    assert_eq!(super::restored_feature_option("-mavx2"), None);
    assert_eq!(super::restored_feature_option("-mno-abm"), None);
}

/// Every option gap is a macro the reference defines with its options, as
/// `scripts/measure_x86_processors.py` measured
/// (`tests/fixtures/x86_processors/{gcc,clang}-options.list`), and every
/// measured row is a recorded gap: a gap no reference defines fails here.
#[test]
fn option_gaps_are_what_the_reference_defines() {
    use std::collections::BTreeSet;
    let measured: BTreeSet<(&str, &str, &str)> = [
        (
            "gcc",
            include_str!("../../../tests/fixtures/x86_processors/gcc-options.list"),
        ),
        (
            "clang",
            include_str!("../../../tests/fixtures/x86_processors/clang-options.list"),
        ),
    ]
    .into_iter()
    .flat_map(|(identity, fixture)| {
        fixture
            .lines()
            .filter(|line| !line.starts_with('#'))
            .map(move |line| {
                let (name, options) = line.split_once(' ').unwrap();
                (name, identity, options)
            })
    })
    .collect();
    let recorded: BTreeSet<_> = option_gaps().collect();
    assert!(!recorded.is_empty());
    assert_eq!(
        recorded.difference(&measured).collect::<Vec<_>>(),
        Vec::<&(&str, &str, &str)>::new(),
        "option gaps the reference does not define"
    );
    assert_eq!(
        measured.difference(&recorded).collect::<Vec<_>>(),
        Vec::<&(&str, &str, &str)>::new(),
        "measured option gaps that are not recorded"
    );
}

/// Whether the tests compare the macro `name` with the reference: every
/// feature macro but the recorded gaps.
fn compared(name: &str) -> bool {
    !macro_gaps().any(|gap| gap == name)
}

/// The recorded gaps are exactly the feature macros the reference defines
/// for some processor and bcc never does: a macro bcc's features define is
/// no gap, and the list grows or shrinks only with the fixtures
/// (`{gcc,clang}.list` list what bcc leaves out after `|`).
#[test]
fn macro_gaps_are_what_bcc_leaves_out() {
    use std::collections::BTreeSet;
    let defines: BTreeSet<&str> = super::COMMAND_LINE
        .into_iter()
        .map(|bit| super::FEATURES[super::index(bit)].macro_name)
        .collect();
    let options: BTreeSet<&str> = option_gaps().map(|(name, ..)| name).collect();
    let gaps: BTreeSet<&str> = macro_gaps().filter(|gap| !options.contains(gap)).collect();
    assert_eq!(
        gaps.len() + options.len(),
        macro_gaps().count(),
        "a gap is listed twice"
    );
    // A macro no processor brings is on no processor's line of either
    // fixture, and bcc defines it nowhere.
    let brought: BTreeSet<&str> = include_str!("../../../tests/fixtures/x86_processors/gcc.list")
        .lines()
        .chain(include_str!("../../../tests/fixtures/x86_processors/clang.list").lines())
        .filter(|line| line.starts_with("march ") || line.starts_with("mtune "))
        .flat_map(|line| line.split(' '))
        .collect();
    assert_eq!(
        options.intersection(&brought).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "option gaps a processor brings"
    );
    assert_eq!(
        options.intersection(&defines).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "option gaps bcc defines"
    );
    let left: BTreeSet<&str> = [
        include_str!("../../../tests/fixtures/x86_processors/gcc.list"),
        include_str!("../../../tests/fixtures/x86_processors/clang.list"),
    ]
    .into_iter()
    .flat_map(str::lines)
    .filter(|line| !line.starts_with('#'))
    .filter_map(|line| line.split_once(" | "))
    .flat_map(|(_, left)| left.split(' '))
    .filter(|name| !name.is_empty())
    .collect();
    assert_eq!(
        gaps.difference(&left).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "recorded gaps no fixture leaves out"
    );
    assert_eq!(
        left.difference(&gaps).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "macros the fixtures leave out that are no recorded gap"
    );
    assert_eq!(
        gaps.intersection(&defines).collect::<Vec<_>>(),
        Vec::<&&str>::new(),
        "recorded gaps bcc defines"
    );
}

/// The macros of `features` within `scope`: the features', the processor's,
/// GCC's `__FP_FAST_FMA` family and `__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16`.
fn macro_set<'s>(
    features: X86Features,
    clang: bool,
    scope: &std::collections::BTreeSet<&'s str>,
) -> std::collections::BTreeSet<&'s str> {
    let fast_fma = ["", "F", "F32", "F32x", "F64"].map(|tail| format!("__FP_FAST_FMA{tail}"));
    let mut found: Vec<String> = features
        .macros()
        .chain(features.processor_macros().1)
        .map(str::to_owned)
        .collect();
    if !clang && features.fast_fma() {
        found.extend(fast_fma);
    }
    if features.has_compare_and_swap_16() {
        found.push("__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16".to_owned());
    }
    scope
        .iter()
        .copied()
        .filter(|name| found.iter().any(|found| found == name))
        .collect()
}

/// `-march=NAME -mno-FEATURE`, in either order, takes away what GCC 14.2
/// and Clang 23 take away, for every processor and every feature whose
/// `-mno-` option the compiler takes, as `scripts/measure_x86_processors.py`
/// measured them (`tests/fixtures/x86_processors/{clang,gcc}-without.list`):
/// what needs the feature, and under GCC what comes only by default with it
/// (CRC32 with SSE4.2, EVEX512 with AVX512F on `knl`).
#[test]
fn turning_a_feature_off_takes_what_each_compiler_takes() {
    use std::collections::{
        BTreeMap,
        BTreeSet,
    };
    for (fixture, clang) in [
        (
            include_str!("../../../tests/fixtures/x86_processors/clang-without.list"),
            true,
        ),
        (
            include_str!("../../../tests/fixtures/x86_processors/gcc-without.list"),
            false,
        ),
    ] {
        let mut scope = BTreeSet::new();
        let mut features = Vec::new();
        let mut processors = Vec::new();
        let mut removed: BTreeMap<(&str, &str), BTreeSet<&str>> = BTreeMap::new();
        for line in fixture.lines().filter(|line| !line.starts_with('#')) {
            let mut words = line.split(' ');
            match words.next() {
                | Some("scope") => scope.extend(words.filter(|name| compared(name))),
                | Some("features") => features.extend(words),
                | Some("march") => processors.extend(words),
                | Some("-") => {
                    let feature = words.next().unwrap();
                    let processor = *processors.last().unwrap();
                    assert!(
                        removed
                            .insert(
                                (processor, feature),
                                words.filter(|name| compared(name)).collect()
                            )
                            .is_none()
                    );
                },
                | _ => panic!("{line}"),
            }
        }
        assert!(processors.len() > 70 && features.len() > 40);
        let mut wrong = Vec::new();
        for &processor in &processors {
            let march = format!("-march={processor}");
            let base = macro_set(command_line(&[&march], clang), clang, &scope);
            for &feature in &features {
                let off = format!("-mno-{feature}");
                // bcc takes every `-mno-` option the reference takes.
                assert!(super::is_feature_option(&off), "{off}");
                let expected = removed
                    .get(&(processor, feature))
                    .cloned()
                    .unwrap_or_default();
                for options in [[&*march, &*off], [&*off, &*march]] {
                    let left = macro_set(command_line(&options, clang), clang, &scope);
                    let actual: BTreeSet<&str> = base.difference(&left).copied().collect();
                    if actual != expected {
                        wrong.push(format!(
                            "{} {options:?}: takes {actual:?}, the compiler {expected:?}",
                            if clang { "clang" } else { "gcc" }
                        ));
                    }
                }
            }
        }
        assert!(
            wrong.is_empty(),
            "{} wrong, as {:#?}",
            wrong.len(),
            &wrong[..wrong.len().min(20)]
        );
    }
}

/// The processors and features of a `-without.list` fixture.
fn processors_and_features(fixture: &str) -> (Vec<&str>, Vec<&str>) {
    let mut processors = Vec::new();
    let mut features = Vec::new();
    for line in fixture.lines() {
        if let Some(rest) = line.strip_prefix("march ") {
            processors.push(rest);
        } else if let Some(rest) = line.strip_prefix("features ") {
            features.extend(rest.split(' '));
        }
    }
    (processors, features)
}

/// The specs of `gcc-pragma.list`: `no-NAME` for every name GCC 14's
/// `target` takes, and each value form (`fpmath=387`).
fn gcc_specs(fixture: &str) -> Vec<&str> {
    fixture
        .lines()
        .find_map(|line| line.strip_prefix("specs "))
        .unwrap()
        .split(' ')
        .collect()
}

/// What a `gcc-pragma.list` cell records: GCC refused the spec, or it took
/// away the `-` macros and added the `+` ones.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Change<'f> {
    refused: bool,
    removed: std::collections::BTreeSet<&'f str>,
    added:   std::collections::BTreeSet<&'f str>,
}

impl<'f> Change<'f> {
    fn read(words: &[&'f str]) -> Self {
        let mut change = Self::default();
        for &word in words {
            if word == "refused" {
                change.refused = true;
            } else if let Some(name) = word.strip_prefix('-') {
                _ = change.removed.insert(name);
            } else if let Some(name) = word.strip_prefix('+') {
                _ = change.added.insert(name);
            }
        }
        change
    }

    /// What bcc's `target(text)` changes from `before`: GCC's refusal where
    /// bcc reports one of GCC's faults, else the macros of `scope` it takes
    /// away and adds.
    fn of<'s>(
        machine: X86Features,
        text: &str,
        before: &std::collections::BTreeSet<&'s str>,
        scope: &std::collections::BTreeSet<&'s str>,
    ) -> Change<'s> {
        if !faults(text, false).is_empty() {
            return Change {
                refused: true,
                ..Change::default()
            };
        }
        let after = machine
            .target_attribute(text)
            .macros()
            .filter_map(|name| scope.get(name).copied())
            .collect();
        Change {
            refused: false,
            removed: before.difference(&after).copied().collect(),
            added:   after.difference(before).copied().collect(),
        }
    }

    fn within(self, scope: &std::collections::BTreeSet<&str>) -> Self {
        Self {
            refused: self.refused,
            removed: self
                .removed
                .into_iter()
                .filter(|name| scope.contains(name))
                .collect(),
            added:   self
                .added
                .into_iter()
                .filter(|name| scope.contains(name))
                .collect(),
        }
    }
}

/// GCC 14's `#pragma GCC target` over a processor changes what GCC changes,
/// for every name GCC's `target` takes in its `no-` form and every value form
/// GCC lists, over every feature macro but the recorded gaps
/// ([`macro_gaps`]): a `no-FEATURE` under `-march=NAME` leaves on what the
/// command line brought by default (CRC32 with SSE4.2, `knl`'s EVEX512),
/// `no-sse4` turns SSE4.2 on as GCC does, and `arch=NAME,SPEC` alone changes
/// from `arch=NAME` what GCC's does, the features the processor has only as
/// that feature's defaults among them (`no-abm` takes LZCNT from
/// `amdfam10`); bcc refuses what GCC refuses. As
/// `scripts/measure_x86_processors.py` measured them
/// (`tests/fixtures/x86_processors/gcc-pragma.list`).
#[test]
fn gcc_pragmas_take_what_gcc_takes() {
    use std::collections::{
        BTreeMap,
        BTreeSet,
    };
    let fixture = include_str!("../../../tests/fixtures/x86_processors/gcc-pragma.list");
    let scope: BTreeSet<&str> = fixture
        .lines()
        .find_map(|line| line.strip_prefix("scope "))
        .unwrap()
        .split(' ')
        .filter(|name| compared(name))
        .collect();
    let (processors, _) = processors_and_features(fixture);
    let specs = gcc_specs(fixture);
    assert!(specs.len() > 120, "{}", specs.len());
    let mut pragma: BTreeMap<(&str, &str), Change<'_>> = BTreeMap::new();
    let mut arch: BTreeMap<(&str, &str), Change<'_>> = BTreeMap::new();
    let mut current = "";
    for line in fixture.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let cells = match words[0] {
            | "march" => {
                current = words[1];
                continue;
            },
            | "pragma" => &mut pragma,
            | "arch" => &mut arch,
            | _ => continue,
        };
        let change = Change::read(&words[2..]).within(&scope);
        assert!(cells.insert((current, words[1]), change).is_none());
    }
    let within = |names: &mut dyn Iterator<Item = &'static str>| -> BTreeSet<&str> {
        names.filter(|name| scope.contains(name)).collect()
    };
    let mut wrong = Vec::new();
    let mut checked = 0_usize;
    for &processor in &processors {
        let march = format!("-march={processor}");
        let options = command_line(&[&march], false);
        let before = within(&mut options.target_attribute("").macros());
        let arch_alone = within(
            &mut command_line(&[], false)
                .target_attribute(&format!("arch={processor}"))
                .macros(),
        );
        for &spec in &specs {
            let actual = Change::of(options, spec, &before, &scope);
            let expected = pragma.get(&(processor, spec)).cloned().unwrap_or_default();
            checked += 1;
            if actual != expected {
                wrong.push(format!("{march} {spec}: {actual:?}, GCC {expected:?}"));
            }
            // GCC 14 takes `arch=knl` and `arch=knm` with its deprecation
            // warning, where bcc's `target` refuses them (`table.rs`
            // measures `arch=` without the warnings GCC gives).
            if matches!(processor, "knl" | "knm") {
                continue;
            }
            let text = format!("arch={processor},{spec}");
            let actual = Change::of(command_line(&[], false), &text, &arch_alone, &scope);
            let expected = arch.get(&(processor, spec)).cloned().unwrap_or_default();
            checked += 1;
            if actual != expected {
                wrong.push(format!(
                    "arch={processor},{spec}: {actual:?}, GCC {expected:?}"
                ));
            }
        }
    }
    assert!(checked > 20_000, "{checked}");
    assert!(
        wrong.is_empty(),
        "{} of {checked} wrong, as {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(20)]
    );
}

/// The features LLVM has on after a processor name that brings
/// `cpu_brings` and the feature list `items`, as LLVM applies them in
/// order: each feature on brings its closure
/// (`processors::llvm::IMPLIES`), and each off takes away what implies it.
fn llvm_effective(cpu_brings: u128, items: impl Iterator<Item = (bool, &'static str)>) -> u128 {
    use super::{
        FEATURES,
        processors::llvm::IMPLIES,
    };
    let mut effective = cpu_brings;
    for (on, name) in items {
        let bit = FEATURES
            .iter()
            .position(|feature| feature.llvm == Some(name))
            .unwrap_or_else(|| panic!("{name}"));
        if on {
            effective |= IMPLIES[bit];
        } else {
            for (other, closure) in IMPLIES.iter().enumerate() {
                if closure >> bit & 1 != 0 {
                    effective &= !(1u128 << other);
                }
            }
            effective &= !(1u128 << bit);
        }
    }
    effective
}

/// The command line's feature list as LLVM's target machine gets it.
fn machine_items(features: X86Features) -> Vec<(bool, &'static str)> {
    let mut buffer = [0; crate::target::LLVM_FEATURES_BYTES];
    let list = features.llvm_features(&mut buffer).to_str().unwrap();
    list.split(',')
        .filter(|item| !item.is_empty())
        .map(|item| {
            let name = super::FEATURES
                .iter()
                .find_map(|feature| feature.llvm.filter(|&llvm| llvm == &item[1..]))
                .unwrap();
            (item.starts_with('+'), name)
        })
        .collect()
}

/// The table bits of the features whose macros `macros` names, as GCC and
/// Clang spell them (`__USER_MSR__` in GCC), `cmpxchg16b`'s included
/// (`__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16`).
fn reference_bits<'m>(macros: impl Iterator<Item = &'m str>) -> u128 {
    use super::{
        CX16,
        FEATURES,
    };
    let mut bits = 0;
    for name in macros {
        if name == "__GCC_HAVE_SYNC_COMPARE_AND_SWAP_16" {
            bits |= CX16;
        } else if let Some(bit) = FEATURES.iter().position(|feature| {
            feature.macro_name == name || (feature.name == "usermsr" && name == "__USER_MSR__")
        }) {
            bits |= 1 << bit;
        }
    }
    bits
}

/// The table bits of LLVM's feature names `names`.
fn llvm_bits<'m>(names: impl Iterator<Item = &'m str>) -> u128 {
    names.fold(0, |bits, name| {
        let bit = super::FEATURES
            .iter()
            .position(|feature| feature.llvm == Some(name))
            .unwrap_or_else(|| panic!("{name}"));
        bits | 1 << bit
    })
}

/// A fixture's cells: per processor (its `march` or `cpu` line), the words of
/// each line whose first word is one of `keys`, by (processor, key,
/// feature), where a key of `bases` takes no feature (an empty one).
type Cells<'f> = std::collections::BTreeMap<(&'f str, &'f str, &'f str), Vec<&'f str>>;

fn cells<'f>(
    fixture: &'f str,
    processor_key: &str,
    keys: &[&str],
    bases: &[&str],
) -> (Vec<&'f str>, Vec<&'f str>, Cells<'f>) {
    let mut processors = Vec::new();
    let mut features = Vec::new();
    let mut cells = Cells::new();
    for line in fixture.lines().filter(|line| !line.starts_with('#')) {
        let mut words = line.split(' ');
        let key = words.next().unwrap();
        if key == "features" {
            features.extend(words);
        } else if key == processor_key {
            processors.push(words.next().unwrap());
        } else if bases.contains(&key) {
            assert!(
                cells
                    .insert((*processors.last().unwrap(), key, ""), words.collect())
                    .is_none()
            );
        } else if keys.contains(&key) {
            let feature = words.next().unwrap();
            assert!(
                cells
                    .insert((*processors.last().unwrap(), key, feature), words.collect())
                    .is_none()
            );
        }
    }
    (processors, features, cells)
}

/// The features LLVM ends with for `target` over the command line's
/// `machine`.
fn effective_of(machine: X86Features, target: &super::FunctionTarget) -> u128 {
    let code = target.code();
    let brings = code.cpu.map_or_else(
        || machine.llvm_cpu_brings(),
        |row| super::llvm_cpu_brings(super::PROCESSORS[usize::from(row)].llvm.unwrap_or("x86-64")),
    );
    llvm_effective(brings, code.llvm_features(machine.llvm_cpu_brings()))
}

/// What LLVM has on never leaves what the identity's compiler has on, as the
/// reference recorded it for every cell: on the command line
/// (`-march=NAME -mno-FEATURE` in both orders, over every feature macro,
/// from `{gcc,clang}.list` and `{gcc,clang}-without.list`); in GCC's
/// `arch=NAME,SPEC` and its `SPEC` under `-march=NAME`, for every name
/// GCC's `target` takes in its `no-` form and every value form
/// (`gcc-pragma.list`); and in Clang's, for
/// every feature Clang's takes, against what LLVM's subtarget ends with for
/// Clang's own function (`clang-attribute.list`). The feature list closes
/// over LLVM's implications, so `-march=alderlake -mno-avx2` under GCC
/// (which keeps VAES) gives LLVM no `vaes`, which would bring AVX2 back. The
/// only features beyond GCC's are FMA and F16C under its AVX512F
/// ([`super::covered_by`]), and `cmpxchg16b`, which bcc decides apart.
#[test]
fn llvm_features_stay_within_each_compilers_features() {
    use super::{
        CX16,
        covered_by,
    };
    let mut wrong = Vec::new();
    let mut checked = 0_usize;
    // The command line.
    for (list, without, clang) in [
        (
            include_str!("../../../tests/fixtures/x86_processors/clang.list"),
            include_str!("../../../tests/fixtures/x86_processors/clang-without.list"),
            true,
        ),
        (
            include_str!("../../../tests/fixtures/x86_processors/gcc.list"),
            include_str!("../../../tests/fixtures/x86_processors/gcc-without.list"),
            false,
        ),
    ] {
        let base: std::collections::BTreeMap<&str, u128> = list
            .lines()
            .filter_map(|line| line.strip_prefix("march "))
            .map(|rest| {
                let mut words = rest.split(' ');
                let name = words.next().unwrap();
                (name, reference_bits(words.filter(|word| *word != "|")))
            })
            .collect();
        let (processors, features, removed) = cells(without, "march", &["-"], &[]);
        for &processor in &processors {
            let march = format!("-march={processor}");
            for &feature in &features {
                let taken = removed
                    .get(&(processor, "-", feature))
                    .map_or(0, |macros| reference_bits(macros.iter().copied()));
                let reference = base[processor] & !taken;
                let allowed = reference | if clang { 0 } else { covered_by(reference) };
                let off = format!("-mno-{feature}");
                assert!(super::is_feature_option(&off), "{off}");
                for options in [[&*march, &*off], [&*off, &*march]] {
                    let x = command_line(&options, clang);
                    let effective =
                        llvm_effective(x.llvm_cpu_brings(), machine_items(x).into_iter());
                    checked += 1;
                    if effective & !allowed != 0 {
                        wrong.push(format!("{clang} {options:?}: {:#x}", effective & !allowed));
                    }
                }
            }
        }
    }
    // GCC's `target` and `#pragma GCC target`.
    let fixture = include_str!("../../../tests/fixtures/x86_processors/gcc-pragma.list");
    let (processors, _, gcc) = cells(
        fixture,
        "march",
        &["pragma", "arch"],
        &["base", "arch-base"],
    );
    for &processor in &processors {
        let march = format!("-march={processor}");
        for spec in gcc_specs(fixture) {
            let forms = [
                (
                    "pragma",
                    "base",
                    command_line(&[&march], false),
                    spec.to_owned(),
                ),
                (
                    "arch",
                    "arch-base",
                    command_line(&[], false),
                    format!("arch={processor},{spec}"),
                ),
            ];
            for (key, base_key, machine, text) in forms {
                let Some(base) = gcc.get(&(processor, base_key, "")) else {
                    continue;
                };
                let target = machine.target_attribute(&text);
                // bcc refuses GCC's `arch=knl` and `arch=knm` and `no-evex512`.
                if target.refused() || (key == "arch" && matches!(processor, "knl" | "knm")) {
                    continue;
                }
                let change = gcc
                    .get(&(processor, key, spec))
                    .map_or_else(Change::default, |words| Change::read(words));
                let reference = reference_bits(base.iter().copied())
                    & !reference_bits(change.removed.into_iter())
                    | reference_bits(change.added.into_iter());
                let allowed = reference | covered_by(reference) | CX16;
                let effective = effective_of(machine, &target);
                checked += 1;
                if effective & !allowed != 0 {
                    wrong.push(format!(
                        "gcc {processor} {text}: {:#x}",
                        effective & !allowed
                    ));
                }
            }
        }
    }
    // Clang's `target`, against LLVM's subtarget for Clang's own function.
    let (processors, features, clang) = cells(
        include_str!("../../../tests/fixtures/x86_processors/clang-attribute.list"),
        "cpu",
        &["arch", "march"],
        &["base", "march-base"],
    );
    for &processor in &processors {
        let march = format!("-march={processor}");
        for &feature in &features {
            let forms = [
                (
                    "arch",
                    "base",
                    command_line(&[], true),
                    format!("arch={processor},no-{feature}"),
                ),
                (
                    "march",
                    "march-base",
                    command_line(&[&march], true),
                    format!("no-{feature}"),
                ),
            ];
            for (key, base_key, machine, text) in forms {
                let target = machine.target_attribute(&text);
                let taken = clang
                    .get(&(processor, key, feature))
                    .map_or(0, |names| llvm_bits(names.iter().copied()));
                let reference =
                    llvm_bits(clang[&(processor, base_key, "")].iter().copied()) & !taken;
                let effective = effective_of(machine, &target);
                checked += 1;
                if effective & !(reference | CX16) != 0 {
                    wrong.push(format!(
                        "clang {processor} {text}: {:#x}",
                        effective & !(reference | CX16)
                    ));
                }
            }
        }
    }
    assert!(checked > 40_000, "{checked}");
    assert!(
        wrong.is_empty(),
        "{} of {checked} wrong, as {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(20)]
    );
}
