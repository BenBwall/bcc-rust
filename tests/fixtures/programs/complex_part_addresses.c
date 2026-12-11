/* The address of a GNU `__real__` or `__imag__` part: of a complex
   object, a part of it, and of a real one, the object itself (`__imag__`
   of a real object is no lvalue). Automatic, parameter, static and
   global objects, members and array elements; GCC and Clang agree. */
#include <stdio.h>
struct s { double m; int a[2]; double _Complex z; _Complex int zi[2]; };
double gd = 1;
int gi = 2;
double _Complex gz = 3.0 + 4.0i;
_Complex int gzi = 5 + 6i;
struct s gs = { 7, { 8, 9 }, 10.0 + 11.0i, { 12 + 13i, 14 + 15i } };
double _Complex garr[2] = { 16.0 + 17.0i, 18.0 + 19.0i };

static void bump(double *p, int *q) { *p += 0.5; *q += 1; }

static int parameters(double d, int i, float _Complex fz) {
  bump(&__real__ d, &__real__ i);
  float *re = &__real__ fz, *im = &__imag__ fz;
  *re += 1; *im += 2;
  printf("parameters: %g %d %g %g\n", d, i, __real__ fz, __imag__ fz);
  return re + 1 == im;
}

int main(void) {
  double d = 1; int i = 2; long double ld = 3; float f = 4; char c = 5;
  double _Complex z = 1.5 + 2.5i;
  _Complex int zi = 3 + 4i;
  long double _Complex lz = 5 + 6i;
  struct s s = { 7, { 8, 9 }, 10.5 + 11.5i, { 12 + 13i, 14 + 15i } };
  double arr[2] = { 6, 7 };
  double _Complex zarr[2] = { 16.5 + 17.5i, 18.5 + 19.5i };
  static double sd = 20;
  static _Complex int szi = 21 + 22i;

  bump(&__real__ d, &__real__ i);
  *&__real__ ld += 1; *&__real__ f += 1; *&__real__ c += 1;
  bump(&__imag__ z, &__real__ zi);
  bump(&__real__ z, &__imag__ zi);
  *&__imag__ lz += 1;
  bump(&__real__ s.m, &__real__ s.a[1]);
  bump(&__imag__ s.z, &__imag__ s.zi[1]);
  bump(&__real__ arr[1], &__real__ szi);
  bump(&__imag__ zarr[1], &__imag__ szi);
  bump(&__real__ sd, &__real__ (i));
  printf("locals: %g %d %Lg %g %d | %g %g %d %d %Lg\n", d, i, ld, f, c,
         __real__ z, __imag__ z, __real__ zi, __imag__ zi, __imag__ lz);
  printf("members: %g %d %g %d %g %g %g %d %d\n", s.m, s.a[1], __imag__ s.z,
         __imag__ s.zi[1], arr[1], __imag__ zarr[1], sd, __real__ szi,
         __imag__ szi);

  bump(&__real__ gd, &__real__ gi);
  bump(&__imag__ gz, &__imag__ gzi);
  bump(&__real__ gs.m, &__real__ gs.a[0]);
  bump(&__real__ gs.z, &__real__ gs.zi[0]);
  bump(&__imag__ garr[0], &__imag__ gs.zi[1]);
  printf("globals: %g %d %g %d %g %d %g %d %g %d\n", gd, gi, __imag__ gz,
         __imag__ gzi, gs.m, gs.a[0], __real__ gs.z, __real__ gs.zi[0],
         __imag__ garr[0], __imag__ gs.zi[1]);

  printf("same: %d %d %d %d %d %d\n", &__real__ d == &d,
         &__real__ s.a[1] == &s.a[1], &__real__ garr[1] == (double *)&garr[1],
         &__imag__ z == (double *)&z + 1, &__imag__ zi == (int *)&zi + 1,
         &__real__ __real__ i == &i);
  return !parameters(1.25, 3, 2.0f + 3.0if);
}
