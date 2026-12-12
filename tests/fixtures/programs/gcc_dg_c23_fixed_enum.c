/* C23 enumerations with a fixed underlying type (N3220 §6.7.3.3): the
   enumeration is complete from its `:` on, has its underlying type's size
   and conversions, promotes as that type does, and its enumerators have
   the enumeration's type. A conversion to one whose underlying type is
   `bool` tests truth, also from a pointer under GCC's rules. Enumerations
   without a fixed type whose values do not fit `int` give their
   enumerators the enumeration's type once complete, and a definition
   repeated in its scope, or one in another scope with the same members, is
   the same or a compatible type (§6.2.7p1, §6.7.3.4p1). */
#include <stdio.h>

enum small : unsigned char { S0, S1 = 200, S2 };
enum wide : long long { W0 = -1, W1 = 1LL << 40 };
enum flag : bool { OFF, ON };
enum later : short;
enum later : short { L0 = sizeof (enum later) * 100, L1 = -L0 };
typedef enum quiet : signed char { Q0 = -128, Q1 = 127 } quiet;

enum big { B0 = 0x100000000, B1 };
enum colour { RED, GREEN = 4 };
enum colour { RED, GREEN = 4 };

struct bits {
  enum small s : 3;
  enum flag f : 1;
  enum quiet q : 4;
};

static enum flag folded = 5;
static enum flag from_address = &folded;
static enum small wrapped = 513;

static int count (enum small s) {
  switch (s) {
  case S0: return 0;
  case S1: return 1;
  case S2: return 2;
  }
  return -1;
}

static int inner_colour (enum colour *outer) {
  enum colour { RED, GREEN = 4 } *local = outer;
  return *local == GREEN;
}

int main (void) {
  volatile enum small s = S2;
  s++;
  s++;
  enum small t = S1;
  int promoted = t + t;
  volatile enum flag f = 42;
  int *p = &promoted;
  enum flag g = p;
  volatile enum quiet q = Q1;
  q++;
  struct bits b = { S2, ON, -3 };
  b.s += 5;
  enum colour c = GREEN;
  printf ("%zu %zu %zu %zu %zu\n", sizeof (enum small), sizeof (enum wide),
          sizeof (enum flag), sizeof (enum later), _Alignof (enum later));
  printf ("%d %d %d %d\n", (int) s, promoted, (int) f, (int) g);
  printf ("%d %d %lld %d\n", (int) q, L1, (long long) W1, Q0);
  printf ("%d %d %d\n", (int) b.s, (int) b.f, (int) b.q);
  printf ("%d %d %d %d\n", (int) folded, (int) from_address, (int) wrapped,
          count (S2));
  printf ("%d %d %zu %d\n", _Generic (S1, enum small: 1, default: 0),
          _Generic (+S1, int: 1, default: 0), sizeof (B1),
          _Generic (B0, enum big: 1, default: 0));
  printf ("%d %d\n", inner_colour (&c), _Generic (+ON, int: 1, default: 0));
  return 0;
}
