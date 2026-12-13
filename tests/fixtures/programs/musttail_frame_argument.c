/* A musttail call that passes the address of the caller's local: Clang
   jumps after its -Wreturn-stack-address warning; the native back end and
   the interpreter cannot make the frame go while the callee may read it,
   so they refuse the call by name. */
int printf (const char *, ...);

int
f (int n, int *ignored)
{
  int slot = n;
  if (!n)
    return 7;
  [[clang::musttail]] return f (n - 1, &slot);
}

int
main (void)
{
  printf ("%d\n", f (100000, 0));
  return 0;
}
