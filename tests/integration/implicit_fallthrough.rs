//! `-Wimplicit-fallthrough` against the compilers bcc mimics: the bundled
//! Clang, and GCC 14 where the host has it (`gcc-14`, or a `gcc` of that
//! version). Each case is the code between `case 1:` and `case 2:` of a
//! `switch`, so that only it decides what the second label says. What GCC
//! 14.2 says of the GCC cases is also pinned in
//! `tests/fixtures/fallthrough/gcc-14.expected`, which bcc is held to on every
//! host and GCC 14 wherever it runs (`BLESS=1` rewrites it from GCC 14).
//! bcc's GCC identity warns only where its model of GCC is certain, so it
//! may say less than GCC, never more: the cases where it does are listed in
//! `tests/fixtures/fallthrough/gcc-14.misses`, which `BLESS=1` rewrites too.

#[cfg(test)]
#[expect(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "The process harness owns source strings, flags, and captured output."
)]
mod tests {
    use std::{
        collections::HashMap,
        fmt::Write as _,
        fs,
        io::Write,
        path::PathBuf,
        process::{
            Command,
            Stdio,
        },
        sync::atomic::{
            AtomicUsize,
            Ordering,
        },
    };

    const DECLARATIONS: &str = "void g(int); int h(void); extern int c, d, *p, a[4]; extern \
                                struct { int m; } s; _Noreturn void die(void); void ab(void) \
                                __attribute__((noreturn)); void abort(void); void exit(int); void \
                                cleanup(int *); enum { E0, E1 }; _Noreturn int dies(void);\n";

    /// Cases neither compiler rejects, which one unit can hold together.
    const CASES: &[&str] = &[
        "g(1);",
        "g(1); break;",
        ";",
        "{}",
        "c = 1;",
        "c++;",
        "{ g(1); }",
        "{ g(1); { g(2); } }",
        "{ int y = 1; g(y); }",
        "return;",
        "goto out;",
        "die();",
        "ab();",
        "__builtin_unreachable();",
        "__builtin_trap();",
        "abort();",
        "exit(1);",
        "if (c) g(1);",
        "if (c) g(1); else g(2);",
        "if (c) return;",
        "if (c) return; else return;",
        "if (c) g(1); else return;",
        "if (c) return; else g(2);",
        "if (c) break;",
        "if (c) break; else break;",
        "if (c) g(1); else break;",
        "if (c) goto out;",
        "if (c) die();",
        "if (c) {}",
        "if (c) ; else g(2);",
        "if (c) {} else {}",
        "if (c) { g(1); } else { g(2); }",
        "if (c) { if (d) return; else return; } else return;",
        "if (c) { if (d) g(1); }",
        "if (c && d) g(1);",
        "if (c || d) return;",
        "if (c || d) g(1); else return;",
        "if (c && d) return; else g(1);",
        "if (c && d || h()) g(1);",
        "if (!c) g(1);",
        "if (c > 1) g(1);",
        "if ((c)) g(1);",
        "if (h()) g(1);",
        "if (0) g(1);",
        "if (1) g(1);",
        "if (0) g(1); else g(2);",
        "if (1) g(1); else g(2);",
        "if (1) return;",
        "if (0) return;",
        "if (1) return; else g(2);",
        "if (0) return; else g(2);",
        "if (0) g(1); else return;",
        "if (1) g(1); else return;",
        "if (1) {} else return;",
        "if (0) {} else return;",
        "if (0) {} else g(1);",
        "if (c) { g(1); } else if (d) { g(2); } else return;",
        "if (c) return; else if (d) return;",
        "while (c) g(1);",
        "while (c) { g(1); }",
        "while (c) return;",
        "while (c) { if (d) break; g(1); }",
        "while (1) g(1);",
        "while (1) { if (d) break; }",
        "while (1) { if (d) return; }",
        "while (0) g(1);",
        "while (0) return;",
        "for (;;) g(1);",
        "for (;;) { if (d) break; }",
        "for (;c;) g(1);",
        "for (;c;) return;",
        "for (;0;) g(1);",
        "for (int i = 0; i < 3; i++) g(i);",
        "for (c = 0; c < 3; c++) g(c);",
        "do { g(1); } while (c);",
        "do { g(1); } while (0);",
        "do { g(1); } while (1);",
        "do { return; } while (c);",
        "do { return; } while (0);",
        "do { break; } while (1);",
        "do { if (c) break; } while (1);",
        "do { if (c) continue; g(1); } while (0);",
        "switch (c) { case 1: return; }",
        "switch (c) { case 1: return; default: return; }",
        "switch (c) { case 1: return; default: break; }",
        "switch (c) { case 1: g(1); }",
        "switch (c) { case 1: g(1); break; }",
        "switch (c) { default: g(1); }",
        "switch (c) { case 1: break; default: return; }",
        "switch (c) { }",
        "switch (c) { case 1: g(1); case 2: g(2); }",
        "switch (c) { case 1: g(1); __attribute__((fallthrough)); case 2: g(2); }",
        "switch (c) { case 1: g(1); __attribute__((fallthrough)); default: break; }",
        "g(1); l1: ;",
        "g(1); goto l2; l2: ;",
        "goto l3; l3: ;",
        "return; l4: ;",
        "g(1); l5:",
        "return; l6:",
        "return; l7: g(1);",
        "g(1); l8: g(2);",
        "c ? g(1) : g(2);",
        "c && h();",
        "c || h();",
        "g(1), g(2);",
        "g(1), c = 2;",
        "c = h();",
        "c += 1;",
        "--c;",
        "(void)h();",
        "(g(1));",
        "*p = 1;",
        "a[1] = 2;",
        "s.m = 3;",
        "c = d = 1;",
        "c ? die() : g(2);",
        "c ? die() : die();",
        "({ g(1); });",
        "({ return; });",
        "__attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough));",
        "g(1); __attribute__((__fallthrough__));",
        "g(1); [[fallthrough]];",
        "g(1); [[__fallthrough__]];",
        "g(1); [[gnu::fallthrough]];",
        "g(1); [[gnu::__fallthrough__]];",
        "{ g(1); __attribute__((fallthrough)); }",
        "{ g(1); __attribute__((fallthrough)); } ;",
        "{ g(1); __attribute__((fallthrough)); } {}",
        "{ int y = 1; g(y); __attribute__((fallthrough)); }",
        "if (c) { g(1); __attribute__((fallthrough)); }",
        "if (c) { g(1); __attribute__((fallthrough)); } else g(2);",
        "if (c) { g(1); __attribute__((fallthrough)); } else { g(2); \
         __attribute__((fallthrough)); }",
        "if (c) { __attribute__((fallthrough)); } else return;",
        "if (c) return; else { __attribute__((fallthrough)); }",
        "if (c) __attribute__((fallthrough));",
        "if (1) { __attribute__((fallthrough)); }",
        "g(1); __attribute__((fallthrough)); ;",
        "g(1); __attribute__((fallthrough)); {}",
        "g(1); __attribute__((fallthrough)); l10: ;",
        "return; __attribute__((fallthrough));",
        "break; g(1); __attribute__((fallthrough));",
        "g(1); break; case 3: break;",
        "g(1); case 3: break;",
        "g(1); case 3: case 4: break;",
        "g(1); case 3: return;",
        "g(1); case 3: goto out;",
        "g(1); case 3: while (c) g(3);",
        "g(1); case 3: ; break;",
        "g(1); case 3: { break; }",
        "g(1); default: break;",
        "if (c) { g(1); return; }",
        "if (c) { return; g(1); }",
        "{ g(1); return; }",
        "{ { return; } }",
        "g(1); {}",
        "g(1); if (c) {}",
        "h();",
        "static int y = 1;",
        "do { g(0); case 3: g(3); case 4: g(4); } while (--c);",
        "if (c) { case 3: g(3); } else { g(4); case 4: g(5); }",
        "{ g(1); { case 3: g(3); } case 4: g(4); }",
        "while (c) { g(1); break; case 3: g(3); }",
        "g(1); case 3: do { ; } while (0); break;",
        "g(1); case 3: ;",
        "c = ({ switch (d) { case 0: g(0); case 1: g(1); } 0; });",
        "g(({ switch (d) { case 0: g(0); case 1: g(1); } 0; }));",
        "c = ({ switch (d) { case 0: g(0); __attribute__((fallthrough)); case 1: g(1); } 0; });",
        // Clang offers only `break;` where the blocks after the label hold
        // nothing up to one, here past the end of the inner `switch`.
        "{ switch (c) { case 3: g(3); default: {} } break; }",
        "{ switch (c) { case 3: g(3); default: {} } g(1); }",
    ];

