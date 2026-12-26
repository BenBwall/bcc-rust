int __attribute__((CONV)) conv(int);
int plain(int);
int (*p1)(int) = conv;
int (__attribute__((CONV)) *p2)(int) = plain;
int (__attribute__((CONV)) *p3)(int) = conv;
void use(void) { p1 = conv; p2 = plain; }
