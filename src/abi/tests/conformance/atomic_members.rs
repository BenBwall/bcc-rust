//! Records with `_Atomic` members, and atomic complex values, on System V.
//! Clang's `X86_64ABIInfo::classify` has no case for an atomic type, so it
//! leaves such an eightbyte MEMORY: a record with an atomic member at any
//! depth (an array element, a nested record, a union member) is passed on
//! the stack and returned through a hidden pointer, and so is an
//! `_Atomic(_Complex T)` parameter or result, while an atomic scalar
//! travels as its value type. GCC classifies the value types, so under the
//! GCC identity the same records travel in registers. Found by the
//! 2026-12-16 conformance campaign's ABI exchange, where a Clang caller
//! read the result of `struct { _Atomic(int) v; } f(void)` from `%rax`
//! after bcc's callee had stored it through the hidden pointer it never
//! used.
use super::*;
use crate::configuration::{
    CompilerConfiguration,
    CompilerIdentity,
};

/// A 16-byte atomic complex value, which only the signature test lowers:
/// exchanging one would need libatomic on both sides.
const WIDE_COMPLEX: &str =
    "_Atomic(_Complex double) b_cd(_Atomic(_Complex double) z) { return z * 2; }\n";

/// The types both sides share.
const TYPES: &str = "\
struct A { _Atomic(int) v; };
struct N { struct A a; int b; };
struct AR { _Atomic(int) v[2]; };
struct D { _Atomic(double) d; };
union U { _Atomic(int) a; int b; };
";

/// Callees on one side, written once with `X_` for the side's prefix.
const CALLEES: &str = "\
struct A X_a(struct A x, int k) { struct A r; r.v = x.v + k; return r; }
struct N X_n(struct N x) { struct N r; r.a.v = x.b; r.b = x.a.v; return r; }
struct AR X_ar(int k, struct AR x) { struct AR r; r.v[0] = x.v[1] + k; r.v[1] = x.v[0]; return r; }
struct D X_d(struct D x) { struct D r; r.d = x.d * 2; return r; }
union U X_u(union U x) { union U r; r.a = x.a + 1; return r; }
_Atomic(_Complex float) X_cf(_Atomic(_Complex float) z, float k) { return z + k; }
int X_scalar(_Atomic(int) i, _Atomic(double) d) { return i + (int)d; }
int X_v(int n, ...) {
  __builtin_va_list ap;
  __builtin_va_start(ap, n);
  int sum = 0;
  for (int i = 0; i < n; i++) {
    struct A a = __builtin_va_arg(ap, struct A);
    struct N b = __builtin_va_arg(ap, struct N);
    sum += a.v * 100 + b.a.v * 10 + b.b;
  }
  __builtin_va_end(ap);
  return sum;
}
";

/// The calls one side makes of the other's callees (prefix `Y_`), which
/// return 0 or the number of the first failed check.
const CALLS: &str = "\
int Y_calls(void) {
  struct A a; a.v = 40;
  if (Y_a(a, 2).v != 42) return 1;
  struct N n; n.a.v = 3; n.b = 4;
  struct N m = Y_n(n);
  if (m.a.v != 4 || m.b != 3) return 2;
  struct AR r; r.v[0] = 5; r.v[1] = 6;
  struct AR s = Y_ar(10, r);
  if (s.v[0] != 16 || s.v[1] != 5) return 3;
  struct D d; d.d = 1.25;
  if (Y_d(d).d != 2.5) return 4;
  union U u; u.a = 8;
  if (Y_u(u).a != 9) return 5;
  _Atomic(_Complex float) f = 0.5f + 0.25if;
  _Atomic(_Complex float) h = Y_cf(f, 1.0f);
  _Complex float g = h;
  if (__real__ g != 1.5f || __imag__ g != 0.25f) return 7;
  if (Y_scalar(7, 3.0) != 10) return 8;
  if (Y_v(2, a, n, a, n) != 2 * (4000 + 34)) return 9;
  return 0;
}
";

