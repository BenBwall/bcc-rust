/* A byte that is no UTF-8 stands earlier on the line of a use GCC reports
   at the line's first token: the column there counts it as one character,
   though its text holds three bytes (analysis once underflowed). */
__attribute__((deprecated)) int sys_old;
int f(void) { int a = 1; € return sys_old + a; }
