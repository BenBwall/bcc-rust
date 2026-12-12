/* C2y named loops (N3355): break and continue naming an enclosing loop or
   switch, through several labels, case labels and attributes, out of a
   switch, a statement expression and a C2y if or switch header, releasing
   each variable length array they leave. Each loop that leaves an array
   allocates 16 KiB 4,096 times, 64 MiB if its storage were kept, past an
   8 MiB stack. */
#include <stdio.h>

static int trace(int x) {
  int steps = 0;
outer:
  for (int i = 0; i < 4; ++i) {
  middle:
    switch (i) {
    first:
    case 0:
    also:
      for (int j = 0; j < 4; ++j) {
        steps += 10;
        if (x == 0)
          break outer;
        if (x == 1)
          continue outer;
        if (x == 2)
          break middle;
        if (x == 3)
          continue first;
        if (x == 4 && j == 1)
          break also;
      }
      steps += 1000;
      break;
    default:
      steps += 100;
    }
  }
  return steps;
}

static int nested_whiles(void) {
  int count = 0, i = 0;
a:
b:
  [[]] while (i < 5) {
    ++i;
    int j = 0;
    do {
      ++j;
      if (j == 2)
        continue a;
      if (i == 4)
        break b;
      ++count;
    } while (j < 10);
  }
  return count * 100 + i * 10 + i;
}

static int in_statement_expression(int n) {
  int total = 0;
loop:
  for (int i = 0; i < n; ++i)
    total += ({
      if (i == 3)
        break loop;
      i;
    });
  return total;
}

static int released(int n) {
  int count = 0;
outer:
  for (int i = 0; i < 4096; ++i) {
    volatile char a[n];
    a[0] = 1;
    for (int j = 0; j < 2; ++j) {
      volatile char b[n];
      b[0] = a[0];
      count += b[0];
      continue outer;
    }
  }
again:
  for (int i = 0; i < 4096; ++i)
    if (volatile char a[n]; n) {
      a[0] = 1;
      count += a[0];
      switch (volatile char b[n]; n) {
      default:
        b[0] = 1;
        count += b[0];
        continue again;
      }
    }
  int k = 0;
done:
  while (1) {
    volatile char a[n];
    a[0] = 1;
    count += a[0];
    if (++k == 4096)
      break done;
  }
  return count;
}

int main(void) {
  for (int x = 0; x <= 5; ++x)
    printf("%d ", trace(x));
  printf("\n%d %d %d\n", nested_whiles(), in_statement_expression(10),
         released(16384));
  return 0;
}
