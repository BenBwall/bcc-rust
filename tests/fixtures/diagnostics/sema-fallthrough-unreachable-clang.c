void g(int);
int f(int x) {
  switch (x) {
  case 1:
    g(1);
    break;
    g(2);
  case 2:
    return 1;
    g(2);
  case 3:
    return 1;
    __attribute__((fallthrough));
  case 4:
    if (0) g(1);
  case 5:
    if (1) return 1;
  case 6:
    if (0) return 1;
  case 7:
    while (0) g(1);
  case 8:
    do { return 1; } while (0);
  case 9:
    do { g(1); } while (0);
  case 10:
    do { break; } while (1);
  case 11:
    for (;;) { if (x) break; }
  case 12:
    goto l; l: ;
  case 13:
    g(1); m:
  case 14:
    g(1); goto m;
  case 15:
    g(2);
  }
  return 0;
}
