/* GCC's hardbool attribute: the type errors, argument errors and
   conversion warnings GCC 14 reports, and bcc's refusals. */
typedef _Bool __attribute__ ((__hardbool__)) on_bool;
typedef double __attribute__ ((__hardbool__)) on_double;
typedef _Complex int __attribute__ ((__hardbool__)) on_complex;
enum incomplete;
typedef enum incomplete __attribute__ ((__hardbool__)) on_enum;
struct record;
typedef struct record __attribute__ ((__hardbool__)) on_record;
typedef int *__attribute__ ((hardbool)) on_pointer;
typedef int __attribute__ ((hardbool)) on_array[2];
typedef int __attribute__ ((hardbool (0, 0))) same;
typedef int __attribute__ ((hardbool (1, 2, 3))) three;
int n;
typedef int __attribute__ ((hardbool (n))) variable;
typedef int __attribute__ ((hardbool (1.5))) floating;
typedef signed char __attribute__ ((hardbool (300))) wide;
typedef int __attribute__ ((hardbool (0, 0x100000000))) collapsed;
typedef unsigned char __attribute__ ((hardbool (-1))) wraps;
typedef int __attribute__ ((hardbool)) twice __attribute__ ((hardbool));
int __attribute__ ((hardbool)) function (void) { return 1; }

typedef int __attribute__ ((__hardbool__ (4, 16))) hb4x;
struct s {
  hb4x m:2;
  signed char __attribute__ ((hardbool ('a', 'b'))) f:1;
};

hb4x __attribute__ ((vector_size (4 * sizeof (hb4x)))) vector;

typedef unsigned char __attribute__ ((hardbool (0x5a))) hb;
struct other { int x; } other;
hb take (hb);
hb
conversions (hb *p, void *q)
{
  hb b = q;
  *p = other;
  take (q);
  ++*p;
  (*p)--;
  *p |= 1;
  *p += 2;
  return q;
}

int subscript (int *a, hb b) { return a[b] + b[a]; }
int old_style (b) hb b; { return b; }
