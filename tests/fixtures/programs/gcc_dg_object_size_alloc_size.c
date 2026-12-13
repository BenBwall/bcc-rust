/* GNU alloc_size sizes the object a call returns, for
   __builtin_object_size and __builtin_dynamic_object_size in every mode, as
   GCC 14 -O2 answers: on a function, a pointer to one, a typedef of either
   and a member, with one or two size arguments; calloc of runtime counts is
   sized at run time. An overflowing product, or a size above PTRDIFF_MAX,
   says nothing: never the small number it wraps to (GCC answers that).
   Prints "ok". */
typedef __SIZE_TYPE__ size_t;
extern void *malloc (size_t);
extern void *calloc (size_t, size_t);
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
#define STATIC(p, a, b, c, d)                                             \
  do {                                                                    \
    CHECK (__builtin_object_size (p, 0), a);                              \
    CHECK (__builtin_object_size (p, 1), b);                              \
    CHECK (__builtin_object_size (p, 2), c);                              \
    CHECK (__builtin_object_size (p, 3), d);                              \
  } while (0)
#define DYNAMIC(p, a, b, c, d)                                            \
  do {                                                                    \
    CHECK (__builtin_dynamic_object_size (p, 0), a);                      \
    CHECK (__builtin_dynamic_object_size (p, 1), b);                      \
    CHECK (__builtin_dynamic_object_size (p, 2), c);                      \
    CHECK (__builtin_dynamic_object_size (p, 3), d);                      \
  } while (0)
#define UNKNOWN ((size_t) -1)

/* Each allocator hands out more than it says: the attribute's size is the
   object's. */
__attribute__ ((noinline, alloc_size (1))) static void *
one (size_t n)
{
  return malloc (n + 16);
}

__attribute__ ((noinline, alloc_size (2, 1))) static void *
two (size_t count, size_t size)
{
  (void) count;
  (void) size;
  return malloc (64);
}

__attribute__ ((noinline, alloc_size (1))) static void *
narrow (int n)
{
  (void) n;
  return malloc (64);
}

typedef void *(allocator_t) (size_t) __attribute__ ((alloc_size (1)));
void *(*pointer) (size_t) __attribute__ ((alloc_size (1)));
struct pool { void *(*get) (size_t, size_t) __attribute__ ((alloc_size (1, 2))); };

__attribute__ ((noinline)) static void *
plain (size_t n)
{
  return malloc (n + 16);
}

__attribute__ ((noinline)) static void *
plain2 (size_t a, size_t b)
{
  return malloc (a * b + 16);
}

__attribute__ ((noinline)) static void
through_typedef (allocator_t *get, size_t n)
{
  char *p = get (n);
  DYNAMIC (p + 1, n - 1, n - 1, n - 1, n - 1);
  free (p);
}

__attribute__ ((noinline)) static void
constants (void)
{
  char *p = one (10);
  STATIC (p, 10, 10, 10, 10);
  STATIC (p + 4, 6, 6, 6, 6);
  free (p);
  p = two (3, 4);
  STATIC (p, 12, 12, 12, 12);
  free (p);
  /* A product that wraps, and a negative size: nothing is known. */
  p = two ((size_t) 1 << 63, 2);
  STATIC (p, UNKNOWN, UNKNOWN, 0, 0);
  free (p);
  p = narrow (-3);
  STATIC (p, UNKNOWN, UNKNOWN, 0, 0);
  free (p);
}

__attribute__ ((noinline)) static void
runtime (size_t n, size_t m, size_t huge, int negative)
{
  char *p = one (n);
  STATIC (p, UNKNOWN, UNKNOWN, 0, 0);
  DYNAMIC (p, n, n, n, n);
  DYNAMIC (p + 3, n - 3, n - 3, n - 3, n - 3);
  free (p);
  p = two (n, m);
  DYNAMIC (p, n * m, n * m, n * m, n * m);
  free (p);
  /* An overflowing product: no small definite size. */
  p = two (huge, 2);
  CHECK (__builtin_dynamic_object_size (p, 0) >= huge, 1);
  CHECK (__builtin_dynamic_object_size (p, 2), 0);
  free (p);
  p = narrow (negative);
  CHECK (__builtin_dynamic_object_size (p, 0) >= huge, 1);
  CHECK (__builtin_dynamic_object_size (p, 2), 0);
  free (p);
  p = calloc (n, m);
  DYNAMIC (p + 1, n * m - 1, n * m - 1, n * m - 1, n * m - 1);
  free (p);
  p = calloc (huge, 4);
  CHECK (__builtin_dynamic_object_size (p, 0) >= huge, 1);
  CHECK (__builtin_dynamic_object_size (p, 2), 0);
  free (p);
  p = __builtin_alloca_with_align (n, 64);
  DYNAMIC (p, n, n, n, n);
}

__attribute__ ((noinline)) static void
pointers (size_t n, size_t m)
{
  pointer = plain;
  char *p = pointer (n);
  DYNAMIC (p, n, n, n, n);
  free (p);
  p = (*pointer) (7);
  STATIC (p, 7, 7, 7, 7);
  free (p);
  struct pool pool = { plain2 };
  p = pool.get (n, m);
  DYNAMIC (p, n * m, n * m, n * m, n * m);
  free (p);
  through_typedef (plain, n);
}

int
main (void)
{
  volatile size_t n = 24, m = 3, huge = (size_t) 1 << 63;
  volatile int negative = -5;
  constants ();
  runtime (n, m, huge, negative);
  pointers (n, m);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
