void g(int);
int f(int x) {
  switch (x) {
  case 1:
    g(1);
    __attribute__((fallthrough));
  case 2:
    g(2);
    __attribute__((__fallthrough__));
  case 3:
    g(2);
    [[fallthrough]];
  case 4:
    g(2);
    [[gnu::fallthrough]];
  case 5:
    g(2);
    [[clang::fallthrough]];
  case 6:
    g(2);
    [[__fallthrough__]];
  case 7:
    { g(2); __attribute__((fallthrough)); }
  case 8:
    if (x) { g(2); __attribute__((fallthrough)); } else { g(3); __attribute__((fallthrough)); }
  case 9:
    __attribute__((fallthrough));
  case 10:
    g(1);
    __attribute__((fallthrough));
  lab:
  case 11:
    g(1);
    __attribute__((fallthrough));
    ;
  case 12:
    g(1);
    __attribute__((fallthrough));
  default:
    g(3);
  }
  goto lab;
  return 0;
}
