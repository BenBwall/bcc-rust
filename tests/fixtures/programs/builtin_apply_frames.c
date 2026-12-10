/* GCC's __builtin_apply_args, __builtin_apply and __builtin_return (GCC
   manual, "Constructing Calls") where the frame matters: a hundred thousand
   calls from one frame, a variable-length array and a va_list beside the
   call, a function that calls itself through its own block, and 8 kB of
   stack arguments. Unlike builtin_apply.c this reads GCC's x86-64 block
   layout, which bcc shares: the first word of the argument block points at
   the stack arguments, and the first word of the result block is %rax. It
   prints what GCC 13 prints at -O0 and -O2 (builtin_apply_frames.expected). */
int printf(const char *, ...);
#define NOINLINE __attribute__((noinline))

NOINLINE static long step(long total, long i, long a7, long a8, long a9, long a10, long a11,
                          long a12)
{
  return total + i + a12;
}

/* A hundred thousand calls from one frame: the stack must not grow. */
NOINLINE static long loop(long total, long i, long a7, long a8, long a9, long a10, long a11,
                          long a12)
{
  void *arguments = __builtin_apply_args();
  long sum = 0;
  char *low = 0;
  for (int n = 0; n < 100000; n++) {
    long *result = __builtin_apply((void (*)())step, arguments, 16);
    char here;
    if (n == 0)
      low = &here;
    sum += result[0] + (low != &here);
  }
  return sum;
}

/* A variable-length array around the call, read afterwards. */
NOINLINE static long fill(int n, long seed)
{
  return n * 1000 + seed;
}
NOINLINE static long with_array(int n, long seed)
{
  long values[n];
  for (int i = 0; i < n; i++)
    values[i] = seed + i;
  long *result = __builtin_apply((void (*)())fill, __builtin_apply_args(), 0);
  long sum = *result;
  for (int i = 0; i < n; i++)
    sum += values[i];
  return sum;
}

/* A variadic function that reads its own list, then forwards. */
NOINLINE static long tail(const char *tag, ...)
{
  __builtin_va_list list;
  __builtin_va_start(list, tag);
  long sum = tag[0];
  for (int i = 0; i < 7; i++)
    sum = sum * 3 + __builtin_va_arg(list, long);
  __builtin_va_end(list);
  return sum;
}
NOINLINE static long peek(const char *tag, ...)
{
  __builtin_va_list list;
  __builtin_va_start(list, tag);
  long first = __builtin_va_arg(list, long);
  __builtin_va_end(list);
  long *result = __builtin_apply((void (*)())tail, __builtin_apply_args(), 16);
  return *result + first * 1000000;
}

/* A forwarder that calls itself through the block with one argument
   changed in place. */
NOINLINE static long down(long n, long sum, long pad1, long pad2, long pad3, long pad4, long n7)
{
  if (n7 == 0)
    return sum;
  long *block = __builtin_apply_args();
  /* The seventh argument is the first on the stack, which the block's
     first word points at. */
  long *stack = (long *)block[0];
  stack[0] = n7 - 1;
  __builtin_return(__builtin_apply((void (*)())down, block, 8));
}

/* A structure too large for registers, twice, with a 4 kB copy. */
struct page { long words[512]; };
NOINLINE static long pick(struct page p, struct page q, int i)
{
  return p.words[i] * 7 + q.words[511 - i];
}
NOINLINE static long forward_pick(struct page p, struct page q, int i)
{
  __builtin_return(__builtin_apply((void (*)())pick, __builtin_apply_args(), 2 * sizeof(struct page)));
}

int main(void)
{
  printf("loop %ld\n", loop(1, 2, 3, 4, 5, 6, 7, 8));
  printf("array %ld\n", with_array(5, 11));
  printf("peek %ld\n", peek("t", 1L, 2L, 3L, 4L, 5L, 6L, 7L));
  printf("down %ld\n", down(5, 77, 0, 0, 0, 0, 9));
  static struct page p, q;
  for (int i = 0; i < 512; i++) {
    p.words[i] = i;
    q.words[i] = 3 * i;
  }
  printf("pick %ld\n", forward_pick(p, q, 100));
  return 0;
}
