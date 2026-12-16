/* -fsplit-stack: each case runs in a thread with a 64 KiB stack and
   recurses through several times more, so it overflows unless the stack
   grows in segments.  NESTED (GCC identity), VARIADIC (the native back
   end), ALIGNED (the native back end) and CLEANUPS (-fexceptions) add the
   cases that need them.  Prints "ok" and exits 0.  */
#include <pthread.h>
#include <setjmp.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define DEPTH 300
#define FRAME 3000

static volatile int sink;

__attribute__ ((noinline)) static void touch (char *p) { p[0] = 1; sink += p[0]; }

/* Large frames.  */
static long deep (int n)
{
  char buf[FRAME];
  touch (buf);
  buf[FRAME - 1] = (char) n;
  if (n == 0)
    return 0;
  return deep (n - 1) + (buf[FRAME - 1] == (char) n);
}

/* Many small frames.  */
static long shallow (int n)
{
  volatile int x = n;
  return n ? shallow (n - 1) + (x == n) : 0;
}

/* Stack arguments, which __morestack copies.  */
__attribute__ ((noinline)) static long
spill (int n, long a, long b, long c, long d, long e, long f, long g, long h)
{
  char buf[512];
  touch (buf);
  if (g != n * 7 || h != n * 8 || a != n)
    abort ();
  return n ? spill (n - 1, n - 1, b, c, d, e, f, (n - 1) * 7, (n - 1) * 8) + 1 : 0;
}

/* Structure results in memory.  */
struct wide { long v[6]; };
__attribute__ ((noinline)) static struct wide build (int n)
{
  char buf[800];
  struct wide w;
  touch (buf);
  if (n == 0)
    {
      for (int k = 0; k < 6; k++)
        w.v[k] = k;
      return w;
    }
  w = build (n - 1);
  for (int k = 0; k < 6; k++)
    w.v[k]++;
  return w;
}

#ifdef VARIADIC
/* Variable arguments on the stack, which stay on the caller's segment.  */
__attribute__ ((noinline)) static long vary (int n, ...)
{
  char buf[1500];
  va_list ap;
  long sum = 0;
  touch (buf);
  va_start (ap, n);
  for (int k = 0; k < 8; k++)
    {
      long v = va_arg (ap, long);
      if (v != n + k)
        abort ();
      sum += v;
    }
  if (va_arg (ap, double) != n + 0.25)
    abort ();
  va_end (ap);
  if (n == 0)
    return 0;
  return vary (n - 1, (long) n - 1, (long) n, (long) n + 1, (long) n + 2, (long) n + 3,
               (long) n + 4, (long) n + 5, (long) n + 6, n - 0.75) + 1;
}
#endif

/* Variable length arrays and alloca, on the segment or beside it.  */
__attribute__ ((noinline)) static long grow (int n)
{
  char *p = __builtin_alloca (FRAME + n);
  char vla[FRAME + 2 * n];
  memset (p, n & 0x7f, FRAME + n);
  memset (vla, 5, sizeof vla);
  if (n == 0)
    return 0;
  long r = grow (n - 1);
  for (int k = 0; k < FRAME + n; k++)
    if (p[k] != (n & 0x7f))
      abort ();
  return r + (vla[sizeof vla - 1] == 5);
}

#ifdef ALIGNED
__attribute__ ((noinline)) static long align (int n)
{
  char *p = __builtin_alloca_with_align (FRAME, 64 * 8);
  if ((unsigned long) p % 64)
    abort ();
  touch (p);
  return n ? align (n - 1) + 1 : 0;
}
#endif

/* Calls in tail position.  */
__attribute__ ((noinline)) long tail_b (int n, long acc);
__attribute__ ((noinline)) long tail_a (int n, long acc)
{
  char buf[256];
  touch (buf);
  return n ? tail_b (n - 1, acc + buf[0]) : acc;
}
__attribute__ ((noinline)) long tail_b (int n, long acc) { return tail_a (n, acc); }

#ifdef NESTED
static long outer (int n)
{
  int base = n;
  long inner (int k)
  {
    char buf[FRAME];
    touch (buf);
    return k ? inner (k - 1) + (base == n) : 0;
  }
  return inner (n);
}
#endif

/* A longjmp back across the segments.  */
static jmp_buf env;
__attribute__ ((noinline)) static void leap (int n)
{
  char buf[FRAME];
  touch (buf);
  if (n == 0)
    longjmp (env, 1);
  leap (n - 1);
}

/* qsort, without split stacks, calls back into code with them.  */
static int order (const void *a, const void *b)
{
  if (deep (40) != 40)
    abort ();
  return *(const int *) a - *(const int *) b;
}

#ifdef CLEANUPS
/* pthread_exit's forced unwind runs every cleanup across the segments.  */
static int cleaned;
static void count (void *p) { (void) p; cleaned++; }
__attribute__ ((noinline)) static void unwind (int n)
{
  char buf[FRAME] __attribute__ ((cleanup (count)));
  touch (buf);
  if (n == 0)
    pthread_exit (NULL);
  unwind (n - 1);
}
#endif

static void *run (void *arg)
{
  switch (*(int *) arg)
    {
    case 0: if (deep (DEPTH) != DEPTH) abort (); break;
    case 1: if (shallow (20000) != 20000) abort (); break;
    case 2: if (spill (DEPTH, DEPTH, 0, 0, 0, 0, 0, DEPTH * 7, DEPTH * 8) != DEPTH) abort (); break;
    case 3:
      {
        struct wide w = build (DEPTH);
        for (int k = 0; k < 6; k++)
          if (w.v[k] != k + DEPTH)
            abort ();
        break;
      }
    case 4:
#ifdef VARIADIC
      if (vary (DEPTH, (long) DEPTH, (long) DEPTH + 1, (long) DEPTH + 2, (long) DEPTH + 3,
                (long) DEPTH + 4, (long) DEPTH + 5, (long) DEPTH + 6, (long) DEPTH + 7,
                DEPTH + 0.25) != DEPTH)
        abort ();
#endif
      break;
    case 5: if (grow (DEPTH) != DEPTH) abort (); break;
    case 6:
#ifdef ALIGNED
      if (align (DEPTH) != DEPTH) abort ();
#endif
      break;
    case 7: if (tail_a (DEPTH * 10, 0) != DEPTH * 10) abort (); break;
    case 8:
#ifdef NESTED
      if (outer (DEPTH) != DEPTH) abort ();
#endif
      break;
    case 9:
      if (setjmp (env) == 0)
        leap (DEPTH);
      if (shallow (100) != 100)
        abort ();
      break;
    case 10:
      {
        int v[32];
        for (int k = 0; k < 32; k++)
          v[k] = (k * 7) % 32;
        qsort (v, 32, sizeof v[0], order);
        for (int k = 0; k < 32; k++)
          if (v[k] != k)
            abort ();
        break;
      }
    case 11:
#ifdef CLEANUPS
      unwind (DEPTH);
#endif
      break;
    }
  return NULL;
}

int main (int argc, char **argv)
{
  int first = 0, last = 11;
  if (argc > 1)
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
#ifdef CLEANUPS
  if (first <= 11 && last >= 11 && cleaned != DEPTH + 1)
    abort ();
#endif
  puts ("ok");
  return 0;
}
