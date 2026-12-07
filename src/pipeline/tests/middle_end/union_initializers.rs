//! Union member replacement, exercised through C execution.
//!
//! A static copy of a union value selects the member the value does, so a
//! later designator for another member replaces the copied bytes, as GCC
//! 13 and 14 store them (`switched`, `cast`, `nested`, `copies`, `literal`);
//! one for the same member keeps them (`same`). A range of such copies
//! keeps its bytes where no later designator reaches it (`ranged`). Clang
//! refuses such static initializers, and an automatic copy keeps its bytes as
//! Clang does (`holder`).
//! C99: §6.7.8 paragraphs 17 and 19, pp. 126-127; PDF pp. 138-139.

use super::*;

const SOURCE: &str = r"
union U { long long old; struct { int x, y; } next; };
struct S { int before; union U u[2]; int after; };
union U global = { .old = -1, .next.x = 1 };
struct S nested = { .before = 7, .u[0].old = -1, .u[1].old = -1,
    .u[0].next.x = 2, .u[1].next.y = 3, .u[0].next.y = 4, .after = 8 };
union U back = { .next.x = 9, .next.y = 10, .old = -1, .next.y = 11 };
union V { union U a; long long b; };
union V overlap = { .a.next.x = 1, .a.next.y = 2, .b = -1, .a.next.y = 3 };
union J { int n; struct { short lo, hi; } s; };
struct O { union J j; int t; };
struct O switched = { .j = (union J){ .n = 0x11223344 }, .j.s.hi = 5 };
struct O same = { .j = (union J){ .s = { 7, 8 } }, .j.s.hi = 5 };
struct O cast = { .j = (union J)0x11223344, .j.s.hi = 5 };
struct P { struct O o; } nested_copy = {
    .o = (struct O){ .j = (union J){ .n = 0x11223344 }, .t = 1 }, .o.j.s.hi = 5 };
union J copies[3] = { [0 ... 2] = (union J){ .n = 0x11223344 }, [1].s.hi = 5 };
struct R { union J a[3]; union J other; } ranged = {
    .a[0 ... 2] = (union J){ .n = 0x11223344 }, .other.s.hi = 5 };
struct O *literal = &(struct O){ .j = (union J){ .n = 0x11223344 }, .j.s.hi = 5 };
int main(void) {
    union U local = { .old = -1, .next.x = 1 };
    struct S automatic = { .before = 7, .u[0].old = -1, .u[1].old = -1,
        .u[0].next.x = 2, .u[1].next.y = 3, .u[0].next.y = 4, .after = 8 };
    union U again = { .next.x = 9, .next.y = 10, .old = -1, .next.y = 11 };
    union V overlapping = { .a.next.x = 1, .a.next.y = 2, .b = -1, .a.next.y = 3 };
    union U copied = { .old = -1 };
    struct { union U u; } holder = { .u.next.x = 9, .u = copied, .u.next.x = 2 };
    if (global.next.x != 1 || global.next.y != 0) return 1;
    if (local.next.x != 1 || local.next.y != 0) return 2;
    if (nested.before != 7 || nested.after != 8 || nested.u[0].next.x != 2 ||
        nested.u[0].next.y != 4 || nested.u[1].next.x != 0 ||
        nested.u[1].next.y != 3) return 3;
    if (automatic.before != 7 || automatic.after != 8 ||
        automatic.u[0].next.x != 2 || automatic.u[0].next.y != 4 ||
        automatic.u[1].next.x != 0 || automatic.u[1].next.y != 3) return 4;
    if (back.next.x != 0 || back.next.y != 11 ||
        again.next.x != 0 || again.next.y != 11) return 5;
    if (overlap.a.next.x != 0 || overlap.a.next.y != 3 ||
        overlapping.a.next.x != 0 || overlapping.a.next.y != 3) return 6;
    if (holder.u.next.x != 2 || holder.u.next.y != -1) return 7;
    if (switched.j.s.lo != 0 || switched.j.s.hi != 5 || cast.j.s.lo != 0 || cast.j.s.hi != 5)
        return 8;
    if (same.j.s.lo != 7 || same.j.s.hi != 5) return 9;
    if (nested_copy.o.j.s.lo != 0 || nested_copy.o.j.s.hi != 5 || nested_copy.o.t != 1) return 10;
    if (copies[0].n != 0x11223344 || copies[1].s.lo != 0 || copies[1].s.hi != 5 ||
        copies[2].n != 0x11223344) return 11;
    if (literal->j.s.lo != 0 || literal->j.s.hi != 5) return 12;
    if (ranged.a[0].n != 0x11223344 || ranged.a[2].n != 0x11223344 ||
        ranged.other.s.lo != 0 || ranged.other.s.hi != 5) return 13;
    return 0;
}
";

#[test]
fn changing_union_members_zeroes_the_new_member_in_all_stages() {
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        for (optimize, profile) in STAGES {
            let actual = with_module(SOURCE, target, optimize, profile, interpret);
            assert_eq!(actual.0, 0, "{target:?} {optimize} {profile:?}");
        }
    }
}

/// GCC's cast to a union initializes the first member of the operand's
/// type, qualifiers and typedefs aside, that is not a bit-field narrower
/// than its declared type, which has a type of its own in GCC. A later
/// designator for the bit-field then replaces the cast's bytes, as GCC 13
/// and Clang 23 store them: each union reads 1.
/// GNU extension: GCC manual, "Cast to a Union Type".
const BIT_FIELD_CASTS: &str = r"
typedef unsigned word;
union B { unsigned b:1; unsigned n; };
union C { unsigned b:1; const unsigned m; unsigned n; };
union L { long l; unsigned b:4; unsigned n; };
union T { unsigned b:1; word w; unsigned n; };
struct H { union B u; union C c; union L l; union T t; } h = {
    .u = (union B)0x11223344u, .u.b = 1, .c = (union C)0x11223344u, .c.b = 1,
    .l = (union L)0x11223344u, .l.b = 1, .t = (union T)0x11223344u, .t.b = 1 };
int main(void) {
    return h.u.n != 1 || h.c.n != 1 || h.l.l != 1 || h.t.n != 1;
}
";

#[test]
fn a_gcc_union_cast_selects_no_narrower_bit_field_in_all_stages() {
    for target in [Target::LinuxGnu, Target::WindowsGnu] {
        let configuration = CompilerConfiguration::default()
            .with_target(target)
            .with_compiler_identity(CompilerIdentity::Gcc);
        for (optimize, profile) in STAGES {
            let actual = with_configured_module(
                BIT_FIELD_CASTS,
                target,
                optimize,
                profile,
                configuration,
                interpret,
            );
            assert_eq!(actual.0, 0, "{target:?} {optimize} {profile:?}");
        }
    }
}

#[test]
fn changing_union_members_matches_native_execution() {
    let Some(target) = host() else {
        return;
    };
    let _toolchain = Toolchain::bundled(target).expect("the bundled LLVM toolchain");
    let directory = TempDir::new("union-member-replacement");
    let executable = directory.join("union-switch.exe");
    with_module(SOURCE, target, false, Profile::PostAbi, |module, _| {
        compile_module(
            module,
            &executable,
            LlvmOptions {
                opt: Some(OptLevel::O0),
                disable_llvm_passes: false,
                target,
                kind: OutputKind::Executable,
                code: crate::target::CodeOptions::default(),
                fast_math_runtime: false,
            },
        )
        .unwrap();
    });
    assert_eq!(run_native(&executable).0, 0);
}
