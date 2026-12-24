/* Clang 23 reads GNU target_version's first argument as an expression: a string literal within any parentheses, concatenated or from a macro, is unknown; anything else is an error. */
#define TV ("default")
#define TS "default"
static const char cs[] = "default";
int x;
__attribute__((target_version("default"))) int f1(void) { return 1; }
__attribute__((target_version(("default")))) int f2(void) { return 1; }
__attribute__((target_version((("default"))))) int f3(void) { return 1; }
__attribute__((target_version(TV))) int f4(void) { return 1; }
__attribute__((target_version((TS)))) int f5(void) { return 1; }
__attribute__((target_version("def" "ault"))) int f6(void) { return 1; }
__attribute__((target_version(("def" "ault")))) int f7(void) { return 1; }
__attribute__((target_version("default", "x"))) int f8(void) { return 1; }
__attribute__((target_version(__func__))) int f10(void) { return 1; }
__attribute__((target_version(cs))) int f11(void) { return 1; }
__attribute__((target_version(_Generic(0, int: "default")))) int f12(void) { return 1; }
__attribute__((target_version(1))) int f13(void) { return 1; }
__attribute__((target_version(x))) int f14(void) { return 1; }
__attribute__((target_version(-1))) int f15(void) { return 1; }
__attribute__((target_version(sizeof("a")))) int f16(void) { return 1; }
[[gnu::target_version(1)]] int f17(void) { return 1; }
