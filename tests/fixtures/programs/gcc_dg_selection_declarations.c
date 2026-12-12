/* C2y if and switch declarations (N3356): a header without an expression
   tests the declared object's value, an array's decayed address, and a
   switch promotes it; the declaration runs before the condition, also
   when the condition is constant, and its name is in scope in each arm. */
#include <stdio.h>

static int calls;
static int next (int v) { calls++; return v; }

static int test_if (int v) {
  int r = 0;
  if (int i = next (v))
    r += i;
  else
    r -= 100 + i;
  if (static int s = 3)
    r += s++;
  if (long l = v; l > 1)
    r += 10;
  if (int a[] = { v, 2 })
    r += a[1];
  if (char *p = 0)
    r += 1000;
  if (_Atomic int at = v)
    r += at;
  if (double d = v / 4.0)
    r += 7;
  if (int k = next (v); 1)
    r += k;
  return r;
}

static int test_switch (short v) {
  switch (short s = v) {
  case -1:
    return 1;
  case 40000 - 65536:
    return 2;
  default:
    return s;
  }
}

static int test_switch_expression (int v) {
  switch (unsigned char c = v; c + 1) {
  case 256:
    return c;
  default:
    return -1;
  }
}

int main (void) {
  int a = test_if (0);
  int b = test_if (5);
  printf ("%d %d %d\n", a, b, calls);
  printf ("%d %d %d %d\n", test_switch (-1), test_switch (40000 - 65536),
          test_switch (9), test_switch_expression (511));
  return 0;
}
