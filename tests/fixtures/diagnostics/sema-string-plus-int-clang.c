// Clang's -Wstring-plus-int: a string literal plus an integer, whatever
// its value; not a parenthesized literal, a cast one or a difference.
#define S "abc"
#define ADD(x) (S + x)
enum e { E1 = 2 };
const char *f(int i, char c, long l, enum e en, unsigned u, _Bool b) {
  const char *p;
  p = "abc" + i;
  p = i + "abc";
  p = "abc" + 4;
  p = "abc" + 5;
  p = ("abc") + i;
  p = S + i;
  p = ADD(i);
  p = "abc" + c;
  p = "abc" + l;
  p = "abc" + en;
  p = "abc" + u;
  p = "abc" + b;
  p = "abc" - i;
  p = (const char *)"abc" + i;
  p = L"abc" + i ? "x" : "y";
  p = "abc" + -1;
  p = &"abc"[i];
}
