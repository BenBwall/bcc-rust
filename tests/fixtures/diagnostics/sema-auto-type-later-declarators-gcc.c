/* GCC stops reading an inferred declaration at its first fault, or after
   its second declarator: those past it are not analyzed (semantic analysis
   once took the third, without an initializer, for a valid one and
   stopped). */
int f(void)
{
  __auto_type a = 1, b = 2, c;
  __auto_type (p), q = 3;
  return a;
}
__auto_type(x, y
