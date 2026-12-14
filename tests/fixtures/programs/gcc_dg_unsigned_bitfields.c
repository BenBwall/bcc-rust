/* Plain integer bit-fields under GCC's -funsigned-bitfields: those written
   without `signed`, directly, through a typedef or `__typeof__`, become
   unsigned; explicitly signed ones, enumerations and `_Bool` do not, and
   the layout stays the same. Prints one line of signs, one of values and
   promoted sizes, and the bytes of the record. */
int printf (const char *, ...);
typedef int plain;
typedef signed int sign;
typedef plain plain2;
typedef sign sign2;
typedef signed char schar;
enum e { minus = -1, plus = 1 };

struct s
{
  int a : 3;
  signed int b : 3;
  plain c : 3;
  sign d : 3;
  plain2 e : 3;
  sign2 f : 3;
  char g : 3;
  schar h : 3;
  short i : 5;
  long j : 7;
  long long k : 9;
  enum e l : 2;
  __typeof__ (int) m : 3;
  int signed n : 3;
  long long int o : 33;
  _Bool p : 1;
  const int q : 4;
};

int
main (void)
{
  struct s v = { -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, 1, -3 };
  printf ("%d%d%d%d%d%d%d%d%d%d%d%d%d%d%d%d%d\n", v.a < 0, v.b < 0, v.c < 0,
          v.d < 0, v.e < 0, v.f < 0, v.g < 0, v.h < 0, v.i < 0, v.j < 0,
          v.k < 0, v.l < 0, v.m < 0, v.n < 0, v.o < 0, v.p < 0, v.q < 0);
  printf ("%lld %lld %lld %lld %lld %lld %d %d %d\n", (long long) v.a,
          (long long) v.i, (long long) v.j, (long long) v.k, (long long) v.o,
          (long long) (v.a * -1), (int) sizeof (v.a + 0), (int) sizeof (v.o + 0),
          (int) sizeof (struct s));
  v.a = 5;
  v.e += 4;
  v.o >>= 1;
  printf ("%lld %lld %lld\n", (long long) v.a, (long long) v.e, (long long) v.o);
  unsigned char *bytes = (unsigned char *) &v;
  for (unsigned i = 0; i < sizeof v; i++)
    printf ("%02x", bytes[i]);
  printf ("\n");
  return 0;
}
