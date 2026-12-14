/* `_Atomic` complex objects of each floating type and of GNU complex
   integer types: initialization, assignment, compound assignment,
   increment and decrement, and the <stdatomic.h> operations, with each
   result's value (C11 6.5.16.2p3, 7.17.7; C2y's `++` and `--`). */
#include <stdatomic.h>
#ifdef DECLARE_PRINTF
int printf(const char *, ...);
#else
#include <stdio.h>
#endif

#define SHOW(label, value)                                                   \
  do {                                                                       \
    long double _Complex shown = (value);                                    \
    printf("%s %Lg %Lg\n", label, __real__ shown, __imag__ shown);           \
  } while (0)

/* WebAssembly's C library has no complex multiplication or division
   routines (`__mulsc3`, `__divdc3`), so its build leaves them out. */
#ifdef NO_COMPLEX_MULTIPLY
#define MULTIPLY(statement)
#else
#define MULTIPLY(statement) statement
#endif

#define TEST(T, NAME)                                                        \
  static _Atomic(T _Complex) NAME##_global = __builtin_complex((T)3, (T)-4); \
  static void test_##NAME(void) {                                            \
    printf(#T ": size %zu align %zu\n", sizeof(_Atomic(T _Complex)),         \
           _Alignof(_Atomic(T _Complex)));                                   \
    SHOW("global", NAME##_global);                                           \
    _Atomic(T _Complex) x = __builtin_complex((T)1, (T)2);                   \
    T _Complex y = __builtin_complex((T)0.5, (T)-1.5);                       \
    SHOW("init", x);                                                         \
    SHOW("assign", x = y);                                                   \
    SHOW("add", x += __builtin_complex((T)2, (T)3));                         \
    SHOW("sub", x -= __builtin_complex((T)1, (T)1));                         \
    MULTIPLY(SHOW("mul", x *= __builtin_complex((T)2, (T)-1)));              \
    MULTIPLY(SHOW("div", x /= __builtin_complex((T)1, (T)1)));               \
    SHOW("add real", x += (T)4);                                             \
    SHOW("mul int", x *= 2);                                                 \
    SHOW("preinc", ++x);                                                     \
    SHOW("postinc", x++);                                                    \
    SHOW("predec", --x);                                                     \
    SHOW("postdec", x--);                                                    \
    SHOW("now", x);                                                          \
    _Atomic(T _Complex) *p = &NAME##_global;                                 \
    SHOW("through pointer", *p += __builtin_complex((T)1, (T)7));            \
    SHOW("load", atomic_load(p));                                            \
    atomic_store(p, __builtin_complex((T)7, (T)8));                          \
    SHOW("store", atomic_load_explicit(p, memory_order_acquire));            \
    SHOW("exchange", atomic_exchange(p, __builtin_complex((T)9, (T)10)));    \
    T _Complex wrong = __builtin_complex((T)1, (T)1);                        \
    printf("cas %d\n", atomic_compare_exchange_strong(                       \
                           p, &wrong, __builtin_complex((T)11, (T)0)));      \
    SHOW("cas observed", wrong);                                             \
    /* x87 padding may fail a compare-exchange of equal values once. */      \
    T _Complex expected = __builtin_complex((T)9, (T)10);                    \
    while (!atomic_compare_exchange_strong(p, &expected,                     \
                                           __builtin_complex((T)11, (T)0)))  \
      ;                                                                      \
    SHOW("cas stored", *p);                                                  \
    while (!atomic_compare_exchange_weak(p, &expected, expected * 2))        \
      ;                                                                      \
    SHOW("weak", *p);                                                        \
    atomic_init(&x, __builtin_complex((T)-1, (T)-2));                        \
    SHOW("atomic_init", x);                                                  \
  }

TEST(float, f)
TEST(double, d)
/* WebAssembly has no compare-exchange of 32 bytes. */
#ifndef NO_32_BYTE_ATOMICS
TEST(long double, ld)
#endif

#define INTEGER(T, NAME)                                                     \
  static void test_##NAME(void) {                                            \
    _Atomic(T _Complex) x = 0;                                               \
    T _Complex y;                                                            \
    __real__ y = 3;                                                          \
    __imag__ y = -2;                                                         \
    x = y;                                                                   \
    x += y;                                                                  \
    MULTIPLY(x *= y);                                                        \
    ++x;                                                                     \
    x--;                                                                     \
    T _Complex old = atomic_exchange(&x, y);                                 \
    T _Complex now = atomic_load(&x);                                        \
    printf(#T " _Complex: size %zu, %lld %lld then %lld %lld\n",              \
           sizeof x, (long long)__real__ old, (long long)__imag__ old,       \
           (long long)__real__ now, (long long)__imag__ now);                \
  }

INTEGER(char, c)
INTEGER(short, s)
INTEGER(int, i)
INTEGER(long long, ll)

int main(void) {
  test_f();
  test_d();
#ifndef NO_32_BYTE_ATOMICS
  test_ld();
#endif
  test_c();
  test_s();
  test_i();
  test_ll();
  return 0;
}
