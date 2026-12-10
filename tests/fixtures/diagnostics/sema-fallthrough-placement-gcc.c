void g(int);
int f(int x) {
  __attribute__((fallthrough));
  switch (x) {
  case 1:
    g(1);
    __attribute__((fallthrough));
    g(2);
  case 2:
    g(2);
    __attribute__((fallthrough));
  }
  switch (x) {
  case 1:
    g(1);
    break;
    __attribute__((fallthrough));
  case 2:
    while (x) { __attribute__((fallthrough)); }
    break;
  case 3:
    g(3);
    __attribute__((fallthrough));
  lab:
    g(4);
  case 4:
    { __attribute__((fallthrough)); }
    g(3);
  }
  for (;;) { __attribute__((fallthrough)); }
  goto lab;
}
