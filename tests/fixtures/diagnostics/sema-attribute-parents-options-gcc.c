/* What -Wunused, -Wall and -Wdeprecated hold, as pragmas name them. */
[[nodiscard]] int f(void);
int old(void) __attribute__((deprecated));
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wunused"
void a(void) { f(); }
#pragma GCC diagnostic pop
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wall"
void b(void) { f(); }
#pragma GCC diagnostic pop
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wdeprecated"
int c(void) { return old(); }
#pragma GCC diagnostic pop
void d(void) { f(); }
int e(void) { return old(); }
