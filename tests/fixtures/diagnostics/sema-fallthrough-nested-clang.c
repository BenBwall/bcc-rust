void g(int);
int f(int x, int n) {
  switch (x) {
  case 0:
    do { g(0);
  case 1: g(1);
  case 2: g(2);
    } while (--n);
  case 3:
    if (n) {
  case 4: g(1);
    } else {
      g(2);
  case 5: g(3);
    }
  case 6:
    { g(1);
      { case 7: g(2); }
      case 8: g(3);
    }
  case 9:
    g(1);
    {
  case 10: g(2);
    }
  case 11:
    while (n) { g(1); break; case 12: g(2); }
  case 13:
    switch (n) { case 1: g(1); case 2: g(2); }
  default:
    g(9);
  }
  return 0;
}
