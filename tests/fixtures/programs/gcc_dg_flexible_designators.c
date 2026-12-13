/* GCC lets a designator lead into the flexible array member of a static
   object's own initializer (`.b[2] = 'a'`), which then extends the member
   as an element of its list would; a later list or string for the whole
   member replaces what came before, its extent included.  */
#include <stdio.h>

struct T
{
  int a;
  char b[];
};

struct T t1 = { .a = 1, .b = "abcd", .b[0] = '2' };
struct T t2 = { .a = 2, .b[2] = 'a' };
struct T t3 = { .a = 3, .b[2] = 'c', .b[1] = 'x', .b[0] = 'a', .b[1] = 'b' };
struct T t4 = { 4, .b[0 ... 3] = 7 };
struct T t5 = { 5, .b[4] = 'x', .b = "q" };
static struct T t6 = { 6, .b = { 1, 2 }, .b[1] = 9 };

static void
show (const struct T *t, int n)
{
  printf ("%d:", t->a);
  for (int i = 0; i < n; i++)
    printf (" %d", t->b[i]);
  printf ("\n");
}

int
main (void)
{
  static struct T local = { 7, .b[1] = 4 };
  show (&t1, 5);
  show (&t2, 3);
  show (&t3, 3);
  show (&t4, 4);
  show (&t5, 2);
  show (&t6, 2);
  show (&local, 2);
  return 0;
}
