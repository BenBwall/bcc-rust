/* Which trailing arrays reached through a pointer count as flexible for
   __builtin_object_size mode 1 at each -fstrict-flex-arrays level (LEVEL):
   at 0 every one, at 1 [1], [0] and [], at 2 [0] and [], at 3 only [];
   a member's strict_flex_array attribute overrides the level. Prints "ok"
   when optimized, as GCC 14 -O2 answers. */
typedef __SIZE_TYPE__ size_t;
extern int printf (const char *, ...);

#define UNKNOWN ((size_t) -1)
#define FLEX(level, size) (LEVEL <= (level) ? UNKNOWN : (size))

struct four { int n; int a[4]; };
struct one { int n; int a[1]; };
struct zero { int n; int a[0]; };
struct none { int n; int a[]; };
struct pinned { int n; int a[4] __attribute__ ((strict_flex_array (0))); };

static int failures;
#define CHECK(expr, expected)                                             \
  do {                                                                    \
    if ((expr) != (expected)) {                                           \
      printf ("line %d: %s = %zu\n", __LINE__, #expr, (size_t) (expr));   \
      failures++;                                                         \
    }                                                                     \
  } while (0)

__attribute__ ((noinline)) static void
check (struct four *f, struct one *o, struct zero *z, struct none *n, struct pinned *p)
{
  CHECK (__builtin_object_size (f->a, 1), FLEX (0, 16));
  CHECK (__builtin_object_size (o->a, 1), FLEX (1, 4));
  CHECK (__builtin_object_size (z->a, 1), FLEX (2, 0));
  CHECK (__builtin_object_size (n->a, 1), UNKNOWN);
  CHECK (__builtin_object_size (p->a, 1), UNKNOWN);
  CHECK (__builtin_object_size (&f->n, 1), 4);
}

int
main (void)
{
  struct four f;
  struct one o;
  struct zero z;
  struct none n;
  struct pinned p;
  check (&f, &o, &z, &n, &p);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
