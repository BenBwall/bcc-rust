/* -fsplit-stack: each case runs in a thread with a 64 KiB stack and
   recurses through several times more, so it overflows unless the stack
   grows in segments.  NESTED (GCC identity), VARIADIC (the native back
   end), ALIGNED (the native back end) and CLEANUPS (-fexceptions) add the
   cases that need them.

   Each kind of function counts the calls that entered it on a fresh stack
   segment: the caller notes the thread's stack limit, which glibc keeps
   in the thread control block at %fs:0x70 (tcbhead_t's __private_ss,
   which pthread_self's structure starts with) and __morestack changes for
   each new segment, and the callee compares it first thing.  Every kind
   must have started on a fresh segment at least once, so a recursion that
   never crosses there cannot pass for one that does.  Prints "ok" and
   exits 0.  */
#include <pthread.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

/* Each recursion takes more than 2 MiB: several of the 1 MiB segments a
   linker that adjusts calls into code without split stacks (LLD, gold)
   asks for such a caller, which every function is under the stack
   protector, since it may call __stack_chk_fail.  */
#define DEPTH 2000
#define FRAME 3000

enum kind
{
  DEEP, SHALLOW, SPILL, BUILD, VARY, GROW, ALIGN, TAIL, INNER, LEAP, UNWIND, KINDS
};
static const char *const names[KINDS] = {
  "large frames", "small frames", "stack arguments", "memory result", "variadic",
  "alloca and VLA", "aligned alloca", "sibling call", "nested", "longjmp", "cleanups"
};
static int crossed[KINDS];
static unsigned long before;
static volatile int sink;

/* The current stack limit.  Neither it nor fail checks the stack, so
   calling them changes nothing, and the linker does not take a call into
   the C library from the functions under test for one from code with
   split stacks into code without, which it would give more stack.  */
__attribute__ ((no_split_stack, noinline)) static unsigned long limit (void)
{
  return ((unsigned long *) pthread_self ())[0x70 / sizeof (unsigned long)];
}
__attribute__ ((no_split_stack, noinline)) static void fail (int line)
{
  printf ("failed at line %d\n", line);
  abort ();
}
#define CHECK(c) ((c) ? (void) 0 : fail (__LINE__))
/* A call that notes the limit first, and the note the callee takes.  */
#define CALL(e) (before = limit (), (e))
#define ENTER(k) (crossed[k] += limit () != before)

__attribute__ ((noinline)) static void touch (char *p) { p[0] = 1; sink += p[0]; }

static void fill (char *p, int value, int n)
{
  for (int k = 0; k < n; k++)
    p[k] = (char) value;
}

/* Large frames.  Each recursive function uses its frame after the call,
   so that no optimizer turns the recursion into a loop.  */
__attribute__ ((noinline)) static long deep (int n)
{
  ENTER (DEEP);
  char buf[FRAME];
  touch (buf);
  buf[FRAME - 1] = (char) n;
  if (n == 0)
    return 0;
  long r = CALL (deep (n - 1));
  touch (buf);
  return r + (buf[FRAME - 1] == (char) n);
}

/* Many small frames.  */
__attribute__ ((noinline)) static long shallow (int n)
{
  ENTER (SHALLOW);
  volatile int x = n;
  if (n == 0)
    return 0;
  long r = CALL (shallow (n - 1));
  return r + (x == n);
}

/* Stack arguments, which __morestack copies.  */
__attribute__ ((noinline)) static long
spill (int n, long a, long b, long c, long d, long e, long f, long g, long h)
{
  ENTER (SPILL);
  char buf[1200];
  touch (buf);
  CHECK (g == n * 7 && h == n * 8 && a == n);
  if (n == 0)
    return 0;
  long r = CALL (spill (n - 1, n - 1, b, c, d, e, f, (n - 1) * 7, (n - 1) * 8));
  touch (buf);
  return r + 1;
}

