/* Under -Werror=ignored-attributes the ignored verdicts are errors and the unknown ones stay warnings, as in Clang 23. */
int [[gnu::unused]] v1;
int * [[gnu::noipa]] p1;
int * [[gnu::bogus_xyz]] p2;
int a1[2] [[gnu::access(read_only, 1)]];
int f1(void) [[gnu::error("x")]];
int [[gnu::bogus_xyz(1, 2)]] v2;
int [[clang::bogus(1, 2)]] v3;
[[gnu::noipa]] int w1;
int w2 [[gnu::access(read_only, 1)]];
__attribute__((noipa)) int f2(void);
int [[gnu::noipa]] __cdecl f3(void);
int g1(void) { return sizeof(int [[gnu::aligned(16)]]); }
