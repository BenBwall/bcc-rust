/* Structure results returned straight from a call: the caller hands its
   own result object on, so with sibling calls each recursion below runs in
   one frame, DEPTH deep, register-class and memory-class alike. */
int printf(const char *, ...);

struct pair { long a, b; };
struct triple { long a, b, c; };

__attribute__((noinline)) struct pair pair_down(long n, long a, long b) {
  if (n == 0)
    return (struct pair){a, b};
  return pair_down(n - 1, b, a + 1);
}

__attribute__((noinline)) struct triple triple_down(long n, long a, long b, long c) {
  if (n == 0)
    return (struct triple){a, b, c};
  return (triple_down(n - 1, c, a, b + 1));
}

int main(void) {
  struct pair p = pair_down(DEPTH, 1, 2);
  struct triple t = triple_down(DEPTH, 1, 2, 3);
  printf("%ld %ld %ld %ld %ld\n", p.a, p.b, t.a, t.b, t.c);
  return 0;
}
