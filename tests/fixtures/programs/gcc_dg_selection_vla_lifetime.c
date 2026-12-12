/* A variable length array a C2y if or switch header declares lives until
   the statement ends, however it is left: normally, by a switch's
   fallthrough out of its body, break, continue, goto or return. Each loop
   allocates 16 KiB 4,096 times, 64 MiB if its storage were kept, past
   an 8 MiB stack. */
#include <stdio.h>

static int with_return(int n, int i) {
  if (volatile char a[n]; i >= 0) {
    a[0] = (char) i;
    return a[0] & 1;
  }
  return 0;
}

int main(void) {
  int n = 16384, count = 0;
  for (int i = 0; i < 4096; ++i)
    if (volatile char a[n]; 1) a[0] = 1, count += a[0];
  for (int i = 0; i < 4096; ++i)
    switch (volatile char a[n]; n) { case 16384: a[0] = 1, count += a[0]; }
  for (int i = 0; i < 4096; ++i)
    switch (volatile char a[n]; n) { case 16384: a[0] = 1, count += a[0]; break; }
  for (int i = 0; i < 4096; ++i) {
    if (volatile char a[n]; 1) {
      a[0] = 1, count += a[0];
      continue;
    }
  }
  for (int i = 0; i < 4096; ++i)
    while (1)
      if (volatile char a[n]; 1) {
        a[0] = 1, count += a[0];
        break;
      }
  for (int i = 0; i < 4096; ++i) {
    if (volatile char a[n]; 1) {
      a[0] = 1, count += a[0];
      goto next;
    }
  next:;
  }
  for (int i = 0; i < 4096; ++i)
    count += with_return(n, 1);
  printf("%d\n", count);
  return 0;
}
