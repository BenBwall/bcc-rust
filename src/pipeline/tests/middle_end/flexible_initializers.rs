//! Static objects whose initializer gives their flexible array member
//! elements (GNU extension, #59): the object grows past its structure while
//! `sizeof` stays the structure's. Checked in every interpreter stage on each
//! target and natively on the host; the expected values are Clang's and
//! GCC's. Empty lists may initialize any flexible array member, as in Clang.
//! A later list or string for the member replaces the earlier ones, and the
//! object ends with the last one's extent (#68).
//! A thread-local object has global storage too, so Clang accepts its
//! flexible array initializer as well. Under GCC's identity a string may
//! initialize the member of a nested structure (`NESTED`).

use super::*;

const SOURCE: &str = r#"
struct F { int n; int v[]; };
static struct F f = { 3, { 1, 2, 3 } };
static const struct { short len; char text[]; } msg = { 5, "hello" };
struct H { char c; long long v[]; };
struct H h = { 1, { 2, 3 } };
static struct F elided = { 1, 2, 3, 4 };
static struct F designated = { .v = { [3] = 9, [1] = 8 }, .n = 2 };
static struct F empty = { 1, {} };
static _Thread_local struct F per_thread = { 2, { 5, 6 } };
static struct F twice = { .v = { 1, 2, 3 }, .n = 1, .v = { 4 } };
static struct F longer = { .v = { 1 }, .n = 1, .v = { 4, 5, 6 } };
static struct F elided_after = { .v = { 1, 2, 3 }, .n = 1, 4 };
static struct S { int n; char t[]; } shorter = { .t = "hello", .t = "x" };
struct G { struct F f; int after; } nested = { { 1, {} }, 2 };
struct F *literal = &(struct F){ 4, {} };
struct Q { int n; struct { short a, b; } v[]; };
static struct Q elided_pairs = { 1, 2, 3 };
static struct Q braced_pairs = { 1, { { 4, 5 }, 6, 7, [3].b = 8 } };
static int automatic(void) { struct F a = { 1, {} }; struct F b = { .v = {}, .n = 2 }; return a.n + b.n; }
int g = 5;
struct P { int *p; int *list[]; } p = { &g, { &g, 0, &f.n } };
static int sum(const int *v, int n) { int s = 0; for (int i = 0; i < n; i++) s += v[i]; return s; }
int main(void) {
    static struct F local = { 7, { 70, 71 } };
    if (sizeof f != sizeof(struct F) || sizeof h != 8 || sizeof msg != 2) return 1;
    if (f.n != 3 || sum(f.v, 3) != 6) return 2;
    if (msg.len != 5 || msg.text[4] != 'o' || msg.text[5] != 0) return 3;
    if (h.c != 1 || h.v[0] != 2 || h.v[1] != 3) return 4;
    if (elided.n != 1 || sum(elided.v, 3) != 9) return 5;
    if (designated.n != 2 || designated.v[0] || designated.v[1] != 8 || designated.v[3] != 9) return 6;
    if (empty.n != 1 || *p.p != 5 || p.list[0] != &g || p.list[1] || p.list[2] != &f.n) return 7;
    if (local.n != 7 || local.v[1] != 71) return 8;
    if (twice.n != 1 || twice.v[0] != 4) return 9;
    if (nested.f.n != 1 || nested.after != 2 || literal->n != 4 || automatic() != 3) return 10;
    if (elided_pairs.v[0].a != 2 || elided_pairs.v[0].b != 3) return 11;
    if (braced_pairs.v[0].b != 5 || braced_pairs.v[1].a != 6 || braced_pairs.v[1].b != 7) return 12;
    if (braced_pairs.v[2].a || braced_pairs.v[3].b != 8) return 13;
    if (per_thread.n != 2 || sum(per_thread.v, 2) != 11) return 14;
    if (longer.v[0] != 4 || longer.v[2] != 6) return 15;
    if (elided_after.v[0] != 4 || elided_after.v[1] != 2 || elided_after.v[2] != 3) return 16;
    if (shorter.t[0] != 'x' || shorter.t[1]) return 17;
    return 0;
}
"#;

#[test]
fn flexible_array_initializers_extend_static_objects_in_all_stages() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for (optimize, profile) in STAGES {
            let actual = with_module(SOURCE, target, optimize, profile, interpret);
            assert_eq!(actual.0, 0, "{target:?} {optimize} {profile:?}");
        }
    }
}

