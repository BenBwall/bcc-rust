//! Tests for the IR: building, printing and parsing the textual form,
//! verification, dominance, aggregate and extended parameters, labels and
//! indirect branches, and the instruction record's size.

mod aggregates;
mod atomics;
mod builder;
mod debug_info;
mod dominators;
mod extensions;
mod inline_asm;
mod intrinsics;
mod labels;
mod noundef;
mod rounding;
mod scalar_builtins;
mod stack;
mod static_chains;
mod symbols;
mod text;
mod unwind;
mod verifier;

use super::*;

/// Parses `text`, panicking with the error if it does not parse.
fn parse<'ir>(arena: &'ir Bump, text: &str) -> Module<'ir> {
    parse_module(arena, text).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

/// Asserts that printing the parse of `text` gives `text` back.
fn assert_round_trip(text: &str) {
    let arena = Bump::new();
    let module = parse(&arena, text);
    pretty_assertions::assert_eq!(module.to_string(), text);
}

/// The verifier's messages for `module`.
fn verify(module: &Module<'_>, profile: Profile) -> Vec<String> {
    let scratch = Bump::new();
    verify_module(module, profile, &scratch)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The pre-ABI verifier's messages for the module `text` parses to.
fn verify_text(text: &str) -> Vec<String> {
    let arena = Bump::new();
    let module = parse(&arena, text);
    verify(&module, Profile::PreAbi)
}

#[cfg(target_pointer_width = "64")]
#[test]
fn records_keep_their_sizes() {
    let sizes = [
        ("InstData", size_of::<InstData>(), 16),
        ("Option<AccessTag>", size_of::<Option<AccessTag>>(), 4),
        ("Option<Value>", size_of::<Option<Value>>(), 8),
        ("Type", size_of::<Type>(), 1),
        ("Opcode", size_of::<Opcode>(), 1),
        ("InstFlags", size_of::<InstFlags>(), 1),
        ("ValueData", size_of::<ValueData>(), 16),
    ];
    let changed: Vec<_> = sizes
        .into_iter()
        .filter(|&(_, actual, expected)| actual != expected)
        .collect();
    assert!(
        changed.is_empty(),
        "record sizes changed (record, bytes, expected bytes): {changed:?}"
    );
}
