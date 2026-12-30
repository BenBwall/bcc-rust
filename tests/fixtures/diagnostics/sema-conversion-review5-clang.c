// Fifth review: __builtin_constant_p of an operand that does not fold, has a
// side effect or reads a volatile object, read through a const pointer, and
// whose evaluation fails.
int g; volatile int vo; unsigned u; int s; char c;
struct { unsigned b3 : 3; } bf;
static const int kv = 40000;
const int *const kp = &kv;
void queries(void) {
  const int k = -2147483647 - 1;
  bf.b3 = __builtin_constant_p(__builtin_abs(k)) ? __builtin_abs(k) : 40;
  bf.b3 = __builtin_constant_p(__builtin_abs(-2147483647 - 1)) ? 1 : 40;
  bf.b3 = __builtin_constant_p(-300) ? 40 : 1;
  if (__builtin_constant_p(g = 300) < u) s++;
  if (__builtin_constant_p(vo) < u) s++;
  if (__builtin_constant_p(g) < u) s++;
  if (__builtin_constant_p(g++) < u) s++;
  if ((__builtin_constant_p(*kp) ? (*kp) * 65536 : 1) < u) s++;
  if ((__builtin_constant_p(*kp) ? (*kp) : 1) < u) s++;
  c = __builtin_constant_p(vo) + 400;
  c = __builtin_constant_p(g = 1) + 400;
  c = __builtin_constant_p(g++) + 400;
  c = __builtin_constant_p(g) + 400;
}
// A zero divisor from an undefined operation is no value Clang reports.
int divided(int x) {
  return x / (256 >> 64) + x % (65536 * 65536) + x / (0 << 40) + x / 0;
}
