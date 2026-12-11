/* The order in which a type name or a parameter's type evaluates the bounds
   of a GNU record with members of variable size that it defines and the
   bounds of its own declarator: as they are written, the record's first,
   in `sizeof`, a cast, a compound literal and `typeof`, for nested records,
   and in a parameter's type, whose member bounds may use earlier
   parameters. GCC 13 and 15 print what the test expects. */
#include <stdio.h>
static int log;
static int mark(int n) {
  log = log * 10 + n;
  return 2;
}
static void show(const char *what) {
  printf("%s %d\n", what, log);
  log = 0;
}
static void parameter(int n, struct { char a[mark(n)]; } (*q)[mark(9)]) {
  (void)q;
  show("parameter");
}
static void members(int n, int m, struct { char a[mark(n)]; char b[mark(m)]; } *q) {
  (void)q;
  show("members");
}
int main(void) {
  unsigned long size = sizeof(struct { char a[mark(1)]; }[mark(2)]);
  show("sizeof");
  void *cast = (struct { char a[mark(1)]; } (*)[mark(2)])0;
  show("cast");
  size += sizeof *(struct { char (*p)[mark(1)]; } (*)[mark(2)]){0};
  show("literal");
  size += sizeof(typeof(struct { char a[mark(1)]; }[mark(2)])[mark(3)]);
  show("typeof");
  size += sizeof(struct { struct { char b[mark(1)]; } x; char a[mark(2)]; }[mark(3)]);
  show("nested");
  parameter(4, 0);
  members(5, 6, 0);
  printf("%lu %d\n", size, cast == 0);
  return 0;
}
