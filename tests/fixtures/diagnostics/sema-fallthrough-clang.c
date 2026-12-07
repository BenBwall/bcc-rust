void g(int);
int c, d;
_Noreturn void die(void);
int f(int x) {
  switch (x) {
  case 1:
    if (c) g(1);
  case 2:
    if (c) g(1); else g(2);
  case 3:
    if (c && d) g(1);
  case 4:
    if (c) ; else g(2);
  case 5:
    if (c) {} 
  case 6:
    if (c) return 1; else return 2;
  case 7:
    if (c) break;
  case 8:
    if (c) g(1); else break;
  case 9:
    if (c) goto out;
  case 10:
    if (0) g(1);
  case 11:
    if (1) g(1);
  case 12:
    if (0) g(1); else g(2);
  case 13:
    if (1) g(1); else g(2);
  case 14:
    if (1) return 1;
  case 15:
    if (c) die();
  case 16:
    die();
  case 17:
    c ? g(1) : g(2);
  case 18:
    c && (g(1), 1);
  case 19:
    g(9);
  }
out:
  return 0;
}
