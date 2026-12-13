/* A recursion whose calls are in tail position: as sibling calls, every
   level runs in the same frame, so a leaf call made at two depths finds its
   local at the same address, and the return address the callee sees is the
   one its caller's caller pushed. */
int printf (const char *, ...);

static char *first;
static void *returned;

__attribute__ ((noinline)) void
leaf (int depth)
{
  char here[1];
  if (depth == 0)
    first = here;
  else if (first != here)
    printf ("frame moved at depth %d\n", depth);
}

__attribute__ ((noinline)) int
check (int value)
{
  if (__builtin_return_address (0) != returned)
    printf ("returns elsewhere\n");
  return value;
}

int (*volatile target) (int) = check;

void down (int depth);

__attribute__ ((noinline)) void
across (int depth)
{
  if (depth == 0 || depth == 6)
    leaf (depth);
  if (depth == 10)
    return;
  down (depth + 1);
}

__attribute__ ((noinline)) void
down (int depth)
{
  across (depth + 1);
}

__attribute__ ((noinline)) int
through (int value)
{
  returned = __builtin_return_address (0);
  return target (value + 1);
}

int
main (void)
{
  across (0);
  printf ("%d\n", through (41));
  return 0;
}