/* Structure results through a hidden pointer.  */
struct wide { long v[6]; };
__attribute__ ((noinline)) static struct wide build (int n)
{
  ENTER (BUILD);
  char buf[1200];
  struct wide w;
  touch (buf);
  if (n == 0)
    {
      for (int k = 0; k < 6; k++)
        w.v[k] = k;
      return w;
    }
  w = CALL (build (n - 1));
  touch (buf);
  for (int k = 0; k < 6; k++)
    w.v[k]++;
  return w;
}

#ifdef VARIADIC
/* Variable arguments on the stack, which stay on the caller's segment.  */
__attribute__ ((noinline)) static long vary (int n, ...)
{
  ENTER (VARY);
  char buf[1500];
  va_list ap;
  long sum = 0;
  touch (buf);
  va_start (ap, n);
  for (int k = 0; k < 8; k++)
    {
      long v = va_arg (ap, long);
      CHECK (v == n + k);
      sum += v;
    }
  CHECK (va_arg (ap, double) == n + 0.25);
  va_end (ap);
  if (n == 0)
    return 0;
  long r = CALL (vary (n - 1, (long) n - 1, (long) n, (long) n + 1, (long) n + 2,
                       (long) n + 3, (long) n + 4, (long) n + 5, (long) n + 6, n - 0.75));
  touch (buf);
  return r + 1;
}
#endif

/* Variable length arrays and alloca, on the segment or beside it.  */
__attribute__ ((noinline)) static long grow (int n)
{
  ENTER (GROW);
  char *p = __builtin_alloca (FRAME + n);
  char vla[FRAME + 2 * n];
  fill (p, n & 0x7f, FRAME + n);
  fill (vla, 5, sizeof vla);
  if (n == 0)
    return 0;
  long r = CALL (grow (n - 1));
  for (int k = 0; k < FRAME + n; k++)
    CHECK (p[k] == (n & 0x7f));
  return r + (vla[sizeof vla - 1] == 5);
}

#ifdef ALIGNED
__attribute__ ((noinline)) static long align (int n)
{
  ENTER (ALIGN);
  char *p = __builtin_alloca_with_align (FRAME, 64 * 8);
  CHECK ((unsigned long) p % 64 == 0);
  touch (p);
  if (n == 0)
    return 0;
  long r = CALL (align (n - 1));
  touch (p);
  return r + 1;
}
#endif

/* A call in tail position, which becomes a jump where the back end makes
   sibling calls: the frameless trampoline jumps to the function with the
   large frame, which starts on a fresh segment when there is no room.  */
__attribute__ ((noinline)) long trampoline (int n, long acc);
__attribute__ ((noinline)) long jumped (int n, long acc)
{
  ENTER (TAIL);
  char buf[FRAME];
  touch (buf);
  if (n == 0)
    return acc;
  long r = CALL (trampoline (n - 1, acc + buf[0]));
  touch (buf);
  return r;
}
__attribute__ ((noinline)) long trampoline (int n, long acc) { return jumped (n, acc); }

#ifdef NESTED
static long outer (int n)
{
  int base = n;
  __attribute__ ((noinline)) long inner (int k)
  {
    ENTER (INNER);
    char buf[FRAME];
    touch (buf);
    if (k == 0)
      return 0;
    long r = CALL (inner (k - 1));
    touch (buf);
    return r + (base == n);
  }
  return CALL (inner (n));
}
#endif

/* A longjmp back across the segments.  */
static jmp_buf env;
__attribute__ ((noinline)) static void leap (int n)
{
  ENTER (LEAP);
  char buf[FRAME];
  touch (buf);
  if (n == 0)
    longjmp (env, 1);
  CALL (leap (n - 1));
  touch (buf);
}

/* qsort, without split stacks, calls back into code with them.  */
static int order (const void *a, const void *b)
{
  CHECK (CALL (deep (40)) == 40);
  return *(const int *) a - *(const int *) b;
}

#ifdef CLEANUPS
/* pthread_exit's forced unwind runs every cleanup across the segments.  */
static int cleaned;
static void count (void *p) { (void) p; cleaned++; }
__attribute__ ((noinline)) static void unwind (int n)
{
  ENTER (UNWIND);
  char buf[FRAME] __attribute__ ((cleanup (count)));
  touch (buf);
  if (n == 0)
    pthread_exit (NULL);
  CALL (unwind (n - 1));
  touch (buf);
}
#endif

