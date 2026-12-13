/* Object sizes of variable length arrays and of GNU structures with
   members of variable size, as GCC 14 -O2 answers them where those answers
   are bounds: a member lies at an offset known at run time, so the dynamic
   builtin answers the bytes after it (not the whole structure, whose
   fewest bytes would then exceed what is left); a member of variable size
   has no known fewest bytes of its own (mode 3); a conditional between a
   variable length array and another object answers for the one chosen;
   and a member of an element at a runtime index has the fewer of its own
   bytes and the array's after it (GCC's builtin-dynamic-object-size-0 also
   checks an index past the end, which leaves none). Prints "ok". */
typedef __SIZE_TYPE__ size_t;
extern void *malloc (size_t);
extern void free (void *);
extern int printf (const char *, ...);

static int failures;
#define CHECK(expr, expected)                                             \
  do {                                                                    \
    size_t got_ = (expr), want_ = (expected);                             \
    if (got_ != want_) {                                                  \
      printf ("line %d: %s = %zu, expected %zu\n", __LINE__, #expr, got_, \
              want_);                                                     \
      failures++;                                                         \
    }                                                                     \
  } while (0)
#define DYNAMIC(p, a, b, c, d)                                            \
  do {                                                                    \
    CHECK (__builtin_dynamic_object_size (p, 0), a);                      \
    CHECK (__builtin_dynamic_object_size (p, 1), b);                      \
    CHECK (__builtin_dynamic_object_size (p, 2), c);                      \
    CHECK (__builtin_dynamic_object_size (p, 3), d);                      \
  } while (0)

__attribute__ ((noinline)) static void
members (size_t n)
{
  struct S { char a[n]; unsigned long long b; int c; char d[2 * n]; } s;
  size_t after_b = sizeof s - __builtin_offsetof (struct S, b);
  size_t after_c = sizeof s - __builtin_offsetof (struct S, c);
  size_t after_d = sizeof s - __builtin_offsetof (struct S, d);
  DYNAMIC (&s.b, after_b, 8, after_b, 8);
  DYNAMIC (&s.c, after_c, 4, after_c, 4);
  DYNAMIC (s.d, after_d, after_d, after_d, 0);
  DYNAMIC (&s.d[3], after_d - 3, after_d - 3, after_d - 3, 0);
  DYNAMIC (s.a, sizeof s, sizeof s, sizeof s, 0);
}

__attribute__ ((noinline)) static size_t
choose (size_t n, int which)
{
  char *a = malloc (n);
  char b[n / 2];
  size_t size = __builtin_dynamic_object_size (which ? b : (void *) &a, 0);
  free (a);
  return size;
}

struct rec { int x; char c[16]; };

__attribute__ ((noinline)) static size_t
element (size_t n, size_t index, int mode)
{
  struct rec v[n];
  return mode == 1 ? __builtin_dynamic_object_size (&v[index].c[4], 1)
                   : __builtin_dynamic_object_size (&v[index].c[4], 3);
}

int
main (void)
{
  volatile size_t n = 64, size = 128;
  volatile int one = 1, zero = 0;
  members (n);
  CHECK (choose (size, one), 64);
  CHECK (choose (size, zero), sizeof (char *));
  CHECK (element (42, 4, 1), 12);
  CHECK (element (42, 4, 3), 12);
  CHECK (element (2, 1, 1), 12);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
