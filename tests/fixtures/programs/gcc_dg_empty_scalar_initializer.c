/* C23 empty initializers of scalars: each object is zero, as with GCC 14
   and Clang (N3220 §6.7.11p11). */
#include <stdio.h>

int file_int = {};
float file_float = {};
static _Complex double file_complex = {};
_Decimal64 file_decimal = {};

static int read(const int *p) { return *p; }

int main(void) {
  int local = {};
  double real = {};
  void *pointer = {};
  static long local_static = {};
  long double extended = {};
  _Complex float complex = {};
  volatile int qualified = {};
  int taken = {};
  _Decimal32 decimal = {};
  struct { int a; float b[2]; } record = { 1, { 2.0f, {} } };
  printf("%d %d %d %d %d %d\n", file_int + (int)file_float + (file_complex != 0),
         local + (int)real + (pointer != 0), (int)local_static + (extended != 0),
         (complex != 0) + qualified + read(&taken),
         (file_decimal != 0) + (decimal != 0), (int)record.b[1]);
  return 0;
}
