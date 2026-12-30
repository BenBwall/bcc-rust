// Fifth review: values Clang's evaluator gives builtins in static
// initializers and object sizes with a const index.
char oarr[300];
static const int fpv = 300;
const int *const fcp = &fpv;
const int k0 = 0;
char c; unsigned u; int s;
static char sc1 = __builtin_isnan((double)0 / 0.0 * 0.0);
static char sc2 = __builtin_constant_p(*fcp);
static char sc3 = __builtin_isnan((double)k0 / 0.0 * 0.0);
void f(void) {
  const int cl = 0;
  c = __builtin_object_size(&oarr[cl], 0);
  c = __builtin_object_size(&oarr[k0], 2);
  s = __builtin_object_size(&oarr[cl], 0);
  if ((__builtin_constant_p(*fcp) ? (*fcp) : -1) < u) s++;
  c = __builtin_isnan((double)cl / 0.0 * 0.0);
  struct { unsigned b3 : 3; } bf;
  bf.b3 = __builtin_constant_p(*fcp);
  if (__builtin_constant_p(*fcp) >= 0u) s++;
}