#[test]
fn the_last_flexible_array_member_initializer_sets_the_storage() {
    // Clang 23: `twice` takes 8 bytes and `shorter` 6; brace elision after a
    // list replaces only the elements it reaches (`elided_after`, which
    // Clang 23 crashes on, keeps the list's three as for a fixed array).
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        with_module(SOURCE, target, false, Profile::PreAbi, |module, _| {
            let size = |name: &str| {
                module
                    .globals()
                    .find(|(_, global)| global.name == name)
                    .map(|(_, global)| global.size)
            };
            assert_eq!(size("twice"), Some(8), "{module}");
            assert_eq!(size("longer"), Some(16), "{module}");
            assert_eq!(size("elided_after"), Some(16), "{module}");
            assert_eq!(size("shorter"), Some(6), "{module}");
        });
    }
}

#[test]
fn flexible_array_initializers_match_native_execution() {
    let Some(target) = host() else { return };
    let _toolchain = Toolchain::bundled(target).expect("the bundled LLVM toolchain");
    let directory = TempDir::new("flexible-initializers");
    for arm in ARMS {
        let executable = directory.join(format!("flexible-{}.exe", arm.name));
        with_module(SOURCE, target, arm.bcc, Profile::PostAbi, |module, _| {
            compile_module(
                module,
                &executable,
                LlvmOptions {
                    opt: Some(arm.opt),
                    disable_llvm_passes: arm.disable_llvm_passes,
                    target,
                    kind: OutputKind::Executable,
                    code: crate::target::CodeOptions::default(),
                    fast_math_runtime: false,
                },
            )
            .unwrap();
        });
        assert_eq!(run_native(&executable).0, 0, "{}", arm.name);
    }
}

/// A flexible array member of a structure rvalue (a call, comma or
/// assignment result) designates an array at its offset in the temporary;
/// it decays without a size to copy (gcc.c-torture/compile/pr16566-*.c).
/// The GNU nested form in `touch` is only lowered, since the temporary has
/// no elements to access.
/// C99: §6.7.2.1p16, p. 103; PDF p. 115; §6.5.2.3p3, p. 73; PDF p. 85.
const RVALUE_MEMBERS: &str = "
struct A { int n; int x[]; };
struct C { int i; struct S *tab[]; };
struct S { struct C c; };
static struct A make(int n) { struct A a = { n }; return a; }
static void touch(struct S *x) {
    if (x) { touch(((void)1, x->c).tab[0]); ((void)1, x->c).tab[0] = 0; }
}
int main(void) {
    struct A a = { 3 }, b = { 5 };
    struct A *p = &b;
    if (((void)0, a).x == 0 || make(7).x == 0 || (*p = a).x == 0) return 1;
    if (((void)0, a).n != 3 || make(7).n != 7 || p->n != 3) return 2;
    touch(0);
    return 0;
}
";

#[test]
fn flexible_array_members_of_rvalues_decay_in_all_stages() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for (optimize, profile) in STAGES {
            let actual = with_module(RVALUE_MEMBERS, target, optimize, profile, interpret);
            assert_eq!(actual.0, 0, "{target:?} {optimize} {profile:?}");
        }
    }
}

