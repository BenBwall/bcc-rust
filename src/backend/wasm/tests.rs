//! Tests of the WebAssembly back end: the stackifier on random graphs
//! (`tests/stackify.rs`), whole programs compiled, validated and run under
//! Node's WASI (`tests/execution.rs`), and the C ABI against the bundled
//! Clang (`tests/abi.rs`, with `tests/single_element.c`), and the bundled
//! runtime's review cases against glibc (`tests/runtime.rs`), and
//! programs Clang's WebAssembly target runs (`tests/clang_parity.rs`).

mod abi;
mod clang_parity;
mod execution;
mod runtime;
mod stackify;
