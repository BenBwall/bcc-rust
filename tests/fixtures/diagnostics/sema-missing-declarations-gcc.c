// GCC's -Wmissing-declarations: an external definition without an earlier
// declaration, which -Wmissing-prototypes would report first.
int a(void) { return 0; }
int b();
int b() { return 1; }
static int c(void) { return 2; }
int main(void) { return a() + b() + c(); }
inline int d(void) { return 3; }
