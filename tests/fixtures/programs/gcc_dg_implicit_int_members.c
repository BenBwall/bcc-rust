/* C89's implicit int in member declarations: a member written with
   qualifiers or attributes only is an int, a bit-field so written is a
   plain int bit-field (unsigned under -funsigned-bitfields), and a typedef
   name after the qualifiers is the member's type. Prints the members'
   values and sizes, and whether each bit-field is signed. */
int printf ();
typedef unused_type;
typedef short T;

struct s
{
  const a;
  volatile *p, b : 3;
  __attribute__ ((unused)) c : 4;
  const T;
  const T d;
  union
  {
    const e;
    volatile f[2];
  } u;
  unused_type g : 5;
};

main ()
{
  static int target = 42;
  struct s v = { 7, &target, -1, -1, 9, { 3 }, -1 };
  printf ("%d %d %d %d %d %d %d\n", v.a, *v.p, v.d, v.u.e, (int) sizeof v.a,
          (int) sizeof v.d, (int) sizeof v.u);
  printf ("%d%d%d\n", v.b < 0, v.c < 0, v.g < 0);
  return 0;
}