    /// Cases about what GCC's front end folds and what its scopes end in,
    /// which Clang's graph answers its own way.
    const GCC_CASES: &[&str] = &[
        "1 ? die() : g(2);",
        "0 ? die() : g(2);",
        "1 ? g(1) : die();",
        "0 ? g(1) : die();",
        "1 && (die(), 1);",
        "0 && (die(), 1);",
        "1 || (die(), 1);",
        "0 || (die(), 1);",
        "(1 ? die() : g(2));",
        "E1 ? die() : g(2);",
        "E0 ? die() : g(2);",
        "sizeof(int) ? die() : g(2);",
        "(1 == 1) ? die() : g(2);",
        "!1 ? die() : g(2);",
        "1.0 ? die() : g(2);",
        "\"s\" ? die() : g(2);",
        "&c ? die() : g(2);",
        "__builtin_expect(1, 1) ? die() : g(2);",
        "__builtin_constant_p(1) ? die() : g(2);",
        "__builtin_constant_p(c) ? die() : g(2);",
        "(1 || c) ? die() : g(2);",
        "(c || 1) ? die() : g(2);",
        "(1 && c) ? die() : g(2);",
        "(c && 0) ? die() : g(2);",
        "c ? 1 ? die() : g(1) : die();",
        "1 ? c ? die() : g(1) : g(2);",
        "1 ? c++ : d;",
        "0 ? c++ : d;",
        "1 && c++;",
        "0 || h();",
        "h() || 1;",
        "c && 0;",
        "if (E1) die();",
        "if (sizeof(int)) die();",
        "if (1 || c) die();",
        "if (c || 1) die();",
        "if (1 && c) die();",
        "if (0 && c) g(1); else die();",
        "if (!0) die();",
        "if (1.0) die();",
        "while (E1) g(1);",
        "while (1 == 0) g(1);",
        "while (1 || c) g(1);",
        "do { g(1); } while (E0);",
        "do { g(1); } while (1 == 1);",
        "for (;E1;) g(1);",
        "for (;E0;) g(1);",
        "(1 ? die : ab)();",
        "(c ? die : ab)();",
        "__builtin_exit(1);",
        "{ int z[2]; }",
        "{ int z[c]; }",
        "{ int z[c]; g(1); }",
        "{ int z[c]; return; }",
        "{ int z[3] = { 1 }; }",
        "{ struct { int m; } z; }",
        "{ typedef int Z[c]; }",
        "{ typedef int Z[c]; g(1); }",
        "{ int (*z)[c]; }",
        "{ int z __attribute__((cleanup(cleanup))); }",
        "{ int z __attribute__((cleanup(cleanup))); g(1); }",
        "{ int z __attribute__((cleanup(cleanup))) = 0; g(z); }",
        "{ int z __attribute__((cleanup(cleanup))); return; }",
        "{ int z __attribute__((cleanup(cleanup))); __attribute__((fallthrough)); }",
        "{ g(0); int z __attribute__((cleanup(cleanup))); g(1); }",
        "{ { int z __attribute__((cleanup(cleanup))); g(1); } g(2); }",
        "int z __attribute__((cleanup(cleanup))); g(1);",
        "for (int i = 0, n[2]; i < 1; i++) g(1);",
        "({ int z[2]; });",
        "g(({ g(1); __attribute__((fallthrough)); 0; }));",
        "c = ({ __attribute__((fallthrough)); 0; });",
        "({ g(1); __attribute__((fallthrough)); });",
        "g(1); __attribute__((fallthrough)); __attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough)); __attribute__((fallthrough)); \
         __attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough)); __attribute__((fallthrough)); \
         __attribute__((fallthrough)); __attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough(1)));",
        "g(1); __attribute__((fallthrough()));",
        // Folding keeps an operand with a side effect beside the constant
        // it leaves (`omit_one_operand`): `h() || 1` is `(h(), 1)`, and the
        // gimplifier evaluates `h()` before a condition that is constant.
        "if (h() || 1) die();",
        "if (h() && 0) g(1); else die();",
        "if ((h(), 1)) die();",
        "if ((h(), 1)) die(); else ;",
        "if (h() ? 1 : 2) die();",
        "if (h() | 1) die();",
        "if (1 | h()) die();",
        "if (c | 1) die();",
        "if (h() * 0) g(1); else die();",
        "if (!(h() && 0)) die();",
        "if (!(h() || 1)) g(1); else die();",
        "if ((c = h()) || 1) die();",
        "if ((h() || 1) && (h() || 1)) die();",
        "if ((h() || 1) && (h() || 1) && c) die();",
        "if ((h() || 1) && c) die();",
        "if (c && (h() || 1)) die();",
        "if ((h() || 1) || c) die();",
        "if (h() || 1 || c) die();",
        "if (h() || 1) die(); else g(2);",
        "while (h() || 1) g(1);",
        "while ((h(), 1)) g(1);",
        "while (c | 1) g(1);",
        "do g(1); while (h() || 1);",
        "(void)(h() || 1);",
        "h() || 1 ? die() : g(2);",
        "(h() && 0) ? g(1) : die();",
        // The last statement of an expression whose value is not used: a
        // call that does not return, unless something after it is read.
        "(void)(dies() * 0);",
        "(void)(dies() + 1);",
        "(void)(dies() + x);",
        "(void)(dies() + c);",
        "(void)(c + dies());",
        "(void)(x + dies());",
        "(void)(dies() - dies());",
        "(void)(dies() * c);",
        "(void)(dies() == 1);",
        "(void)!dies();",
        "(void)-dies();",
        "(void)(long)dies();",
        "dies() + x;",
        "x = dies();",
        "c = dies();",
        "x += dies();",
        "*p = dies();",
        "g(dies());",
        "(void)(dies(), 1);",
        "dies() ? 1 : 2;",
        "dies() ? 1 : 1;",
        "x ? 1 : 2;",
        "(void)(dies() && x);",
        "(void)(x && dies());",
        // Folding takes equal operands of `?:` for one (`operand_equal_p`):
        // constants of one value bit for bit, so `0.0` is not `-0.0` and a
        // NaN only its own payload and sign; names of one object; the same
        // operation on such operands. A conversion to `void` takes the
        // place of a conditional expression.
        "(void)(dies() ? 0.0 : 0.0);",
        "(void)(dies() ? 0.0 : -0.0);",
        "(void)(dies() ? -0.0 : -0.0);",
        "(void)(dies() ? 1.0 : 1.0f);",
        "(void)(dies() ? 0.1 : 0.1f);",
        "(void)(dies() ? 1 : 1.0);",
        "(void)(dies() ? __builtin_nan(\"\") : __builtin_nan(\"\"));",
        "(void)(dies() ? __builtin_nan(\"1\") : __builtin_nan(\"2\"));",
        "(void)(dies() ? __builtin_nan(\"\") : -__builtin_nan(\"\"));",
        "(void)(dies() ? -__builtin_nan(\"\") : -__builtin_nan(\"\"));",
        "(void)(dies() ? __builtin_inff() : __builtin_inf());",
        "(void)(dies() ? 0.0 / 0.0 : 0.0 / 0.0);",
        "(void)(dies() ? (void *)0 : 0);",
        "(void)(dies() ? -1 : 4294967295u);",
        "(void)(dies() ? (unsigned char)255 : -1);",
        "(void)(dies() ? &c : &c);",
        "(void)(dies() ? &c : &d);",
        "(void)(dies() ? \"a\" : \"a\");",
        "(void)(dies() ? \"a\" : \"b\");",
        "(void)(dies() ? c : c);",
        "(void)(dies() ? s.m : s.m);",
        "(void)(dies() ? c + 1 : c + 1);",
        "(void)(dies() ? x + 1 : 1 + x);",
        "(void)(c ? 0.0 : -0.0);",
        "(void)(c == d ? c : c);",
        "(void)(c > 1 ? &d : &d);",
        "(void)(h() | 1 ? __builtin_inf() : 0);",
        "(void)((h(), 1) ? -__builtin_nan(\"\") : d);",
        "dies() ? 1.0 : 1.0;",
        "dies() ? 0.0 : -0.0;",
        // Evaluated for nothing, only a read of memory into a temporary is
        // a statement.
        "(void)-c;",
        "c + 1;",
        "(void)(x + 1);",
        "(void)(long)c;",
        "(void)(double)c;",
        "(void)a[c];",
        "(void)a[x];",
        "(void)*p;",
        "(void)&a[c];",
        "(void)s.m;",
        // A loop's body or step without a side effect is left out.
        "while (0) (void)-c;",
        "while (0) { (void)(c + 1); }",
        "while (0) h();",
        "do (void)-c; while (0);",
        "while (c) (void)-c;",
        "for (; c; (void)-c) g(1);",
    ];

