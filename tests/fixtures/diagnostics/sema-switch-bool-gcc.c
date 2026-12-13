/* GCC warns of a boolean switch condition with a case outside 0 and 1, or
   with both and a default; Clang of every boolean condition. */
int f(int a, int b, _Bool c) {
  switch ((_Bool)a) { case 2: return 1; }
  switch (((a == b))) { case 2: return 1; }
  switch (a && b) { case 2: return 1; }
  switch (c) { case 0: return 1; case 1: return 2; default: return 3; }
  switch (c) { case 0: return 1; default: return 3; }
  switch (a) { case 2: return 1; }
  switch ((int)(a == b)) { case 2: return 1; }
  switch ((a, a == b)) { case 2: return 1; }
  switch (a ? a == b : 0) { case 2: return 1; }
  switch (a == b) { case 1: return 1; default: return 0; }
  switch (a == b) { case 0 ... 1: return 1; default: return 0; }
  switch (a == b) { }
  switch (c) { case 1: case 0: break; default: break; }
  switch (a) { default: return 3; }
  switch (c) { case 0: return 1; case 1: return 2; }
  switch (c) { case -1: return 1; }
  return 0;
}