/// GCC 14: a string initializes the flexible array member of a structure
/// that is a member of a static object (gcc.c-torture/execute/pr28865.c is
/// `b` and `c`), inside the object where it fits and past its end where it
/// does not; `sizeof` stays the type's. The values are those `gcc` 14.4
/// gives; Clang refuses the initializers.
const NESTED: &str = r#"
int memcmp(const void *, const void *, __SIZE_TYPE__);
struct A { int a; char b[]; };
union B { struct A a; char b[sizeof(struct A) + 31]; };
union B b = { { 1, "123456789012345678901234567890" } };
union B c = { { 2, "123456789012345678901234567890" } };
union C { struct A a; int x; };
union C past = { { 3, "0123456789" } };
int after_past = 0x55aa55aa;
union D { int x; struct A a; };
union D designated = { .a = { 4, "xyz" } };
struct N { int n; struct A a; };
struct N last = { 5, { 6, "nested" } };
struct W { int w; union B u; };
static struct W wrapped = { 7, { { 8, "wrapped-and-longer-than-the-union-member-of-36-bytes" } } };
union B elided = { 9, "elided" };
union B empty = { { 10, "" } };
static int local(void) { static union C s = { { 11, "static-local" } }; return s.a.a + s.a.b[11]; }
int main(void) {
    if (b.a.a != 1 || c.a.a != 2) return 1;
    if (memcmp(b.a.b, "123456789012345678901234567890", 31)) return 2;
    if (memcmp(c.b + 4, "123456789012345678901234567890", 31)) return 3;
    if (past.a.a != 3 || memcmp(past.a.b, "0123456789", 11) || after_past != 0x55aa55aa) return 4;
    if (designated.a.a != 4 || memcmp(designated.a.b, "xyz", 4)) return 5;
    if (last.n != 5 || last.a.a != 6 || memcmp(last.a.b, "nested", 7)) return 6;
    if (wrapped.w != 7 || wrapped.u.a.a != 8) return 7;
    if (memcmp(wrapped.u.a.b, "wrapped-and-longer-than-the-union-member-of-36-bytes", 53)) return 8;
    if (elided.a.a != 9 || memcmp(elided.a.b, "elided", 7) || empty.a.a != 10 || empty.a.b[0]) return 9;
    if (local() != 11 + 'l') return 10;
    if (sizeof b != 36 || sizeof past != 4 || sizeof last != 8 || sizeof wrapped != 40) return 11;
    return 0;
}
"#;

/// GCC 14: a later initializer that replaces the structure, or selects
/// another union member, discards the string (C99 §6.7.8p17 and p19), and
/// a string written after it stands where its own member begins. A union a
/// copy initialized has the member its value selects, which the string's
/// selection replaces unless it is the same (`copied`). The values and the
/// emitted bytes are those of `gcc` 14.2.
const OVERRIDDEN: &str = r#"
int memcmp(const void *, const void *, __SIZE_TYPE__);
struct A { int n; char s[]; };
union U { struct A a; int n; };
union V { struct A a; unsigned char bytes[16]; };
union P { struct A a; struct { int pad; struct A a; } b; };
union U other = { .a = { 1, "abcdef" }, .n = 2 };
int after_other = 0x55aa55aa;
union V again = { .a = { 1, "abcdef" }, .a = { 2 } };
union U back = { .a = { 1, "abcdef" }, .n = 2, .a = { 3, "xy" } };
union P moved = { .a = { 1, "abcdef" }, .b = { 2, { 3, "x" } } };
union P moved_back = { .b = { 2, { 3, "abcdef" } }, .a = { 1, "x" } };
union U shorter = { .a.s = "abcdef", .a.s = "x" };
union U kept = { .a = { 1, "abcdef" }, .a.n = 9 };
union V braced = { { 4, { "abc" } } };
union U designated = { .a.s = { "abcdef" } };
union I { struct A a; int n; char reserve[16]; };
struct O { union I i; };
struct O copied = { .i = (union I){ .n = 11 }, .i.a.s = "abc" };
struct O copied_same = { .i = (union I){ .a = { 5 } }, .i.a.s = "abc" };
struct O copied_cast = { .i = (union I)11, .i.a.s = "abc" };
int main(void) {
    if (other.n != 2 || after_other != 0x55aa55aa) return 1;
    for (int i = 0; i < 16; i++) if (again.bytes[i] != (i == 0 ? 2 : 0)) return 2;
    if (back.a.n != 3 || memcmp(back.a.s, "xy", 3)) return 3;
    if (moved.b.pad != 2 || moved.b.a.n != 3 || memcmp(moved.b.a.s, "x", 2)) return 4;
    if (moved_back.a.n != 1 || memcmp(moved_back.a.s, "x\0\0", 4)) return 5;
    if (shorter.a.n || memcmp(shorter.a.s, "x", 2)) return 6;
    if (kept.a.n != 9 || memcmp(kept.a.s, "abcdef", 7)) return 7;
    if (braced.a.n != 4 || memcmp(braced.a.s, "abc", 4) || braced.bytes[8]) return 8;
    if (designated.a.n || memcmp(designated.a.s, "abcdef", 7)) return 9;
    if (copied.i.a.n || memcmp(copied.i.a.s, "abc", 4) || copied.i.reserve[8]) return 10;
    if (copied_same.i.a.n != 5 || memcmp(copied_same.i.a.s, "abc", 4)) return 11;
    if (copied_cast.i.a.n || memcmp(copied_cast.i.a.s, "abc", 4)) return 12;
    return 0;
}
"#;