    /// Cases about a `fallthrough` statement in the wrong place, which
    /// Clang rejects, so each is a unit of its own.
    const PLACEMENT_CASES: &[&str] = &[
        "g(1); __attribute__((fallthrough)); g(2);",
        "g(1); __attribute__((fallthrough)); break;",
        "g(1); __attribute__((fallthrough)); __attribute__((fallthrough));",
        "g(1); __attribute__((fallthrough)); l9:",
        "while (c) { __attribute__((fallthrough)); }",
        "while (c) { g(1); __attribute__((fallthrough)); }",
        "do { __attribute__((fallthrough)); } while (c);",
        "do { __attribute__((fallthrough)); } while (0);",
        "for (;c;) { __attribute__((fallthrough)); }",
        "switch (c) { case 1: __attribute__((fallthrough)); }",
        "switch (c) { case 1: g(1); break; default: __attribute__((fallthrough)); }",
        "({ g(1); __attribute__((fallthrough)); });",
        "g(({ g(1); __attribute__((fallthrough)); 0; }));",
        "c = ({ __attribute__((fallthrough)); 0; });",
        "g(1); __attribute__((fallthrough(1)));",
    ];

    /// Forms GCC's parser rejects or warns about in words of its own.
    const CLANG_PLACEMENT_CASES: &[&str] = &[
        // An annotation in an unreachable block that leads into a label
        // annotates the fall, though nothing runs it.
        "{ __builtin_trap(); __attribute__((fallthrough)); } if (c) g(1);",
        "{ return; __attribute__((fallthrough)); } g(1);",
        "{ return; __attribute__((fallthrough)); } break;",
        // A statement expression of straight-line code is in the block
        // around it; one with control flow begins blocks of its own.
        "exit(1); __attribute__((fallthrough)); ({ g(1); });",
        "exit(1); __attribute__((fallthrough)); g(({ g(1); 0; }));",
        "exit(1); __attribute__((fallthrough)); ({ if (c) g(1); });",
        // The block that ends in an `if` statement's condition leads into
        // a branch by the condition's edge, which an `&&` or `||` keeps on
        // one side only.
        "exit(1); __attribute__((fallthrough)); if (c) g(1); else case 3: g(3);",
        "exit(1); __attribute__((fallthrough)); if (c && d) g(1); else case 3: g(3);",
        "exit(1); __attribute__((fallthrough)); if (c || d) g(1); else case 3: g(3);",
        "exit(1); __attribute__((fallthrough)); if (c || d) case 3: g(3);",
        "exit(1); __attribute__((fallthrough)); if (c ? d : h()) g(1); else case 3: g(3);",
        // An edge that a known truth removes leads nowhere.
        "break; __attribute__((fallthrough)); if (1 && c) g(1);",
        "exit(1); __attribute__((fallthrough)); if (0) g(1); else case 3: g(3);",
        "exit(1); __attribute__((fallthrough)); if (1) g(1); else case 3: g(3);",
        "g(1); __attribute__((fallthrough)) int y = 0; g(y);",
        "g(1); int y __attribute__((fallthrough)) = 0; g(y);",
        "g(1); [[gnu::fallthrough(1)]];",
    ];

