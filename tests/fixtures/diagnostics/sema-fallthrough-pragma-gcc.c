void g(int);
int f(int x) {
  switch (x) {
  case 1:
    g(1);
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wimplicit-fallthrough"
  case 2:
    g(1);
#pragma GCC diagnostic pop
  case 3:
    g(1);
#pragma GCC diagnostic error "-Wimplicit-fallthrough"
  case 4:
    g(1);
#pragma GCC diagnostic warning "-Wimplicit-fallthrough"
  case 5:
    g(1);
  }
  return 0;
}
#pragma GCC diagnostic ignored "-Wimplicit-fallthrough"
int f2(int x) {
  switch (x) {
  case 1:
    g(1);
  case 2:
    g(1);
  }
  return 0;
}
