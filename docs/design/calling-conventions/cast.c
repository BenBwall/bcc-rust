int __attribute__((vectorcall)) vc(int);
int __attribute__((regcall)) rc(int);
int plain(int);
int (*pp)(int);
typedef int __attribute__((vectorcall)) vfn(int);
typedef int __attribute__((regcall)) rfn(int);
void casts(void) {
  vfn *a = (vfn *)rc;
  vfn *b = (vfn *)pp;
  vfn *c = (vfn *)&plain;
  vfn *d = (vfn *)plain;
  int (*e)(int) = (int (*)(int))vc;
  void *f = (void *)vc;
  (void)a; (void)b; (void)c; (void)d; (void)e; (void)f;
}
