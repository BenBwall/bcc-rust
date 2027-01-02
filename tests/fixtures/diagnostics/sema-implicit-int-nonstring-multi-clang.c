/* Several declarators after no specifiers: Clang reports at the
   declaration's first token, whichever line the declarator is on. */
*p, *q __attribute__((nonstring));
*r,
  *s __attribute__((nonstring));
