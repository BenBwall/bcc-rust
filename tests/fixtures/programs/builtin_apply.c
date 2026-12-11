/* GCC's __builtin_apply_args, __builtin_apply and __builtin_return (GCC
   manual, "Constructing Calls") on x86-64 System V. Each forwarder passes
   its own arguments on to a function of the same parameter types and
   returns what that returns, through every register a C argument or
   result travels in and through the stack. The program prints what GCC 13
   prints for it at -O0 and -O2 (builtin_apply.expected); it relies on
   nothing GCC's two blocks leave unspecified. */

int printf(const char *, ...);

#define va_list __builtin_va_list
#define va_start(list, last) __builtin_va_start(list, last)
#define va_arg(list, type) __builtin_va_arg(list, type)
#define va_end(list) __builtin_va_end(list)

#define NOINLINE __attribute__((noinline))
#define FORWARD(target, bytes) \
  __builtin_return(__builtin_apply((void (*)())(target), __builtin_apply_args(), (bytes)))

/* Integers and pointers in the six general registers. */
NOINLINE static long sum6(long a, int b, short c, char d, unsigned e, long f)
{
  return a + 2 * b + 3 * c + 4 * d + 5 * (long)e + 6 * f;
}
NOINLINE static long forward_sum6(long a, int b, short c, char d, unsigned e, long f)
{
  FORWARD(sum6, 0);
}

NOINLINE static const char *pick(const char **names, int index, const char *fallback)
{
  return index < 0 ? fallback : names[index];
}
NOINLINE static const char *forward_pick(const char **names, int index, const char *fallback)
{
  FORWARD(pick, 0);
}

/* Floating arguments in the vector registers, mixed with integers. */
NOINLINE static double mix(double a, float b, int c, double d, long e)
{
  return a * 2 + b * 3 + c * 5 + d * 7 + (double)e * 11;
}
NOINLINE static double forward_mix(double a, float b, int c, double d, long e)
{
  FORWARD(mix, 0);
}

NOINLINE static float scale(float a, float b)
{
  return a * b + 0.5f;
}
NOINLINE static float forward_scale(float a, float b)
{
  FORWARD(scale, 0);
}

/* long double: arguments on the stack, the result in %st(0). */
NOINLINE static long double stretch(long double a, int b, long double c)
{
  return a * b + c;
}
NOINLINE static long double forward_stretch(long double a, int b, long double c)
{
  FORWARD(stretch, 32);
}

/* More arguments than registers. */
NOINLINE static long sum9(long a, long b, long c, long d, long e, long f, long g, long h, long i)
{
  return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i;
}
NOINLINE static long forward_sum9(long a, long b, long c, long d, long e, long f, long g, long h,
                                  long i)
{
  FORWARD(sum9, 24);
}

NOINLINE static double fsum10(double a, double b, double c, double d, double e, double f, double g,
                              double h, double i, double j)
{
  return a + 2 * b + 3 * c + 4 * d + 5 * e + 6 * f + 7 * g + 8 * h + 9 * i + 10 * j;
}
NOINLINE static double forward_fsum10(double a, double b, double c, double d, double e, double f,
                                      double g, double h, double i, double j)
{
  FORWARD(fsum10, 16);
}

/* Structures in registers: INTEGER and SSE, two SSE, two INTEGER. */
struct mixed { long count; double weight; };
struct point { double x, y; };
struct range { long low, high; };

NOINLINE static struct mixed grow(struct mixed m, int by)
{
  m.count += by;
  m.weight *= by;
  return m;
}
NOINLINE static struct mixed forward_grow(struct mixed m, int by)
{
  FORWARD(grow, 0);
}

NOINLINE static struct point turn(struct point p, struct point q)
{
  struct point r = { p.x - q.y, p.y + q.x };
  return r;
}
NOINLINE static struct point forward_turn(struct point p, struct point q)
{
  FORWARD(turn, 0);
}

NOINLINE static struct range widen(struct range r, long by)
{
  r.low -= by;
  r.high += by;
  return r;
}
NOINLINE static struct range forward_widen(struct range r, long by)
{
  FORWARD(widen, 0);
}

/* A structure in memory: passed on the stack, returned through the hidden
   pointer. */
struct big { long words[5]; };

NOINLINE static struct big rotate(struct big b, int by)
{
  struct big r;
  for (int i = 0; i < 5; i++)
    r.words[i] = b.words[(i + by) % 5] + by;
  return r;
}
NOINLINE static struct big forward_rotate(struct big b, int by)
{
  FORWARD(rotate, 40);
}

/* __int128 in two general registers, both ways. */
NOINLINE static __int128 widen128(__int128 a, long b)
{
  return a * b + 1;
}
NOINLINE static __int128 forward_widen128(__int128 a, long b)
{
  FORWARD(widen128, 0);
}