    /// The comments GCC reads at each level, which Clang ignores.
    const COMMENTS: &[&str] = &[
        "/* FALLTHRU */",
        "/* FALLTHROUGH */",
        "/*FALLTHRU*/",
        "/* fall through */",
        "/* fall-through */",
        "/* fallthrough */",
        "/* Fall Through */",
        "/* Fall through. */",
        "/* Falls through! */",
        "/* FALLS THROUGH */",
        "/* falls through */",
        "/* fall thru */",
        "/* Fallthru */",
        "/* FallThrough */",
        "/* fall Through */",
        "/* FALL through */",
        "/* Fall THROUGH */",
        "/* else fallthrough */",
        "/* Else, fall through */",
        "/* ELSE FALLTHRU */",
        "/* else, Fall through */",
        "/* Else Fallthrough */",
        "/* ELSE fallthrough */",
        "/* intentional fallthrough */",
        "/* intentionally fall through */",
        "/* Intentionally falls through. */",
        "/* INTENTIONALLY FALLTHRU */",
        "/* INTENTIONAL FALL-THROUGH */",
        "/* intentionaly fall through */",
        "/* FALLTHRU - on purpose */",
        "/* fall through -- see above */",
        "/* fallthrough. - * star */",
        "/* fall through to the next */",
        "/* this falls through */",
        "/* ...fallthrough... */",
        "/* !fallthru! */",
        "/*-fallthrough*/",
        "/* -fallthrough */",
        "/*@fallthrough@*/",
        "/*@fallthrough*/",
        "/*lint -fallthrough*/",
        "/*lint -fallthrough \t*/",
        "/* lint -fallthrough */",
        "/* no break */",
        "/* fallthough */",
        "/* fall  through */",
        "/* falls  through */",
        "/* fall\tthrough */",
        "/**/",
        "/* FALLTHRU */ /* why */",
        "/* why */ /* FALLTHRU */",
        "/* FALLTHRU */ ;",
        "/* FALLTHRU */ l11:",
        "/* FALLTHRU\n */",
        "// FALLTHRU\n",
        "// fall through\n",
        "//fallthrough\n",
        "// fall through - yes\n",
        "// not this\n",
        "/* FALLTHRU */\n#define UNRELATED 1\n",
        "/* FALLTHRU */\n\n\n",
        "/* FALLT\\\nHRU */",
        "/\\\n* FALLTHRU */",
        "/* FALLTHRU *\\\n/",
        "// FALLT\\\nHRU\n",
        "// FALLTHRU\\\n\n",
        "/* FALLTHRU */\n#\n",
        "/* FALLTHRU */\n#pragma GCC diagnostic push\n",
        "\n#define UNRELATED 1 /* FALLTHRU */\n",
        "\n#if 1\n/* FALLTHRU */\n#endif\n",
        "\n#if 0\n/* FALLTHRU */\nskipped\n#endif\n",
    ];

    /// GCC stores the value of a call assigned to an object it keeps in a
    /// register by the call itself, which does not return; one in memory,
    /// or a converted value, by a statement after it. Its front end keeps
    /// a `break` after an assignment of a converted or atomic value. Each
    /// is the declarations at file scope, those of the function and the
    /// statements of `case 1`.
    const GCC_STORE_CASES: &[(&str, &str, &str)] = &[
        ("enum value { V };", "enum value y;", "y = dies(); break;"),
        ("enum value { V };", "enum value y;", "y = dies();"),
        (
            "enum value { V }; _Noreturn enum value diev(void);",
            "enum value y;",
            "y = diev();",
        ),
        ("", "unsigned y;", "y = dies();"),
        (
            "enum value { V };",
            "unsigned y;",
            "y = (enum value)dies();",
        ),
        ("_Noreturn long diel(void);", "long long y;", "y = diel();"),
        ("_Noreturn void *diep(void);", "int *y;", "y = diep();"),
        ("", "double y;", "y = dies();"),
        ("", "double y;", "y = dies(); break;"),
        ("", "_Bool y;", "y = dies();"),
        ("void use(void *);", "int y; use(&y);", "y = dies(); break;"),
        (
            "void use(void *);",
            "int y;",
            "y = dies(); break; case 3: use(&y);",
        ),
        ("", "int y; (void)sizeof(&y);", "y = dies();"),
        ("", "static int y;", "y = dies(); break;"),
        ("", "volatile int y;", "y = dies();"),
        ("", "_Atomic int y;", "y = dies();"),
        ("", "_Atomic int y;", "y = dies(); break;"),
        ("", "register int y;", "y = dies();"),
        ("", "struct { int m; } y;", "y.m = dies(); break;"),
        ("", "int *y = p;", "*y = dies(); break;"),
        (
            "",
            "int y; __asm__(\"\" : \"=m\"(y));",
            "y = dies(); break;",
        ),
        (
            "",
            "int y; __asm__(\"\" : \"=rm\"(y));",
            "y = dies(); break;",
        ),
        (
            "void cleanup2(int *);",
            "int y __attribute__((cleanup(cleanup2)));",
            "y = dies(); break;",
        ),
        (
            "typedef int v4 __attribute__((vector_size(16))); _Noreturn v4 diev4(void);",
            "v4 y;",
            "y = diev4();",
        ),
        (
            "typedef int v4 __attribute__((vector_size(16))); _Noreturn v4 diev4(void);",
            "v4 y; (void)y[0];",
            "y = diev4(); break;",
        ),
        (
            "_Noreturn _Complex double diec(void);",
            "_Complex double y;",
            "y = diec();",
        ),
        (
            "struct S2 { int m; }; _Noreturn struct S2 dies2(void);",
            "static struct S2 y;",
            "y = dies2(); break;",
        ),
        (
            "struct S0 { }; _Noreturn struct S0 dies0(void);",
            "struct S0 y, z;",
            "y = z = dies0();",
        ),
        ("", "int y, z;", "y = z = dies();"),
        ("", "", "{ int y = dies(); }"),
        ("", "", "{ double y = dies(); }"),
        ("", "", "{ volatile int y = dies(); }"),
        ("", "", "{ _Atomic int y = dies(); }"),
        (
            "void use(void *);",
            "",
            "{ int y = dies(); case 3: use(&y); }",
        ),
        ("void use(void *);", "", "{ int y; use(&y); g(1); }"),
    ];

