/* GCC's -Woverflow and -Wsign-compare under -Werror=overflow, a pragma
 * region, and the -Wconversion family GCC has and bcc does not model. */
unsigned char narrow(void) { return 300; }
signed char wrap = 200;
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Woverflow"
unsigned char quiet(void) { return 301; }
#pragma GCC diagnostic pop
#pragma GCC diagnostic warning "-Wsign-compare"
int compare(int i, unsigned u) { return i < u; }
unsigned pick(int c, int i, unsigned u) { return c ? i : u; }
short value(int i) { return i; }