/* Complex results: %xmm0 alone, %xmm0 and %xmm1, %st(0) and %st(1). */
NOINLINE static _Complex float spin_f(float re, float im)
{
  return __builtin_complex(re - im, re + im);
}
NOINLINE static _Complex float forward_spin_f(float re, float im)
{
  FORWARD(spin_f, 0);
}
NOINLINE static _Complex double spin(double re, double im)
{
  return __builtin_complex(re - im, re + im);
}
NOINLINE static _Complex double forward_spin(double re, double im)
{
  FORWARD(spin, 0);
}
NOINLINE static _Complex long double spin_l(double re, double im)
{
  return __builtin_complex((long double)re - im, (long double)re + im);
}
NOINLINE static _Complex long double forward_spin_l(double re, double im)
{
  FORWARD(spin_l, 0);
}

/* A variadic callee, from a variadic function and from a prototyped one:
   the letters say what follows, in registers and on the stack. */
NOINLINE static double total(const char *kinds, ...)
{
  va_list list;
  double sum = 0;
  va_start(list, kinds);
  for (int i = 0; kinds[i]; i++)
    switch (kinds[i]) {
    case 'i': sum += (i + 1) * va_arg(list, int); break;
    case 'l': sum += (i + 1) * va_arg(list, long); break;
    case 'd': sum += (i + 1) * va_arg(list, double); break;
    case 'L': sum += (i + 1) * (double)va_arg(list, long double); break;
    }
  va_end(list);
  return sum;
}
NOINLINE static double forward_total(const char *kinds, ...)
{
  FORWARD(total, 96);
}
NOINLINE static double forward_total3(const char *kinds, int a, double b, long c)
{
  FORWARD(total, 0);
}

/* A variadic function forwarding to a prototyped one, as GCC's
   gcc.dg/builtin-apply2.c does. */
NOINLINE static long weigh(const char *name, double d, double e, double f, int g)
{
  return name[0] + (long)(d * 100) + (long)(e * 10) + (long)f + g;
}
NOINLINE static long forward_weigh(const char *name, ...)
{
  FORWARD(weigh, 0);
}

/* The block handed to another function, which makes the call and returns
   its result as its own. */
NOINLINE static long send(void *arguments, void (*target)())
{
  __builtin_return(__builtin_apply(target, arguments, 24));
}
NOINLINE static long forward_send(long a, long b, long c, long d, long e, long f, long g, long h,
                                  long i)
{
  return send(__builtin_apply_args(), (void (*)())sum9) + 1;
}

/* Nested use: a forwarder of a forwarder. */
NOINLINE static long forward_twice(long a, long b, long c, long d, long e, long f, long g, long h,
                                   long i)
{
  FORWARD(forward_sum9, 24);
}

/* Two calls from one block; each has a result block of its own. */
NOINLINE static long first(long a, long b) { return 10 * a + b; }
NOINLINE static long second(long a, long b) { return 10 * b + a; }
NOINLINE static long forward_either(long a, long b)
{
  void *arguments = __builtin_apply_args();
  void *one = __builtin_apply((void (*)())first, arguments, 0);
  void *two = __builtin_apply((void (*)())second, arguments, 0);
  if (a > b)
    __builtin_return(one);
  __builtin_return(two);
}

/* The call made twice, around other calls that use the registers. */
static int calls;
NOINLINE static int count(int a, int b)
{
  calls++;
  return a * b + calls;
}
NOINLINE static int forward_count(int a, int b)
{
  void *arguments = __builtin_apply_args();
  int direct = count(b, a);
  printf("  direct %d\n", direct);
  __builtin_apply((void (*)())count, arguments, 0);
  __builtin_return(__builtin_apply((void (*)())count, arguments, 0));
}

/* __builtin_return in functions of several result types, each with the
   target of its own type. */
#define TYPED(name, type, value)                         \
  NOINLINE static type make_##name(int n) { return value; } \
  NOINLINE static type forward_##name(int n) { FORWARD(make_##name, 0); }
TYPED(schar, signed char, (signed char)(n - 100))
TYPED(uchar, unsigned char, (unsigned char)(n + 200))
TYPED(sshort, short, (short)(n - 30000))
TYPED(uint, unsigned, 4000000000u + n)
TYPED(slong, long, -5000000000L - n)
TYPED(flt, float, n / 4.0f)
TYPED(dbl, double, n / 8.0)
TYPED(ldbl, long double, n / 16.0L)
TYPED(ptr, const char *, "pointer" + n)
TYPED(boolean, _Bool, n > 3)

