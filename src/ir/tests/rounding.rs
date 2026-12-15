//! Text, verifier and back-end coverage of the rounding-mode instructions
//! a constant rounding mode's bracket uses (`lowering/static_rounding.rs`).
use super::*;

const BRACKET: &str = "function @f(f64, f64) -> f64 external {
block0(v0: f64, v1: f64):
    v2 = save_rounding
    v3 = iconst.i32 2
    set_rounding v3
    v4 = fdiv.f64 v0, v1
    restore_rounding v2
    v5 = get_rounding
    set_rounding v5
    return v4
}
";

#[test]
fn set_rounding_round_trips_verifies_and_reaches_llvm() {
    assert_round_trip(BRACKET);
    assert_eq!(verify_text(BRACKET), Vec::<String>::new());
    let bad = BRACKET.replace("restore_rounding v2", "restore_rounding v0");
    assert!(verify_text(&bad).iter().any(|e| e.contains("i32")), "{bad}");
    let arena = Bump::new();
    let module = parse(&arena, BRACKET);
    let mut llvm = String::new();
    crate::backend::llvm::emit_module(&module, crate::target::Target::LinuxGnu, &mut llvm).unwrap();
    for expected in [
        "call i32 @llvm.get.rounding()",
        "call void @llvm.set.rounding(i32 2)",
        // LLVM keeps one mode: the saved state is `llvm.get.rounding`'s.
        "call void @llvm.set.rounding(i32 %v2)",
        "call void @llvm.set.rounding(i32 %v5)",
    ] {
        assert!(llvm.contains(expected), "{expected}: {llvm}");
    }
}
