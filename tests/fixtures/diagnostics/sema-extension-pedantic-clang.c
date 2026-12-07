/* Clang's `__extension__` silences the extension diagnostics that are off by
   default, in its operand and in a declaration or function definition whose
   specifiers it marks. */
void *loud_arith(void *p) { return p + 1; }
void *quiet_arith(void *p) { return __extension__ (p + sizeof(void)); }
__extension__ void *quiet_arith_definition(void *p) { return p + 1; }
union cast_union { int i; float f; };
union cast_union loud_cast(int i) { return (union cast_union)i; }
union cast_union quiet_cast(int i) { return __extension__ (union cast_union)i; }
/* A conversion that follows the operand is reported; a mark silences it. */
void function(void);
void *loud_conversion = __extension__ function;
__extension__ void *quiet_conversion = function;
/* A marked member silences its own bit-field width, and a marked assertion
   its own expression. */
struct member_widths { __extension__ int quiet : (int)(1.5 * 2); int loud : (int)(1.5 * 2); };
__extension__ _Static_assert((int)(1.0 + 1), "quiet");
_Static_assert((int)(1.0 + 1), "loud");
/* So is a value folded from an address, whose `-Wtautological-pointer-compare`
   is no extension diagnostic and stays. */
int object;
__extension__ enum { quiet_address = &object != 0 };
/* What Clang warns of by default stays reported: an ordered comparison of
   function pointers, a typedef redefinition before C11, a structure with a
   flexible array member inside a structure, and a folded array bound. */
int loud_order(void (*f)(void), void (*g)(void)) { return __extension__ (f < g); }
typedef int loud_typedef;
__extension__ typedef int loud_typedef;
struct flexible { int n; int a[]; };
__extension__ struct loud_nested { struct flexible f; int z; };
__extension__ static int loud_bound[(int)(1.0 + 1)];
/* A flexible array member in a union is reported when the union ends, so a
   mark on the member does not silence it and one on the declaration does. */
union loud_union { int n; __extension__ int a[]; };
__extension__ union quiet_union { int n; int a[]; };
