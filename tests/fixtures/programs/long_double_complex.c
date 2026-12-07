/* `long double _Complex` at run time on x86-64: multiplication and
   division, which call libgcc's `__mulxc3` and `__divxc3` (the products
   and quotients of ordinary, huge, tiny, zero, infinite and NaN parts,
   with Annex G's recovery of infinities), and glibc's `cabsl` and `cargl`,
   which are `hypotl` and `atan2l` and set `errno` as those do (`ERANGE`
   for a modulus that overflows or an argument that underflows to zero),
   as `cabs`, `carg`, `cabsf` and `cargf` do. The operands are volatile so that
   nothing folds; the interpreter must print the bits the program built
   against libgcc and glibc prints. NaN results print as "nan", their sign
   and payload being the processor's. */
int printf(const char *, ...);
void *memcpy(void *, const void *, unsigned long);
int *__errno_location(void);
long double cabsl(long double _Complex);
long double cargl(long double _Complex);
double cabs(double _Complex);
double carg(double _Complex);
float cabsf(float _Complex);
float cargf(float _Complex);

static void bits(long double value)
{
  unsigned char b[16];
  memcpy(b, &value, 16);
  if (value != value)
    printf(" nan");
  else
    printf(" %02x%02x_%02x%02x%02x%02x%02x%02x%02x%02x", b[9], b[8], b[7], b[6], b[5], b[4],
           b[3], b[2], b[1], b[0]);
}

static void show(const char *name, long double _Complex value)
{
  printf("%s", name);
  bits(__real__ value);
  bits(__imag__ value);
  printf("\n");
}

int main(void)
{
  static const long double parts[] = {
    0.0L, -0.0L, 1.0L, -2.5L, 3.0L, 4.0L, 0x1.8p-3L, 1e2400L, -1e2400L, 1e-2400L,
    0x1p16383L, 0x1p-16382L, 0x1p-16445L, __builtin_infl(), -__builtin_infl(), __builtin_nanl(""),
  };
  enum { COUNT = sizeof parts / sizeof parts[0] };
  volatile long double _Complex left, right;
  for (int a = 0; a < COUNT; a += 3)
    for (int b = 0; b < COUNT; b += 2)
      for (int c = 1; c < COUNT; c += 3)
        for (int d = 0; d < COUNT; d += 5) {
          __real__ left = parts[a];
          __imag__ left = parts[b];
          __real__ right = parts[c];
          __imag__ right = parts[d];
          printf("%d %d %d %d\n", a, b, c, d);
          show(" *", left * right);
          show(" /", left / right);
        }
  for (int a = 0; a < COUNT; a++)
    for (int b = 0; b < COUNT; b++) {
      long double modulus, argument;
      int modulus_errno, argument_errno;
      __real__ left = parts[a];
      __imag__ left = parts[b];
      *__errno_location() = 0;
      modulus = cabsl(left);
      modulus_errno = *__errno_location();
      *__errno_location() = 0;
      argument = cargl(left);
      argument_errno = *__errno_location();
      printf("%d %d", a, b);
      bits(modulus);
      bits(argument);
      printf(" errno %d %d\n", modulus_errno, argument_errno);
    }
  {
    /* The largest finite parts overflow the modulus; the least subnormal
       over the largest finite value underflows the argument. */
    volatile double _Complex wide;
    volatile float _Complex narrow;
    volatile double huge = 0x1.fffffffffffffp1023, tiny = 0x1p-1074, real;
    volatile float huge_single = 0x1.fffffep127f, tiny_single = 0x1p-149f, single;
    int first;
    __real__ wide = huge;
    __imag__ wide = huge;
    *__errno_location() = 0;
    real = cabs(wide);
    first = *__errno_location();
    __imag__ wide = tiny;
    *__errno_location() = 0;
    printf("cabs %d errno %d", real > huge, first);
    real = carg(wide);
    printf(" carg %d errno %d\n", real == 0, *__errno_location());
    __real__ narrow = huge_single;
    __imag__ narrow = huge_single;
    *__errno_location() = 0;
    single = cabsf(narrow);
    first = *__errno_location();
    __imag__ narrow = tiny_single;
    *__errno_location() = 0;
    printf("cabsf %d errno %d", single > huge_single, first);
    single = cargf(narrow);
    printf(" cargf %d errno %d\n", single == 0, *__errno_location());
  }
  return 0;
}