/// A pointer into a flexible array member of a declared object is bounded
/// by the object in every `__builtin_object_size` and
/// `__builtin_dynamic_object_size` mode: the object's own member by its
/// storage through the initializer's elements, as in GCC and Clang, and,
/// under GCC's rules, a member nested in it by the object's type, past which
/// GCC emits a longer string (`past`), and which it drops below a member
/// of no size (`zero`, whose nested member begins where the object's last
/// member does). A row of the object's own member is bounded by the object
/// too (`rows`), an element of a row by the row. Clang keeps the member's
/// declared size, none, for mode 3. The values are those of GCC 13 at `-O2` and
/// of Clang 23; GCC at `-O0` answers a runtime offset's subobject modes as
/// unknown.
/// GNU extension: GCC manual, "Object Size Checking".
const OBJECT_SIZES: &str = r#"
struct A { int n; char s[]; };
struct B { int n; char c; char s[]; };
union U { struct A a; char reserve[16]; };
struct A own = { 1, "abcdef" };
struct B padded = { 1, 'c', "a" };
struct A none;
#ifdef __clang__
#define MODE3(size) 0
#else
#define MODE3(size) (size)
union U nested = { .a = { 1, "abc" } };
union L { struct A a; char reserve[6]; } past = { .a = { 1, "abcdefghij" } };
struct Z { char z[0]; char a[]; };
struct ZO { char h; struct Z s; } zero = { .h = 1, .s.a = "abc" };
struct Rows { int h; char a[][4]; } rows = { 1, { "ABC", "DEF", "GHI" } }, row = { 1, { "ABC" } };
#endif
#define SIZES(e, size) (__builtin_object_size(e, 0) == (size) && __builtin_object_size(e, 1) == (size) \
    && __builtin_object_size(e, 2) == (size) && __builtin_object_size(e, 3) == MODE3(size))
#define DYNAMIC(e, size) (__builtin_dynamic_object_size(e, 0) == (size) \
    && __builtin_dynamic_object_size(e, 1) == (size) && __builtin_dynamic_object_size(e, 2) == (size) \
    && __builtin_dynamic_object_size(e, 3) == MODE3(size))
#define BOTH(e, size) (SIZES(e, size) && DYNAMIC(e, size))
int main(void) {
    volatile int two = 2;
    int i = two;
    union U local;
    if (!BOTH(own.s, 7) || !BOTH(&own.s[1], 6) || !DYNAMIC(own.s + i, 5)) return 1;
    if (!BOTH(padded.s, 3) || !BOTH(none.s, 0)) return 2;
    if (!BOTH(local.a.s, 12) || !DYNAMIC(local.a.s + i, 10)) return 3;
    if (__builtin_object_size(&local.a, 1) != 4 || __builtin_object_size(&local.a, 0) != 16) return 4;
    if (__builtin_object_size(&own, 0) != 11 || __builtin_object_size(&own, 3) != 11) return 5;
#ifndef __clang__
    if (!BOTH(nested.a.s, 12) || !DYNAMIC(nested.a.s + i, 10) || !BOTH(past.a.s, 4)) return 6;
    if (!BOTH(zero.s.a, 0) || !BOTH((char *)&zero, 1) || sizeof zero != 1) return 7;
    if (!BOTH(rows.a[1], 8) || !BOTH(rows.a[0], 12) || !BOTH(row.a[1], 0)) return 8;
    if (__builtin_object_size(&rows.a[1][1], 1) != 3 || __builtin_object_size(&rows.a[1][1], 0) != 7)
        return 9;
#endif
    return 0;
}
"#;

#[test]
fn flexible_array_members_bound_object_sizes_by_their_object_in_all_stages() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for identity in [CompilerIdentity::Gcc, CompilerIdentity::Clang] {
            // GCC answers a runtime offset's subobject modes only when
            // optimizing, which the sizes assume in every stage.
            let configuration = CompilerConfiguration::default()
                .with_target(target)
                .with_compiler_identity(identity)
                .with_optimization((true, false));
            for (optimize, profile) in STAGES {
                let actual = with_configured_module(
                    OBJECT_SIZES,
                    target,
                    optimize,
                    profile,
                    configuration,
                    interpret,
                );
                assert_eq!(
                    actual.0, 0,
                    "{target:?} {identity:?} {optimize} {profile:?}"
                );
            }
        }
    }
}

