int __attribute__((CONV)) conv(int);
int plain(int);
typedef int __attribute__((CONV)) cfn(int);
cfn tconv;
int (*cast1)(int) = (int (*)(int))conv;
cfn *cast2 = (cfn *)plain;
int c1(int c) { return (c ? conv : plain)(c); }
int c2(int c) { return (c ? &conv : &plain) == 0; }
int g1 = _Generic(conv, int (*)(int): 1, default: 2);
int g2 = _Generic(conv, cfn *: 1, default: 2);
int g3 = _Generic(tconv, cfn *: 1, int (*)(int): 3, default: 2);
int b1 = __builtin_types_compatible_p(__typeof__(conv), int (int));
int b2 = __builtin_types_compatible_p(__typeof__(conv), cfn);
int b3 = __builtin_types_compatible_p(__typeof__(conv) *, int (*)(int));
int e1(void) { return conv == plain; }
int e2(int (*p)(int)) { return p == conv; }
int (**pp)(int);
cfn **cpp;
void w(void) { pp = cpp; }
void *vp1 = conv;
int g4 = sizeof(int[_Generic(conv, int (*)(int): 1, cfn *: 2)]);
