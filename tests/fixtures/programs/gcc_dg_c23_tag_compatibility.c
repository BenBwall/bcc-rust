/* C23 tag compatibility (N3220 §6.2.7p1, §6.7.3.4p1): a structure defined
   again in its scope with the same members is the same type, and one
   defined in an inner scope with corresponding members is compatible with
   the outer one; the composite of a pointer to an array of unknown size and
   one of variable length takes the variable length (C99 §6.2.7p3). */
#include <stdio.h>

typedef struct point { int x, y; } point;
typedef struct point { int x, y; } point;

struct list { struct list *next; int value; };

static int sum (struct list *head) {
  int total = 0;
  for (; head; head = head->next)
    total += head->value;
  return total;
}

struct holder { char (*row)[]; } outer;

static int inner_size (int n) {
  struct holder { char (*row)[n]; } local;
  char buffer[16];
  local.row = &buffer;
  typeof (*(1 ? &outer : &local)) both;
  return (int) sizeof (*both.row);
}

int main (void) {
  struct list { struct list *next; int value; } b = { 0, 2 }, a = { &b, 3 };
  struct list *head = &a;
  point p = { 4, 5 };
  struct point { int x, y; } q = p;
  struct anon { int tag; union { int i; float f; }; };
  struct anon { int tag; union { int i; float f; }; } u = { 1, { .i = 6 } };
  printf ("%d %d %d %d\n", sum (head), q.x + q.y, u.tag + u.i, inner_size (9));
  return 0;
}
