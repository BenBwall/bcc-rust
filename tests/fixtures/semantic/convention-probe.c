/* The signatures scripts/calling_convention_effects.py compiles with and
   without each calling convention, ATTR standing for it: aggregates,
   complex, __int128, long double, a 32-byte vector and a large structure
   by value and as a result, and a call of each. */
struct S2 { long a; double b; };
struct B { long a[5]; };
typedef double v4d __attribute__((vector_size(32)));
ATTR long f1(struct S2 s, _Complex double z, long n) { return s.a + (long)__real__ z + n; }
ATTR long f2(__int128 i, long double d) { return (long)i + (long)d; }
ATTR long f3(v4d v, int n) { return (long)v[0] + n; }
ATTR struct B f4(struct B b, int n) { b.a[0] += n; return b; }
ATTR double f5(double a, double b, int c) { return a + b + c; }
long g(void) {
  struct S2 s = {1, 2.0}; v4d v = {1.0}; struct B b = {{1}};
  return f1(s, 3.0, 4) + f2(5, 6.0L) + f3(v, 7) + f4(b, 8).a[0] + (long)f5(1.0, 2.0, 3);
}