fn gcc(target: Target) -> CompilerConfiguration {
    CompilerConfiguration::default()
        .with_target(target)
        .with_compiler_identity(CompilerIdentity::Gcc)
}

#[test]
fn gcc_nested_flexible_array_strings_extend_static_objects_in_all_stages() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for (optimize, profile) in STAGES {
            let actual =
                with_configured_module(NESTED, target, optimize, profile, gcc(target), interpret);
            assert_eq!(actual.0, 0, "{target:?} {optimize} {profile:?}");
        }
        with_configured_module(
            NESTED,
            target,
            false,
            Profile::PreAbi,
            gcc(target),
            |module, _| {
                let size = |name: &str| {
                    module
                        .globals()
                        .find(|(_, global)| global.name == name)
                        .map(|(_, global)| global.size)
                };
                // The union holds `b` and `c`; the others end with their
                // strings, where GCC emits the bytes past the symbol's size.
                assert_eq!(size("b"), Some(36), "{module}");
                assert_eq!(size("c"), Some(36), "{module}");
                assert_eq!(size("past"), Some(15), "{module}");
                assert_eq!(size("designated"), Some(8), "{module}");
                assert_eq!(size("last"), Some(15), "{module}");
                assert_eq!(size("elided"), Some(36), "{module}");
                assert_eq!(size("empty"), Some(36), "{module}");
            },
        );
    }
}

#[test]
fn gcc_overridden_nested_flexible_array_strings_leave_the_last_initializer() {
    for target in [Target::LinuxGnu, Target::WindowsGnu, Target::WindowsMsvc] {
        for (optimize, profile) in STAGES {
            let actual = with_configured_module(
                OVERRIDDEN,
                target,
                optimize,
                profile,
                gcc(target),
                interpret,
            );
            assert_eq!(actual.0, 0, "{target:?} {optimize} {profile:?}");
        }
        with_configured_module(
            OVERRIDDEN,
            target,
            false,
            Profile::PreAbi,
            gcc(target),
            |module, _| {
                let size = |name: &str| {
                    module
                        .globals()
                        .find(|(_, global)| global.name == name)
                        .map(|(_, global)| global.size)
                };
                // A replaced string leaves the object its type's size; one
                // written afterwards ends it.
                assert_eq!(size("other"), Some(4), "{module}");
                assert_eq!(size("again"), Some(16), "{module}");
                assert_eq!(size("back"), Some(7), "{module}");
                assert_eq!(size("moved"), Some(10), "{module}");
                assert_eq!(size("moved_back"), Some(8), "{module}");
                assert_eq!(size("shorter"), Some(6), "{module}");
                assert_eq!(size("kept"), Some(11), "{module}");
                assert_eq!(size("braced"), Some(16), "{module}");
                assert_eq!(size("designated"), Some(11), "{module}");
                assert_eq!(size("copied"), Some(16), "{module}");
            },
        );
    }
}

#[test]
fn gcc_nested_flexible_array_strings_match_native_execution() {
    let Some(target) = host() else { return };
    let _toolchain = Toolchain::bundled(target).expect("the bundled LLVM toolchain");
    let directory = TempDir::new("nested-flexible-initializers");
    for (name, source) in [
        ("nested", NESTED),
        ("overridden", OVERRIDDEN),
        ("object-sizes", OBJECT_SIZES),
    ] {
        for arm in ARMS {
            let executable = directory.join(format!("{name}-flexible-{}.exe", arm.name));
            with_configured_module(
                source,
                target,
                arm.bcc,
                Profile::PostAbi,
                gcc(target).with_optimization((true, false)),
                |module, _| {
                    compile_module(
                        module,
                        &executable,
                        LlvmOptions {
                            opt: Some(arm.opt),
                            disable_llvm_passes: arm.disable_llvm_passes,
                            target,
                            kind: OutputKind::Executable,
                            code: crate::target::CodeOptions::default(),
                            fast_math_runtime: false,
                        },
                    )
                    .unwrap();
                },
            );
            assert_eq!(run_native(&executable).0, 0, "{name} {}", arm.name);
        }
    }
}
