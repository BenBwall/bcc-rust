//! Gives an unoptimized build of the smoke module an 8 MiB shadow stack.
//!
//! The explorer's nesting limit (`WASM_MAX_NESTING_DEPTH`) and its nested
//! macro calls are sized for the optimized build's frames, which take under
//! a kilobyte of the default 1 MiB shadow stack per level. A dev build's
//! frames take about 2.5 KiB per nested macro argument and 4.6 KiB per
//! nested call (measured on the module itself: the deepest input that
//! compiles doubles from 400 to 815 macro levels and from 222 to 450 call
//! levels when the stack doubles from 1 MiB to 2 MiB). Past the bottom of
//! linear memory the stack pointer wraps, and the next frame traps with
//! "memory access out of bounds". With 8 MiB the dev build reaches the
//! nesting diagnostic as the optimized one does; `run.mjs` still needs the
//! optimized build, whose stack and time budgets it checks.
fn main() {
    if std::env::var("PROFILE").as_deref() == Ok("debug") {
        println!("cargo::rustc-cdylib-link-arg=-zstack-size=8388608");
    }
    println!("cargo::rerun-if-changed=build.rs");
}