__attribute__ ((noinline)) static void jump_back (void)
{
  if (setjmp (env) == 0)
    CALL (leap (DEPTH));
  CHECK (shallow (100) == 100);
}

__attribute__ ((noinline)) static void sort (void)
{
  int v[32];
  for (int k = 0; k < 32; k++)
    v[k] = (k * 7) % 32;
  qsort (v, 32, sizeof v[0], order);
  for (int k = 0; k < 32; k++)
    CHECK (v[k] == k);
}

/* The thread's function calls nothing in the C library itself, so the
   linker gives it no larger segment.  */
static void *run (void *arg)
{
  switch (*(int *) arg)
    {
    case 0: CHECK (CALL (deep (DEPTH)) == DEPTH); break;
    case 1: CHECK (CALL (shallow (200000)) == 200000); break;
    case 2: CHECK (CALL (spill (DEPTH, DEPTH, 0, 0, 0, 0, 0, DEPTH * 7, DEPTH * 8)) == DEPTH); break;
    case 3:
      {
        struct wide w = CALL (build (DEPTH));
        for (int k = 0; k < 6; k++)
          CHECK (w.v[k] == k + DEPTH);
        break;
      }
    case 4:
#ifdef VARIADIC
      CHECK (CALL (vary (DEPTH, (long) DEPTH, (long) DEPTH + 1, (long) DEPTH + 2,
                         (long) DEPTH + 3, (long) DEPTH + 4, (long) DEPTH + 5,
                         (long) DEPTH + 6, (long) DEPTH + 7, DEPTH + 0.25)) == DEPTH);
#endif
      break;
    case 5: CHECK (CALL (grow (DEPTH)) == DEPTH); break;
    case 6:
#ifdef ALIGNED
      CHECK (CALL (align (DEPTH)) == DEPTH);
#endif
      break;
    case 7: CHECK (CALL (jumped (DEPTH, 0)) == DEPTH); break;
    case 8:
#ifdef NESTED
      CHECK (outer (DEPTH) == DEPTH);
#endif
      break;
    case 9: jump_back (); break;
    case 10: sort (); break;
    case 11:
#ifdef CLEANUPS
      CALL (unwind (DEPTH));
#endif
      break;
    }
  return NULL;
}

int main (int argc, char **argv)
{
  int first = 0, last = 11;
  if (argc > 1 && argv[1][0] != '-')
    first = last = atoi (argv[1]);
  for (int which = first; which <= last; which++)
    {
      pthread_attr_t attr;
      pthread_t thread;
      pthread_attr_init (&attr);
      pthread_attr_setstacksize (&attr, 64 * 1024);
      if (pthread_create (&thread, &attr, run, &which))
        abort ();
      pthread_join (thread, NULL);
    }
  /* The kinds each case exercises, and those the options left out.  */
  static const signed char cases[KINDS] = {
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11
  };
  int skipped[KINDS] = { 0 };
#ifndef VARIADIC
  skipped[VARY] = 1;
#endif
#ifndef ALIGNED
  skipped[ALIGN] = 1;
#endif
#ifndef NESTED
  skipped[INNER] = 1;
#endif
#ifndef CLEANUPS
  skipped[UNWIND] = 1;
#endif
  int missing = 0;
  for (int k = 0; k < KINDS; k++)
    if (!skipped[k] && cases[k] >= first && cases[k] <= last && crossed[k] == 0)
      {
        printf ("%s never started on a fresh segment\n", names[k]);
        missing = 1;
      }
#ifdef CLEANUPS
  if (first <= 11 && last >= 11 && cleaned != DEPTH + 1)
    {
      printf ("%d cleanups ran\n", cleaned);
      missing = 1;
    }
#endif
  if (argc > 2)
    for (int k = 0; k < KINDS; k++)
      printf ("%s: %d\n", names[k], crossed[k]);
  if (missing)
    return 1;
  puts ("ok");
  return 0;
}