    /// Units about a comment and the token it marks, which macro
    /// replacement carries: each is a whole file after the declarations,
    /// with `inc.h` holding a comment and a label.
    const COMMENT_UNITS: &[&str] = &[
        "#define CALL g(1);\nvoid t(int x) { switch (x) { case 1: CALL /* FALLTHRU */\n case 2: \
         g(2); } }",
        "#define EMPTY\nvoid t(int x) { switch (x) { case 1: g(1); EMPTY /* FALLTHRU */\n case 2: \
         g(2); } }",
        "#define EMPTY\nvoid t(int x) { switch (x) { case 1: g(1); /* FALLTHRU */ EMPTY\n case 2: \
         g(2); } }",
        "#define WRAP(x) x\nvoid t(int x) { switch (x) { case 1: g(1); WRAP(/* FALLTHRU */ case \
         2:) g(2); } }",
        "#define INNER(x) x\n#define WRAP(x) INNER(x)\nvoid t(int x) { switch (x) { case 1: g(1); \
         WRAP(/* FALLTHRU */ case 2:) g(2); } }",
        "#define LABEL /* FALLTHRU */ case 2:\nvoid t(int x) { switch (x) { case 1: g(1);\n LABEL \
         g(2); } }",
        "#define LABEL case 2:\nvoid t(int x) { switch (x) { case 1: g(1); /* FALLTHRU */\n LABEL \
         g(2); } }",
        "#define LABEL() case 2:\nvoid t(int x) { switch (x) { case 1: g(1); /* FALLTHRU */\n \
         LABEL() g(2); } }",
        "#define C case\n#define WRAP(x) x\nvoid t(int x) { switch (x) { case 1: g(1); WRAP(/* \
         FALLTHRU */ C 2:) g(2); } }",
        "#define PASTE(a, b) a##b\nvoid t(int x) { switch (x) { case 1: g(1); PASTE(/* FALLTHRU \
         */ ca, se) 2: g(2); } }",
        "void t(int x) { switch (x) { case 1: g(1);\n#include \"inc.h\"\n g(2); } }",
        "void t(int x) { switch (x) { case 1: g(1); /* FALLTHRU */\n#include \"label.h\"\n g(2); \
         } }",
        "void t(int x) { switch (x) { case 1: g(1);\n#include \"comment.h\"\n case 2: g(2); } }",
        "void t(int x) { switch (x) { case 1: g(1); /* FALLTHRU */\n lab: case 2: g(2); } }",
        "void t(int x) { switch (x) { case 1: g(1); /* FALLTHRU */\n default: g(2); } }",
        "void t(int x) { switch (x) { case 1: g(1); /* FALLT??/\nHRU */\n case 2: g(2); } }",
    ];

    /// The option sets GCC's level algebra is compared under, each for a
    /// label after a level 3 comment, after any comment, and after none.
    const GCC_OPTION_SETS: &[&[&str]] = &[
        &[],
        &["-Wimplicit-fallthrough"],
        &["-Wextra"],
        &["-Wimplicit-fallthrough=1"],
        &["-Wimplicit-fallthrough=2"],
        &["-Wimplicit-fallthrough=4"],
        &["-Wimplicit-fallthrough=5"],
        &["-Wimplicit-fallthrough=0b1"],
        &["-Wimplicit-fallthrough=0b101"],
        &["-Werror=implicit-fallthrough"],
        &["-Werror=implicit-fallthrough=0"],
        &["-Werror=implicit-fallthrough=1"],
        &["-Werror=implicit-fallthrough=5"],
        &["-Wno-error=implicit-fallthrough=5"],
        &["-Wimplicit-fallthrough=5", "-Wimplicit-fallthrough"],
        &["-Wimplicit-fallthrough", "-Wimplicit-fallthrough=5"],
        &["-Wimplicit-fallthrough=5", "-Wextra"],
        &["-Wextra", "-Wimplicit-fallthrough=1"],
        &["-Wimplicit-fallthrough=0", "-Wextra"],
        &["-Wextra", "-Wno-implicit-fallthrough"],
        &["-Werror=implicit-fallthrough=0", "-Wimplicit-fallthrough"],
        &[
            "-Werror=implicit-fallthrough=5",
            "-Wno-error=implicit-fallthrough",
        ],
        &[
            "-Wimplicit-fallthrough=5",
            "-Werror",
            "-Wno-error=implicit-fallthrough=5",
        ],
        &["-Wimplicit-fallthrough=1", "-Werror=extra"],
        &["-Werror=extra", "-Wno-extra"],
        &["-Wimplicit-fallthrough=2", "-Wno-extra"],
        &["-Wextra", "-w"],
    ];

    /// How GCC lowers a function decides whether it says anything of it:
    /// each is the declarations around a function `f` whose body falls
    /// through, with `%` for that body.
    const GCC_EMISSION_UNITS: &[&str] = &[
        "void f(int x) %",
        "static void f(int x) %",
        "static inline void f(int x) %",
        "static inline void f(int x) %\nvoid call(int x) { f(x); }",
        "static inline void f(int x);\nvoid call(int x) { f(x); }\nstatic inline void f(int x) %",
        "static inline void f(int x) %\nstatic void call(int x) { f(x); }",
        "static inline void f(int x) %\nstatic inline void call(int x) { f(x); }",
        "static inline void f(int x) %\nstatic inline void call(int x) { f(x); }\nvoid top(int x) \
         { call(x); }",
        "static inline void f(int x) %\nvoid (*fp)(int) = f;",
        "static inline void f(int x) %\nint n = sizeof(f(0), 1);",
        "static inline void f(int x) %\nvoid call(int x) { if (0) f(x); }",
        "inline void f(int x) %",
        "inline void f(int x) %\nvoid call(int x) { f(x); }",
        "extern inline void f(int x) %",
        "inline void f(int x) %\nextern void f(int x);",
        "__attribute__((gnu_inline)) inline void f(int x) %",
        "__attribute__((gnu_inline)) extern inline void f(int x) %",
        "__attribute__((always_inline)) static inline void f(int x) %",
        "__attribute__((always_inline)) static inline void f(int x) %\nvoid call(int x) { f(x); }",
        "void outer(int x) { void f(int x) % f(x); }",
        "static inline void a(int x) %\nstatic void s(int x) %\nstatic inline void b(int x) \
         %\nvoid e(int x) { b(x); switch (x) { case 3: g(3); case 4: g(4); } }\nstatic inline \
         void f(int x) { a(x); switch (x) { case 5: g(5); case 6: g(6); } }\nvoid e2(int x) { \
         f(x); }",
    ];

    fn unit(cases: &[&str]) -> String {
        let mut source = String::from(DECLARATIONS);
        for (index, case) in cases.iter().enumerate() {
            writeln!(
                source,
                "void t{index}(int x) {{ switch (x) {{ case 1: {case}\n case 2: g(2); }} out:; }}"
            )
            .unwrap();
        }
        source
    }

    fn bcc(identity: &str, source: &str, flags: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_bcc-rust"))
            .arg(format!("--compiler-identity={identity}"))
            .arg(format!("--diagnostic-format={identity}"))
            .args(flags)
            .args(["--input", source])
            .env("NO_COLOR", "1")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .output()
            .unwrap();
        normalized(&String::from_utf8_lossy(&output.stderr), "<input>")
    }

    fn reference(mut command: Command, source: &str, flags: &[&str]) -> String {
        let mut child = command
            .args(["-x", "c", "-"])
            .args(flags)
            .env("LC_ALL", "C")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        normalized(&String::from_utf8_lossy(&output.stderr), "<stdin>")
    }

    fn clang(source: &str, flags: &[&str]) -> String {
        let executable = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/llvm/bin")
            .join(format!("clang{}", std::env::consts::EXE_SUFFIX));
        let mut command = Command::new(executable);
        _ = command.arg("-fsyntax-only");
        reference(command, source, flags)
    }

