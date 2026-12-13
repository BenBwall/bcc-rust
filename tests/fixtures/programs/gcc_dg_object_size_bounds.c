/* Answers bcc keeps within the bytes left where GCC 13 and 14 do not:
   a strndup copy of an unterminated field, a pointer moved back from a
   member to its structure (container_of), and a member of a union at a
   runtime index of an array of unions. Modes 0 and 1 never answer fewer
   bytes than are left, modes 2 and 3 never more. Prints "ok". */
typedef __SIZE_TYPE__ size_t;
extern char *strndup (const char *, size_t);
extern void free (void *);
extern int printf (const char *, ...);

#define UNKNOWN ((size_t) -1)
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

struct S { char a[4]; char b[12]; int n; };
static struct S arr[3];
union U { char x[4]; char y[16]; };
static union U ua[3];

__attribute__ ((noinline, noclone)) static void
copies (void)
{
  /* "xy" and a terminator: GCC answers 2. */
  char field[2] = { 'x', 'y' };
  char *copy = strndup (field, sizeof field);
  CHECK (__builtin_object_size (copy, 0), 3);
  CHECK (__builtin_object_size (copy, 1), 3);
  CHECK (__builtin_object_size (copy, 2), 1);
  CHECK (__builtin_dynamic_object_size (copy, 1), 3);
  free (copy);
}

__attribute__ ((noinline, noclone)) static void
containers (int i)
{
  struct S *sp = &arr[i];
  char *whole = sp->b - __builtin_offsetof (struct S, b);
  /* Before its member, the pointer names the structure: never 0 for the
     most (GCC answers 12 in mode 1). */
  CHECK (__builtin_object_size (whole, 1), UNKNOWN);
  CHECK (__builtin_dynamic_object_size (whole, 1), sizeof arr - i * sizeof (struct S));
  CHECK (__builtin_object_size (whole, 3), 0);
}

__attribute__ ((noinline, noclone)) static void
unions (int i)
{
  union U *pu = &ua[i];
  /* The most is the rest of the array, the fewest the member's (GCC's
     dynamic mode 3 answers the rest of the array too). */
  CHECK (__builtin_dynamic_object_size (pu->x, 1), sizeof ua - i * sizeof (union U));
  CHECK (__builtin_dynamic_object_size (pu->x, 3), 4);
  CHECK (__builtin_dynamic_object_size (&pu->y[4], 3), 12);
  CHECK (__builtin_object_size (&pu->y[4], 3), 0);
}

int
main (void)
{
  volatile int one = 1;
  copies ();
  containers (one);
  unions (one);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
