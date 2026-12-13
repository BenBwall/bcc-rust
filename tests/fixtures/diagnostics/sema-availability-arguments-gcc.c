/* A message that is not a string, and escapes in one. */
int bad(void) __attribute__((deprecated(3)));
int tab(void) __attribute__((deprecated("tab\tcafé")));
int u(void) { return bad() + tab(); }
