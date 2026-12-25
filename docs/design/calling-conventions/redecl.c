int f(int);
int __attribute__((CONV)) f(int);
int __attribute__((CONV)) g(int);
int g(int);
int g(int) { return 0; }
int __attribute__((CONV)) h(int);
int __attribute__((CONV2)) h(int);
int k(int) { return 1; }
int __attribute__((CONV)) k(int);
extern int (*fp)(int);
extern int (__attribute__((CONV)) *fp)(int);
