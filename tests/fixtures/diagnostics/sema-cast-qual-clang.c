// -Wcast-qual: a cast that drops a qualifier of what its operand points
// to, at any level, or adds one below a level that is not const.
typedef const char cc;
void f(const char *s, const void *v, volatile int *vi, const char **pp, char **q,
       const int (*a)[3], cc *t, char *const *cp, void (*fp)(void),
       const volatile int *cv, int *restrict *rr) {
  char *a1 = (char *)s;
  char *a2 = (char *)v;
  int *a3 = (int *)vi;
  char **a4 = (char **)pp;
  const char **a5 = (const char **)q;
  int (*a6)[3] = (int (*)[3])a;
  char *a7 = (char *)t;
  char **a8 = (char **)cp;
  long a9 = (long)s;
  void *a10 = (void *)s;
  int *a11 = (int *)cv;
  const char *const *a12 = (const char *const *)q;
  int **a13 = (int **)rr;
  char *a14 = (char *)(const char *)"x";
  unsigned char *a15 = (unsigned char *)s;
  void *a16 = (void *)fp;
  const char *a17 = (const char *)s;
  (void)a1; (void)a2; (void)a3; (void)a4; (void)a5; (void)a6; (void)a7; (void)a8;
  (void)a9; (void)a10; (void)a11; (void)a12; (void)a13; (void)a14; (void)a15;
  (void)a16; (void)a17;
}
