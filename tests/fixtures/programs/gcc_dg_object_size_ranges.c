/* GCC's static object-size bounds over runtime offsets and loops (a
   pointer stays within its object), through the C library calls that
   return their destination, and for strdup and strndup; with the GCC
   identity and optimization, as GCC 14 -O2 answers, except that GCC 14
   answers an unsigned index (unknown) and the fewest bytes left after a
   loop that steps back (0) less precisely than GCC 15's tests expect
   (builtin-object-size-1.c test12, builtin-object-size-3.c test9), as bcc
   answers. Prints "ok". */
typedef __SIZE_TYPE__ size_t;
extern void *malloc (size_t);
extern void free (void *);
extern void *memcpy (void *, const void *, size_t);
extern void *memset (void *, int, size_t);
extern char *strcpy (char *, const char *);
extern char *strdup (const char *);
extern char *strndup (const char *, size_t);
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

struct rec { char name[10]; int tag; char tail[10]; };
extern struct rec unsized[];
static _Complex double z;

__attribute__ ((noinline, noclone)) static void
offsets (unsigned off, int back, int n)
{
  char *heap = malloc (10);
  char buf[64];
  char *p = &buf[8];
  /* An unsigned index never moves the pointer back (GCC 15). */
  CHECK (__builtin_object_size (&heap[off], 0), 10);
  CHECK (__builtin_object_size (&heap[off], 2), 0);
  /* A loop that steps forward keeps the bytes at its entry as the most,
     one that steps back as the fewest (GCC 15). */
  for (int i = 0; i < n; i++)
    p += 4;
  CHECK (__builtin_object_size (p, 0), 56);
  CHECK (__builtin_object_size (p, 2), 0);
  char *q = &buf[60];
  for (int i = 0; i < back; i++)
    q--;
  CHECK (__builtin_object_size (q, 2), 4);
  CHECK (__builtin_object_size (q, 0), 64);
  /* An offset of unknown sign leaves the most unknown. */
  CHECK (__builtin_object_size (&buf[8] + back, 0), UNKNOWN);
  free (heap);
}

int
main (void)
{
  struct rec a;
  char *r = memcpy (&a.name[2], "x", 2);
  CHECK (__builtin_object_size (r, 0), sizeof a - 2);
  CHECK (__builtin_object_size (r, 1), 8);
  r = strcpy (r + 1, "y") + 1;
  CHECK (__builtin_object_size (r, 1), 6);
  r = memset (a.tail, 0, 4);
  CHECK (__builtin_object_size (r, 3), 10);

  const char *text = "abcdefghij";
  char *copy = strdup (text);
  CHECK (__builtin_object_size (copy, 0), 11);
  CHECK (__builtin_object_size (copy, 2), 11);
  free (copy);
  copy = strndup (text + 4, 3);
  CHECK (__builtin_object_size (copy, 0), 4);
  free (copy);
  char *unknown = malloc (32);
  strcpy (unknown, "abc");
  /* At most the source's 32 bytes and a terminator, should none of them
     be one (GCC 13 and 14 answer 32, one less than such a copy holds). */
  copy = strndup (unknown, 100);
  CHECK (__builtin_object_size (copy, 0), 33);
  CHECK (__builtin_object_size (copy, 2), 1);
  free (copy);
  copy = strdup (unknown);
  CHECK (__builtin_object_size (copy, 0), UNKNOWN);
  CHECK (__builtin_object_size (copy, 2), 1);
  free (copy);
  free (unknown);

  /* A part of a complex object is a subobject; an object of unknown size
     gives no answer in any mode, through `->` too. */
  double *part = &__imag__ z;
  CHECK (__builtin_object_size (part, 1), sizeof (double));
  CHECK (__builtin_object_size (&unsized->name[1], 1), UNKNOWN);
  CHECK (__builtin_object_size (&(unsized + 2)->tag, 3), 0);

  volatile unsigned off = 3;
  volatile int back = 2, n = 5;
  offsets (off, back, n);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