    /// GCC 14, whose lowering bcc reproduces: `gcc-14` where the host has
    /// it, or a `gcc` of that version; `None` elsewhere, as where `gcc` is
    /// GCC 13, which reads repeated `fallthrough` statements another way.
    fn gcc() -> Option<Command> {
        ["gcc-14", "gcc"].into_iter().find_map(|name| {
            let version = Command::new(name).arg("-dumpversion").output().ok()?;
            let major = String::from_utf8_lossy(&version.stdout)
                .trim()
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()?;
            (major == 14).then(|| {
                let mut command = Command::new(name);
                _ = command.args(["-S", "-o", "/dev/null"]);
                command
            })
        })
    }

    /// A directory of its own for one unit, removed with its files.
    struct Scratch(PathBuf);

    /// The files beside a unit: a header that begins with a comment and a
    /// label, one that holds the label alone, and one the comment alone.
    const HEADERS: [(&str, &str); 4] = [
        ("inc.h", "/* FALLTHRU */\ncase 2:\n"),
        ("label.h", "case 2:\n"),
        ("comment.h", "/* FALLTHRU */\n"),
        (
            "syscase.h",
            "#pragma GCC system_header\n#define SYSCASE case 2:\n",
        ),
    ];

    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "bcc-implicit-fallthrough-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            for name in ["main.c"].into_iter().chain(HEADERS.map(|(name, _)| name)) {
                drop(fs::remove_file(self.0.join(name)));
            }
            drop(fs::remove_dir(&self.0));
        }
    }

    /// What `command` says of `source` as `main.c` in a directory of its
    /// own, beside [`HEADERS`].
    fn in_directory(mut command: Command, source: &str, flags: &[&str]) -> String {
        let scratch = Scratch::new();
        fs::write(scratch.0.join("main.c"), source).unwrap();
        for (name, text) in HEADERS {
            fs::write(scratch.0.join(name), text).unwrap();
        }
        let output = command
            .args(flags)
            .arg("main.c")
            .current_dir(&scratch.0)
            .env("LC_ALL", "C")
            .env("NO_COLOR", "1")
            .env_remove("CPATH")
            .env_remove("C_INCLUDE_PATH")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        normalized(&String::from_utf8_lossy(&output.stderr), "main.c")
    }

    fn bcc_command(identity: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_bcc-rust"));
        _ = command
            .arg(format!("--compiler-identity={identity}"))
            .arg(format!("--diagnostic-format={identity}"));
        command
    }

    /// The GCC cases: a name for each, its flags and its unit.
    fn gcc_cases() -> Vec<(String, Vec<&'static str>, String)> {
        let body = "{ switch (x) { case 1: g(1); case 2: g(2); } }";
        let mut cases = Vec::new();
        for case in GCC_CASES {
            cases.push((
                format!("case: {case}"),
                vec!["-Wimplicit-fallthrough"],
                unit(&[case]),
            ));
        }
        for (file, function, case) in GCC_STORE_CASES {
            cases.push((
                format!("store: {file} | {function} | {case}"),
                vec!["-Wimplicit-fallthrough"],
                format!(
                    "{DECLARATIONS}{file}\nvoid t(int x) {{ {function} switch (x) {{ case 1: \
                     {case}\n case 2: g(2); }} }}\n"
                ),
            ));
        }
        for unit in COMMENT_UNITS {
            cases.push((
                format!("comment: {}", unit.escape_default()),
                vec!["-Wextra", "-trigraphs"],
                format!("{DECLARATIONS}{unit}\n"),
            ));
        }
        for flags in GCC_OPTION_SETS {
            for (name, comment) in [
                ("a level 3 comment", "/* fall through */"),
                ("any comment", "/* whatever */"),
                ("no comment", ""),
            ] {
                cases.push((
                    format!("options: {} | {name}", flags.join(" ")),
                    flags.to_vec(),
                    unit(&[&format!("g(1); {comment}")]),
                ));
            }
        }
        for unit in GCC_EMISSION_UNITS {
            cases.push((
                format!("emission: {}", unit.escape_default()),
                vec!["-Wimplicit-fallthrough"],
                format!("{DECLARATIONS}{}\n", unit.replace('%', body)),
            ));
        }
        // A label a system header's macro writes: `note: here` is where the
        // macro is invoked.
        cases.push((
            "system header: a macro's label".into(),
            vec!["-Wimplicit-fallthrough"],
            "#include \"syscase.h\"\nvoid g(int);\nvoid f(int x) { switch (x) { case 1: g(1);\n \
             SYSCASE g(2); } }\n"
                .into(),
        ));
        let header = format!("# 1 \"sys.h\" 1 3\nvoid g(int);\nvoid f(int x) {body}\n");
        for flags in [
            vec!["-Wimplicit-fallthrough"],
            vec!["-Wimplicit-fallthrough", "-Wsystem-headers"],
        ] {
            cases.push((
                format!("system header: {}", flags.join(" ")),
                flags,
                header.clone(),
            ));
        }
        let mut pragmas = String::from("void g(int);\n");
        for (index, pragma) in [
            "warning \"-Wimplicit-fallthrough=1\"",
            "warning \"-Wimplicit-fallthrough=5\"",
            "warning \"-Wimplicit-fallthrough\"",
            "ignored \"-Wimplicit-fallthrough=2\"",
            "error \"-Wimplicit-fallthrough=0\"",
        ]
        .iter()
        .enumerate()
        {
            writeln!(
                pragmas,
                "#pragma GCC diagnostic {pragma}\nvoid p{index}(int x) {{ switch (x) {{ case 1: \
                 g(1); /* FALLTHRU */\n case 2: g(2); }} }}"
            )
            .unwrap();
        }
        for flags in [vec![], vec!["-Wextra"], vec!["-Wimplicit-fallthrough=1"]] {
            cases.push((
                format!("pragmas: {}", flags.join(" "))
                    .trim_end()
                    .to_owned(),
                flags,
                pragmas.clone(),
            ));
        }
        // A pragma that names the option sets its value for the whole unit,
        // which GCC reads once the unit has ended.
        for (name, pragmas, flag_sets) in [
            (
                "error =0",
                &["error \"-Wimplicit-fallthrough=0\""][..],
                &[&[][..], &["-Wextra"]][..],
            ),
            (
                "ignored =2, warning =2",
                &[
                    "ignored \"-Wimplicit-fallthrough=2\"",
                    "warning \"-Wimplicit-fallthrough=2\"",
                ],
                &[&[], &["-Wextra"]],
            ),
            (
                "error =0, warning",
                &[
                    "error \"-Wimplicit-fallthrough=0\"",
                    "warning \"-Wimplicit-fallthrough\"",
                ],
                &[&[], &["-Wextra"]],
            ),
            (
                "error =0, warning -Wextra",
                &["error \"-Wimplicit-fallthrough=0\"", "warning \"-Wextra\""],
                &[&[], &["-Wextra"]],
            ),
            (
                "push, error =0, pop",
                &["push", "error \"-Wimplicit-fallthrough=0\"", "pop"],
                &[&["-Wextra"]],
            ),
            (
                "warning -Wextra",
                &["warning \"-Wextra\""],
                &[&[], &["-Wno-implicit-fallthrough"], &["-Wno-extra"]],
            ),
            (
                "warning -Wno-implicit-fallthrough",
                &["warning \"-Wno-implicit-fallthrough\""],
                &[&["-Wextra"]],
            ),
            // GCC reads the value as `integral_argument` does and keeps it
            // in an `int`, checking no range but that one; a value that is
            // no number is an error, and leaves the pragma without effect.
            (
                "error =256",
                &["error \"-Wimplicit-fallthrough=256\""],
                &[&[][..], &["-Wextra"]],
            ),
            (
                "warning =0x3",
                &["warning \"-Wimplicit-fallthrough=0x3\""],
                &[&[]],
            ),
            // `0b` and binary digits too: `=0b0` turns the warning off.
            (
                "warning =0b0",
                &["warning \"-Wimplicit-fallthrough=0b0\""],
                &[&[], &["-Wextra"]],
            ),
            (
                "error =0B101",
                &["error \"-Wimplicit-fallthrough=0B101\""],
                &[&[]],
            ),
            (
                "warning =0b2",
                &["warning \"-Wimplicit-fallthrough=0b2\""],
                &[&[]],
            ),
            (
                "warning =99999999999999999999",
                &["warning \"-Wimplicit-fallthrough=99999999999999999999\""],
                &[&[]],
            ),
            (
                "warning =9223372036854775808",
                &["warning \"-Wimplicit-fallthrough=9223372036854775808\""],
                &[&[], &["-Wextra"]],
            ),
            (
                "warning =-1",
                &["warning \"-Wimplicit-fallthrough=-1\""],
                &[&[], &["-Wextra"]],
            ),
            (
                "warning =2147483648",
                &["warning \"-Wimplicit-fallthrough=2147483648\""],
                &[&[]],
            ),
            (
                "warning =",
                &["warning \"-Wimplicit-fallthrough=\""],
                &[&[]],
            ),
            (
                "ignored =-1",
                &["ignored \"-Wimplicit-fallthrough=-1\""],
                &[&["-Wextra"]],
            ),
        ] {
            let mut source = String::from(
                "void g(int);\nvoid a(int x) { switch (x) { case 1: g(1);\n case 2: g(2); } }\n",
            );
            for pragma in pragmas {
                writeln!(source, "#pragma GCC diagnostic {pragma}").unwrap();
            }
            source.push_str("void b(int x) { switch (x) { case 1: g(1);\n case 2: g(2); } }\n");
            for &flags in flag_sets {
                cases.push((
                    format!("pragma value: {name}: {}", flags.join(" "))
                        .trim_end()
                        .to_owned(),
                    flags.to_vec(),
                    source.clone(),
                ));
            }
        }
        // GCC lowers the symbols it emits in the order of their
        // definitions, each followed by the `static inline` functions it
        // uses.
        let falls = "(int x) { switch (x) { case 1: g(1);\n case 2: g(2); } }\n";
        for (name, unit) in [
            (
                "a use before the definition",
                "static inline void b(int);\nvoid use(void) { b(1); }\nstatic inline void b@void \
                 after@",
            ),
            (
                "an inline definition made external",
                "inline void c@void d@extern void c(int);\n",
            ),
            (
                "an inline definition between two",
                "void d@inline void c@void e@extern void c(int);\n",
            ),
            (
                "a static object's initializer",
                "static inline void b@void d@static void (*p)(int) = b;\nvoid e@",
            ),
            (
                "a chain of uses",
                "static inline void b(int);\nstatic inline void c(int x) { b(x); }\nvoid d(int x) \
                 { c(x); }\nstatic inline void b@void e@",
            ),
            (
                "inline functions of each kind",
                "static inline void a@static inline void b@inline void c@extern void \
                 c(int);\nstatic void d@void use(void) { b(1); }\n",
            ),
        ] {
            cases.push((
                format!("order: {name}"),
                vec!["-Wextra"],
                format!("void g(int);\n{}", unit.replace('@', falls)),
            ));
        }
        cases.push((
            "a label that ends its switch".to_owned(),
            vec!["-Wimplicit-fallthrough"],
            format!(
                "{DECLARATIONS}void t(int x) {{ switch (x) {{ case 1: g(1); case 2: ; }} while \
                 (c) {{ switch (x) {{ default: c = 0; case 2: c = 1; case 0: ; }} }} }}\n"
            ),
        ));
        cases
    }

    /// Whether the diagnostics `ours` are some of `theirs`, in their order:
    /// bcc left a warning out, and added none.
    fn says_less(ours: &str, theirs: &str) -> bool {
        let mut theirs = theirs.lines();
        ours.lines()
            .filter(|line| !line.is_empty())
            .all(|line| theirs.any(|their| their == line))
    }

    /// The diagnostics about falling through, one per line, as
    /// `line:column: severity: words`, after the name of the input, which
    /// each compiler spells its own way; another file's keep its name.
    fn normalized(stderr: &str, file: &str) -> String {
        let prefix = format!("{file}:");
        stderr
            .lines()
            .filter(|line| {
                [": warning: ", ": error: ", ": note: "]
                    .iter()
                    .any(|severity| line.contains(severity))
                    && (line.contains("fall") || line.contains("note: here"))
            })
            .map(|line| line.strip_prefix(&prefix).unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn labels_match_clang() {
        let source = unit(CASES);
        for flags in [&["-Wimplicit-fallthrough"][..], &[], &["-Wextra"]] {
            assert_eq!(
                bcc("clang", &source, flags),
                clang(&source, flags),
                "{flags:?}"
            );
        }
    }

    #[test]
    fn misplaced_statements_match_clang() {
        for case in PLACEMENT_CASES.iter().chain(CLANG_PLACEMENT_CASES) {
            let source = unit(&[case]);
            for flags in [&["-Wimplicit-fallthrough"][..], &[]] {
                assert_eq!(
                    bcc("clang", &source, flags),
                    clang(&source, flags),
                    "{case} {flags:?}"
                );
            }
        }
    }

    #[test]
    fn clang_reads_no_comment() {
        let cases: Vec<String> = COMMENTS.iter().map(|c| format!("g(1); {c}")).collect();
        let cases: Vec<&str> = cases.iter().map(String::as_str).collect();
        let source = unit(&cases);
        let flags = ["-Wimplicit-fallthrough"];
        assert_eq!(bcc("clang", &source, &flags), clang(&source, &flags));
    }

    #[test]
    fn labels_match_gcc() {
        let Some(_) = gcc() else {
            return;
        };
        let misses = known_misses();
        let cases: Vec<&str> = CASES
            .iter()
            .chain(PLACEMENT_CASES)
            .chain(GCC_CASES)
            .copied()
            // A declaration with a `cleanup` function right in the outer
            // `switch` would hold the cases after it.
            .filter(|case| !case.starts_with("int z __attribute__((cleanup"))
            // The known misses are held to the pinned answers alone.
            .filter(|case| !misses.contains(&format!("case: {case}")))
            .collect();
        let source = unit(&cases);
        for flags in [
            &["-Wimplicit-fallthrough"][..],
            &[],
            &["-Wextra"],
            &["-Wextra", "-Wno-implicit-fallthrough"],
            &["-Wimplicit-fallthrough=0", "-Wextra"],
            &["-Werror=implicit-fallthrough"],
            &["-Wextra", "-Werror"],
            &["-Wextra", "-Wno-error=implicit-fallthrough", "-Werror"],
            &["-Werror=extra"],
            &["-Wextra", "-w"],
        ] {
            assert_eq!(
                bcc("gcc", &source, flags),
                reference(gcc().unwrap(), &source, flags),
                "{flags:?}"
            );
        }
    }

    #[test]
    fn comments_match_gcc_at_each_level() {
        let Some(_) = gcc() else {
            return;
        };
        let cases: Vec<String> = COMMENTS.iter().map(|c| format!("g(1); {c}")).collect();
        let cases: Vec<&str> = cases.iter().map(String::as_str).collect();
        let source = unit(&cases);
        for level in 0..=5 {
            let flag = format!("-Wimplicit-fallthrough={level}");
            assert_eq!(
                bcc("gcc", &source, &[&flag]),
                reference(gcc().unwrap(), &source, &[&flag]),
                "{flag}"
            );
        }
    }

    #[test]
    fn gcc_says_nothing_under_syntax_only() {
        let source = unit(&["g(1);"]);
        assert_eq!(
            bcc("gcc", &source, &["-Wimplicit-fallthrough", "-fsyntax-only"]),
            ""
        );
    }

    #[test]
    fn pragmas_and_system_headers_control_the_warning() {
        let source = "void g(int);\n#pragma GCC diagnostic ignored \
                      \"-Wimplicit-fallthrough\"\nvoid quiet(int x) { switch (x) { case 1: \
                      g(1);\n case 2: g(2); } }\n#pragma GCC diagnostic error \
                      \"-Wimplicit-fallthrough\"\nvoid loud(int x) { switch (x) { case 1: g(1);\n \
                      case 2: g(2); } }\n";
        let flags = ["-Wimplicit-fallthrough"];
        assert_eq!(bcc("clang", source, &flags), clang(source, &flags));
        if let Some(gcc) = gcc() {
            assert_eq!(bcc("gcc", source, &flags), reference(gcc, source, &flags));
        }
        let header = "# 1 \"sys.h\" 1 3\nvoid g(int);\nstatic inline void in_header(int x) { \
                      switch (x) { case 1: g(1);\n case 2: g(2); } }\n# 2 \"user.c\" 2\nvoid \
                      user(int x) { switch (x) { case 1: g(1);\n case 2: g(2); } }\n";
        assert_eq!(bcc("clang", header, &flags), clang(header, &flags));
        // GCC keeps the lines after this marker in the system header, so
        // only the header's own silence is compared.
        assert!(!bcc("gcc", header, &flags).contains("sys.h"));
    }

    /// The names of the pinned cases where bcc's GCC identity says less
    /// than GCC 14.2, one per line of `gcc-14.misses`.
    fn known_misses() -> Vec<String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/fallthrough/gcc-14.misses");
        fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_owned)
            .collect()
    }

    /// bcc says of each GCC case what GCC 14.2 says, which the fixture
    /// pins for the hosts without it; where GCC 14 runs, it is held to the
    /// fixture too. Where its model of GCC is not certain, bcc says less:
    /// a case listed as a known miss must say a part of what GCC says, and
    /// not all of it.
    #[test]
    fn gcc_cases_match_the_pinned_gcc_14() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/fallthrough/gcc-14.expected");
        let bless = std::env::var_os("BLESS").is_some_and(|value| value == "1");
        let text = fs::read_to_string(&path).unwrap_or_default();
        // Each entry is a line `== name` and then what GCC said.
        let mut pinned: HashMap<&str, String> = HashMap::new();
        let mut name = "";
        for line in text.lines() {
            if let Some(next) = line.strip_prefix("== ") {
                name = next;
                drop(pinned.insert(name, String::new()));
            } else if let Some(said) = pinned.get_mut(name) {
                if !said.is_empty() {
                    said.push('\n');
                }
                said.push_str(line);
            }
        }
        let misses = known_misses();
        let mut blessed = String::new();
        let mut blessed_misses = String::from(
            "# The pinned cases where bcc's GCC identity says less than GCC 14.2: its\n# model of \
             GCC is not certain there (semantic-analysis.md, \"Implicit\n# fallthrough\"). \
             BLESS=1 rewrites this list.\n",
        );
        let mut differences = String::new();
        for (name, flags, source) in gcc_cases() {
            let theirs = gcc().map(|command| in_directory(command, &source, &flags));
            let ours = in_directory(bcc_command("gcc"), &source, &flags);
            if bless {
                let theirs = theirs.expect("BLESS=1 pins what GCC 14 says: it must be installed");
                if ours != theirs && says_less(&ours, &theirs) {
                    writeln!(blessed_misses, "{name}").unwrap();
                }
                writeln!(blessed, "== {name}\n{theirs}").unwrap();
                continue;
            }
            let expected = pinned.get(name.as_str()).unwrap_or_else(|| {
                panic!("{name} is not pinned; run with BLESS=1 where GCC 14 is installed")
            });
            if let Some(theirs) = theirs {
                assert_eq!(&theirs, expected, "GCC 14 no longer says this: {name}");
            }
            let listed = misses.contains(&name);
            let matches = if listed {
                &ours != expected && says_less(&ours, expected)
            } else {
                &ours == expected
            };
            if !matches {
                let known = if listed { " (a known miss)" } else { "" };
                writeln!(
                    differences,
                    "{name}{known}\n  GCC 14: {expected:?}\n  bcc:    {ours:?}"
                )
                .unwrap();
            }
        }
        if bless {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, blessed).unwrap();
            fs::write(path.with_extension("misses"), blessed_misses).unwrap();
        }
        assert!(differences.is_empty(), "{differences}");
    }

    #[test]
    fn system_headers_report_under_wsystem_headers() {
        let header = "# 1 \"sys.h\" 1 3\nvoid g(int);\nvoid f(int x) { switch (x) { case 1: \
                      g(1);\n case 2: g(2); } }\n";
        for flags in [
            &["-Wimplicit-fallthrough"][..],
            &["-Wimplicit-fallthrough", "-Wsystem-headers"],
            &[
                "-Wimplicit-fallthrough",
                "-Wsystem-headers",
                "-Wno-system-headers",
            ],
        ] {
            assert_eq!(
                bcc("clang", header, flags),
                clang(header, flags),
                "{flags:?}"
            );
        }
        assert!(
            bcc(
                "clang",
                header,
                &["-Wimplicit-fallthrough", "-Wsystem-headers"]
            )
            .contains("sys.h")
        );
    }
}
