/* __builtin_dynamic_object_size of a pointer that may point into one of
   several objects, or that a loop steps, answers for the object it points
   into at run time, as GCC 14 -O2 does: in every mode, for a member too;
   a strdup copy of a string that is not constant has strlen + 1 bytes, and
   a strndup copy of a runtime count at most the count plus one, no more
   than its source holds plus one, and at least its terminator. Prints
   "ok". */
typedef __SIZE_TYPE__ size_t;
extern void *malloc (size_t);
extern void free (void *);
extern char *strdup (const char *);
extern char *strndup (const char *, size_t);
extern char *strcpy (char *, const char *);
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

struct rec { char name[10]; int tag; char tail[10]; };

__attribute__ ((noinline, noclone)) static void
choose (int which, size_t n)
{
  char buf[16];
  struct rec r;
  char *p = which ? malloc (n) : buf + 4;
  CHECK (__builtin_dynamic_object_size (p, 0), which ? n : 12);
  CHECK (__builtin_dynamic_object_size (p, 2), which ? n : 12);
  char *q = which ? &r.name[2] : r.tail + 1;
  CHECK (__builtin_dynamic_object_size (q, 1), which ? 8 : 9);
  CHECK (__builtin_dynamic_object_size (q, 0), which ? sizeof r - 2 : sizeof r - 17);
  if (which)
    free (p);
}

__attribute__ ((noinline, noclone)) static void
step (int count)
{
  char buf[64];
  char *p = &buf[8];
  for (int i = 0; i < count; i++)
    p += 4;
  CHECK (__builtin_dynamic_object_size (p, 0), 56 - 4 * (size_t) count);
  char *q = &buf[60];
  for (int i = 0; i < count; i++)
    q--;
  CHECK (__builtin_dynamic_object_size (q, 2), 4 + (size_t) count);
}

static volatile size_t all_ones = (size_t) -1;

__attribute__ ((noinline, noclone)) static void
bounded_copies (const char *text, size_t n)
{
  char *copy = strndup (text, n);
  CHECK (__builtin_dynamic_object_size (copy, 0), n + 1);
  CHECK (__builtin_dynamic_object_size (copy, 2), 1);
  free (copy);
  char local[8] = "abcdefg";
  copy = strndup (local, n);
  CHECK (__builtin_dynamic_object_size (copy, 0), n + 1 < 9 ? n + 1 : 9);
  free (copy);
  /* A count of all ones bounds nothing: the sum would wrap to 0. */
  copy = strndup (text, all_ones);
  CHECK (__builtin_dynamic_object_size (copy, 0), (size_t) -1);
  free (copy);
}

int
main (void)
{
  volatile int one = 1, zero = 0, five = 5;
  choose (one, 21);
  choose (zero, 21);
  step (five);
  char *text = malloc (32);
  strcpy (text, "hello world");
  char *copy = strdup (text);
  CHECK (__builtin_dynamic_object_size (copy, 0), 12);
  CHECK (__builtin_dynamic_object_size (copy, 2), 12);
  free (copy);
  bounded_copies (text, 4);
  bounded_copies (text, 20);
  free (text);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
