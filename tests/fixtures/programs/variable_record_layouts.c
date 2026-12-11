/* Where GCC lays out a GNU record with members of variable size whose
   definition no evaluation reaches, and the bounds a type name in a
   member's type gives the record. GCC's `finish_struct` adds the layout as
   a statement before the statement or declaration the record is written
   in, so a constant `sizeof`, `_Alignof`, a `typeof` that is not variably
   modified and a prototype's parameter still evaluate the record's member
   bounds (but not a prototype's own bounds), while a `typeof` in a member's
   type counts where that type has variable size. GCC 13 prints what the
   test expects. */
#include <stdio.h>
static int log;
static int m(int n) {
  log = log * 10 + n;
  return 2;
}
static void show(const char *what) {
  printf("%s %d\n", what, log);
  log = 0;
}
int main(void) {
  int k = 3;
  (void)sizeof(struct { typeof(char[m(1)]) a; });
  show("typeof member");
  (void)sizeof(struct { char a[m(1)]; typeof(char[m(2)]) b; }[m(3)]);
  show("typeof member order");
  (void)sizeof(struct { typeof(char[m(1)]) a[m(2)]; char b[m(3)]; }[m(4)]);
  show("typeof member array");
  (void)sizeof(struct { typeof(char(*)[m(1)]) p; char b[m(2)]; }[m(3)]);
  show("typeof pointer member");
  (void)sizeof(struct { struct { typeof(char[m(1)]) b; } a; }[m(2)]);
  show("nested typeof member");
  {
    typedef char T[m(1)];
    (void)sizeof(struct { T a; } *);
  }
  show("typedef member");
  (void)sizeof(struct { char a[m(1)]; } *);
  show("sizeof pointer");
  (void)sizeof((struct { char a[m(1)]; } *)0);
  show("sizeof cast");
  (void)sizeof(struct { char a[m(1)]; } (*)[m(2)]);
  show("sizeof pointer to array");
  (void)_Alignof(struct { char a[m(1)]; }[m(2)]);
  show("alignof");
  typeof(sizeof(struct { char a[m(1)]; })) x = 0;
  show("typeof sizeof");
  (void)sizeof(struct { char a[sizeof(struct { char b[m(1)]; } *)]; }[m(2)]);
  show("nested sizeof pointer");
  void prototype(struct { char a[m(1)]; } (*p)[m(2)]);
  show("prototype");
  void outer(struct { char a[m(k)]; } *p);
  show("prototype reads a local");
  struct { void (*p)(struct { char a[m(1)]; } (*q)[m(2)]); char b[m(3)]; } y[m(4)];
  show("prototype in a member");
  if (k == 0)
    (void)sizeof(struct { char a[m(1)]; } *);
  show("not reached");
  printf("%d %d\n", (int)x, (int)sizeof y > 0);
  return 0;
}
