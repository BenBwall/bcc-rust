/* <float.h> defines FLT16_SNAN after C17 under the TS 18661-3 request, as
   GCC's header does beside FLT32_SNAN and the others. */
#define __STDC_WANT_IEC_60559_TYPES_EXT__
#include <float.h>
#include <stdio.h>

int main (void) {
  volatile _Float16 s = FLT16_SNAN;
  printf ("%d %d\n", __builtin_issignaling (s), __builtin_isnan (s) != 0);
  return 0;
}