static int effect;
NOINLINE static void touch(int n) { effect += n; }
/* Nothing comes back from a function returning nothing, so its forwarder
   has no block to return (the LLVM back end refuses __builtin_return in a
   void function, which cannot say which registers to reload). */
NOINLINE static void forward_touch(int n)
{
  __builtin_apply((void (*)())touch, __builtin_apply_args(), 0);
}

/* A forwarder of a forwarder, twice: each block holds what its function
   was entered with, the anonymous arguments in registers and on the stack
   too. */
NOINLINE static long tally(int n, ...)
{
  va_list list;
  va_start(list, n);
  long sum = n + va_arg(list, long);
  sum += (long)va_arg(list, double);
  for (int i = 0; i < 6; i++)
    sum = 3 * sum + va_arg(list, long);
  va_end(list);
  return sum;
}
NOINLINE static long tally_once(int n, ...) { FORWARD(tally, 16); }
NOINLINE static long tally_twice(int n, ...) { FORWARD(tally_once, 16); }
NOINLINE static long tally_thrice(int n, ...) { FORWARD(tally_twice, 16); }

int main(void)
{
  static const char *names[] = { "zero", "one", "two" };
  printf("sum6 %ld\n", forward_sum6(1, -2, 3, -4, 5, -6));
  printf("pick %s %s\n", forward_pick(names, 2, "none"), forward_pick(names, -1, "none"));
  printf("mix %g\n", forward_mix(1.5, 2.5f, 3, 4.25, -5));
  printf("scale %g\n", (double)forward_scale(1.5f, -3.0f));
  printf("stretch %Lg\n", forward_stretch(1.25L, 3, -0.5L));
  printf("sum9 %ld\n", forward_sum9(1, 2, 3, 4, 5, 6, 7, 8, 9));
  printf("fsum10 %g\n", forward_fsum10(.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5, 8.5, 9.5));
  struct mixed m = forward_grow((struct mixed){ 7, 1.5 }, 3);
  printf("grow %ld %g\n", m.count, m.weight);
  struct point p = forward_turn((struct point){ 1, 2 }, (struct point){ 3, 5 });
  printf("turn %g %g\n", p.x, p.y);
  struct range r = forward_widen((struct range){ -1, 9 }, 4);
  printf("widen %ld %ld\n", r.low, r.high);
  struct big b = forward_rotate((struct big){ { 10, 20, 30, 40, 50 } }, 2);
  printf("rotate %ld %ld %ld %ld %ld\n", b.words[0], b.words[1], b.words[2], b.words[3],
         b.words[4]);
  __int128 w = forward_widen128(((__int128)1 << 70) + 3, 5);
  printf("widen128 %lx %lx\n", (unsigned long)(w >> 64), (unsigned long)w);
  _Complex float cf = forward_spin_f(3, 1);
  printf("spin_f %g %g\n", (double)__real__ cf, (double)__imag__ cf);
  _Complex double cd = forward_spin(3, 1);
  printf("spin %g %g\n", __real__ cd, __imag__ cd);
  _Complex long double cl = forward_spin_l(3, 1);
  printf("spin_l %Lg %Lg\n", __real__ cl, __imag__ cl);
  printf("total %g\n",
         forward_total("idlidddddddLliiiid", 1, 2.5, 3L, 4, 5.5, 6.5, 7.5, 8.5, 9.5, 10.5, 11.5,
                       12.25L, 13L, 14, 15, 16, 17, 18.5));
  printf("total3 %g\n", forward_total3("idl", 7, 0.5, 9));
  printf("weigh %ld\n", forward_weigh("eeee", 5.25, 8.5, 4.75, 5));
  printf("send %ld\n", forward_send(9, 8, 7, 6, 5, 4, 3, 2, 1));
  printf("twice %ld\n", forward_twice(1, 1, 2, 3, 5, 8, 13, 21, 34));
  printf("either %ld %ld\n", forward_either(1, 2), forward_either(4, 3));
  printf("count %d\n", forward_count(6, 7));
  printf("calls %d\n", calls);
  printf("typed %d %d %d %u %ld %g %g %Lg %s %d\n", forward_schar(1), forward_uchar(2),
         forward_sshort(3), forward_uint(4), forward_slong(5), (double)forward_flt(6),
         forward_dbl(7), forward_ldbl(8), forward_ptr(2), forward_boolean(9));
  forward_touch(4);
  forward_touch(5);
  printf("touch %d\n", effect);
  printf("chain %ld %ld\n", tally_twice(1, 23L, 4.0, 1L, 2L, 3L, 4L, 5L, 6L),
         tally_thrice(2, 23L, 4.5, 6L, 5L, 4L, 3L, 2L, 1L));
  return 0;
}
