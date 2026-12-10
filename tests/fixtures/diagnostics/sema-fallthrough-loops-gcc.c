void g(int);
int c, d;
int f(int x) {
  switch (x) {
  case 1:
    while (0) g(1);
  case 2:
    while (1) { if (d) break; g(2); }
  case 3:
    for (c = 0; c < 3; c++) { if (d) continue; g(3); }
  case 4:
    do { if (d) continue; g(4); } while (c);
  case 5:
    do { g(5); } while (0);
  case 6:
    do { if (d) break; } while (1);
  case 7:
    if (c || d) g(7); else return 1;
  case 8:
    if (c && d) return 1; else g(8);
  case 9:
    if (c || d) return 9;
  case 10:
    for (;;) g(10);
  case 11:
    for (;0;) g(11);
  case 12:
    g(12);
  }
  return 0;
}
