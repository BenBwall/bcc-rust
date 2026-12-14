/* Each `__builtin_call_with_static_chain` passes its chain to its own call,
   in `%r10`, however the builtins nest: in an argument, in the chain, in the
   callee, under `?:`, a comma or a statement expression.  The calls go
   through pointers, where GCC and Clang pass the chain too.  */
#include <stdio.h>

static int a, b, c;

__attribute__ ((noinline)) static void *
chain (void)
{
  void *p;
  __asm__ ("movq %%r10, %0" : "=r" (p));
  return p;
}

__attribute__ ((noinline)) static int
outer (void *arg)
{
  void *p;
  __asm__ ("movq %%r10, %0" : "=r" (p));
  return p == &a && arg == &b;
}

static int (*pick (void)) (void *)
{
  return outer;
}

static void *(*volatile f) (void) = chain;
static int (*volatile g) (void *) = outer;
static int (*(*volatile pk) (void)) (void *) = pick;

int
main (int argc, char **argv)
{
  (void) argv;
  int in_argument
    = __builtin_call_with_static_chain (g (__builtin_call_with_static_chain (f (), &b)), &a);
  void *in_chain = __builtin_call_with_static_chain (
    f (), __builtin_call_with_static_chain (f (), &c));
  void *in_conditional = argc > 0 ? __builtin_call_with_static_chain (f (), &a)
                                  : __builtin_call_with_static_chain (f (), &b);
  int after_comma = __builtin_call_with_static_chain (
    g ((__builtin_call_with_static_chain (f (), &c), &b)), &a);
  int in_statement = __builtin_call_with_static_chain (
    g (({
      void *t = __builtin_call_with_static_chain (f (), &c);
      t == &c ? (void *) &b : (void *) 0;
    })),
    &a);
  int in_callee = __builtin_call_with_static_chain (
    (__builtin_call_with_static_chain (pk (), &c)) (&b), &a);
  printf ("%d %d %d %d %d %d\n", in_argument, in_chain == &c, in_conditional == &a,
          after_comma, in_statement, in_callee);
  return 0;
}