/// Declarations of the other side's callees, with `Y_` for its prefix.
const DECLARATIONS: &str = "\
struct A Y_a(struct A x, int k);
struct N Y_n(struct N x);
struct AR Y_ar(int k, struct AR x);
struct D Y_d(struct D x);
union U Y_u(union U x);
_Atomic(_Complex float) Y_cf(_Atomic(_Complex float) z, float k);
int Y_scalar(_Atomic(int) i, _Atomic(double) d);
int Y_v(int n, ...);
";

fn side(text: &str, own: &str, other: &str) -> String {
    text.replace("X_", own).replace("Y_", other)
}

/// The bcc and Clang sources; the Clang side's `main` runs the calls in
/// both directions.
fn sources() -> (String, String) {
    let bcc = format!(
        "{TYPES}{}{}{}",
        side(CALLEES, "b_", "c_"),
        side(DECLARATIONS, "b_", "c_"),
        side(CALLS, "b_", "c_"),
    );
    let clang = format!(
        "{TYPES}{}{}{}int c_calls(void);\nint main(void) {{\n  int status = c_calls();\n  if \
         (status) return 10 + status;\n  if ((status = b_calls())) return 20 + status;\n  return \
         0;\n}}\n",
        side(CALLEES, "c_", "b_"),
        side(DECLARATIONS, "c_", "b_"),
        side(CALLS, "c_", "b_"),
    );
    (bcc, clang)
}

/// The post-ABI signature line of `@name` in `module`.
fn function_line(module: &Module<'_>, name: &str) -> String {
    let text = module.to_string();
    text.lines()
        .find(|line| line.starts_with(&format!("function @{name}(")))
        .unwrap_or_else(|| panic!("no @{name}\n{text}"))
        .to_string()
}

/// The System V signatures Clang 23.1.5 gives these functions (`clang -S
/// -emit-llvm`): every record with an atomic member and both atomic complex
/// values in memory, the atomic scalars in registers. Under the GCC identity,
/// as GCC 13.3 passes them, the records and complex values travel in
/// registers.
#[test]
fn atomic_members_put_records_in_memory_under_clang_rules_only() {
    let (bcc, _) = sources();
    let bcc = format!("{bcc}{WIDE_COMPLEX}");
    for identity in [CompilerIdentity::Clang, CompilerIdentity::Gcc] {
        let configuration = CompilerConfiguration::default()
            .with_target(Target::LinuxGnu)
            .with_compiler_identity(identity);
        let tu = Bump::new();
        let arena = Bump::new();
        let mut module = lower_c_with(&tu, &arena, &bcc, configuration);
        lower_abi(&mut module, Target::LinuxGnu, &Bump::new()).unwrap();
        assert_verified(&module, Profile::PostAbi, &module.to_string());
        let clang = identity == CompilerIdentity::Clang;
        for name in ["b_a", "b_n", "b_ar", "b_d", "b_u", "b_cd", "b_cf"] {
            let line = function_line(&module, name);
            assert_eq!(
                line.contains("sret"),
                clang,
                "{identity:?} {line}\n{module}"
            );
            assert_eq!(
                line.contains("byval"),
                clang,
                "{identity:?} {line}\n{module}"
            );
        }
        let scalar = function_line(&module, "b_scalar");
        assert!(scalar.contains("(i32 noundef, f64 noundef)"), "{scalar}");
    }
}

#[test]
fn atomic_member_records_cross_between_bcc_and_clang() {
    let (bcc, clang) = sources();
    for optimized in [false, true] {
        let tu = Bump::new();
        let arena = Bump::new();
        let mut module = lower_c(&tu, &arena, &bcc, Target::LinuxGnu);
        if optimized {
            _ = optimize(&mut module, &OptimizerOptions::default(), &Bump::new());
        }
        lower_abi(&mut module, Target::LinuxGnu, &Bump::new()).unwrap();
        assert_verified(&module, Profile::PostAbi, &module.to_string());
        assert_conforms_with(
            "atomic-members",
            Target::LinuxGnu,
            Runtime::Library,
            &module,
            &clang,
        );
        assert_native_conforms_with(
            "atomic-members-native",
            Target::LinuxGnu,
            Runtime::Library,
            &module,
            &clang,
        );
    }
}
