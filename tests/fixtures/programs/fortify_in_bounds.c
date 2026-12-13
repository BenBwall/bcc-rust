/* glibc's fortified calls within bounds run cleanly. Prints a checksum.
   GCC 13 and 14 stop two of these copies: into the strndup copy of an
   unterminated field (its object size is one short) and through a
   pointer moved back from a member to its structure (mode 1 answers 0
   in their dynamic form). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct rec { char name[8]; int tag; char tail[8]; };
static struct rec records[3];
static volatile size_t eight = 8, four = 4;

/* A custom allocator whose alloc_size is what the checks read. */
__attribute__ ((noinline, alloc_size (2, 1))) static void *
grab (size_t size, size_t count)
{
  return calloc (count, size);
}

int
main (void)
{
  char buf[16];
  struct rec r;
  char *p = r.name;
  memcpy (buf, "abcdefghijklmno", eight + eight);
  strcpy (p, "1234567");
  strcpy (r.tail, "abc");
  char *heap = malloc (eight);
  memset (heap, 'x', eight);
  snprintf (buf, sizeof buf, "%s-%s", r.name, r.tail);
  memcpy (&r.name[four], "xyz", 4);
  /* Up to the end of an alloc_size object, and from one past it. */
  char *grabbed = grab (eight, 2);
  memcpy (grabbed, "abcdefghijklmnop", 2 * eight);
  strcpy (grabbed + 8, "1234567");
  memset (grabbed + 2 * eight, 0, four - 4);
  unsigned sum = (unsigned char) grabbed[3] + (unsigned char) grabbed[9];
  free (grabbed);
  char field[2] = { 'p', 'q' };
  char *copy = strndup (field, sizeof field);
  memcpy (copy, "xy", four - 1);
  struct rec *rp = &records[four - 3];
  char *whole = rp->tail - __builtin_offsetof (struct rec, tail);
  strcpy (whole, "abcdefghijk");
  sum += (unsigned char) copy[1] + (unsigned char) rp->tail[2];
  free (copy);
  for (unsigned i = 0; i < sizeof buf && buf[i]; i++)
    sum = sum * 31 + (unsigned char) buf[i];
  for (unsigned i = 0; i < 8; i++)
    sum = sum * 31 + (unsigned char) heap[i] + (unsigned char) r.name[i];
  printf ("%u\n", sum);
  free (heap);
  return 0;
}
