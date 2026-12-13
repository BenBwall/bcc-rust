/* glibc's fortified calls within bounds run cleanly. Prints a checksum. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct rec { char name[8]; int tag; char tail[8]; };
static volatile size_t eight = 8, four = 4;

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
  unsigned sum = 0;
  for (unsigned i = 0; i < sizeof buf && buf[i]; i++)
    sum = sum * 31 + (unsigned char) buf[i];
  for (unsigned i = 0; i < 8; i++)
    sum = sum * 31 + (unsigned char) heap[i] + (unsigned char) r.name[i];
  printf ("%u\n", sum);
  free (heap);
  return 0;
}
