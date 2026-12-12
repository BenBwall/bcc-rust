/* Enumerator values and types that review found wrong (N3220 §6.7.3.3):
   a value from a bit-precise expression keeps its value and type while the
   list is open; an implicit value past `long long` fits `unsigned long`;
   fixed `unsigned __int128` enumerations hold their full range, implicit
   values included; a fixed enumeration's 33-bit bit-field promotes as an
   integer bit-field of that width does under GCC's rules; a wide
   enumeration defined again types its enumerators as the first definition
   did while its list is open; two opaque `enum E : int;` are compatible;
   GCC ignores `aligned` on a fixed enumeration. Records with a member of
   variable size are compatible only when every input to their layout is
   the same (§6.2.7p1). */
#include <stdio.h>

enum bits { BA = (unsigned _BitInt (33)) 0x100000000ULL,
            BB = _Generic (BA, unsigned _BitInt (33): 1, default: 0) };
enum past { PA = 0x7fffffffffffffff, PB };
enum top : unsigned __int128 { TA = ((unsigned __int128) 1 << 127) - 1, TB };
enum high : unsigned __int128 { HA = (unsigned __int128) 1 << 127 };
enum wide { WA = 0x80000000, WB = sizeof (WA), WC = -0x80000001L };
enum wide { WA = 0x80000000, WB = sizeof (WA), WC = -0x80000001L };
enum __attribute__ ((aligned (8))) opaque : int;
enum ull : unsigned long long { U0, U1 };
struct field { enum ull en : 33; unsigned long long ul : 33; };

static int opaque_compatible (void) {
  enum opaque *outer = 0;
  {
    enum opaque : int;
    return _Generic (outer, enum opaque *: 1, default: 0);
  }
}

typedef struct vla { char x[1]; unsigned a : 1, b : 1; char c; } vla;
static int vla_compatible (int n) {
  struct vla { char x[n]; unsigned a : 1, b : 1 __attribute__ ((aligned (4))); char c; };
  struct same { char x[n]; unsigned a : 1, b : 1; char c; };
  return __builtin_types_compatible_p (struct vla, vla) * 10
         + __builtin_types_compatible_p (struct same, struct same);
}

int main (void) {
  struct field s = { U1, 1 };
  printf ("%llu %d %llu %d\n", (unsigned long long) BA, BB,
          (unsigned long long) PB, (int) sizeof (PB));
  printf ("%llx %llx\n", (unsigned long long) (TB >> 64),
          (unsigned long long) (HA >> 64));
  printf ("%llu %llu\n", (unsigned long long) ~s.en,
          (unsigned long long) ~s.ul);
  printf ("%d %d %d %d\n", WB, opaque_compatible (), (int) _Alignof (enum opaque),
          vla_compatible (1));
  return 0;
}
