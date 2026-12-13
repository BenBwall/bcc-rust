/* What GCC takes for a boolean switch condition, and case values it
   converts to the promoted type first. */
void g(int a, int c, _Bool b) {
  switch (((int)!a)) { case 2:; }
  switch ((long)!a) { case 2:; }
  switch (((long)!a)) { case 2:; }
  switch (0 && a) { case 2:; }
  switch (a || 1) { case 2:; }
  switch (1 == 1) { case 2:; }
  switch ((a, (int)!a)) { case 2:; }
  switch (_Generic(a, int: !a, default: a)) { case 2:; }
  switch (__builtin_choose_expr(1, !a, a)) { case 2:; }
  switch (__extension__ !a) { case 2:; }
  switch (b) { case 4294967296ULL:; }
  switch (b) { case 4294967297ULL:; }
  switch (b) { case 0: case 1: default:; }
}
