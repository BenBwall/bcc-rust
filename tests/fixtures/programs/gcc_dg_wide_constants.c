/* GCC's wide character constants of several wchar_t units: the last unit,
   with a warning.  Under -fshort-wchar a character outside the BMP is a
   surrogate pair, so its constant is the low surrogate.  */
#include <stdio.h>

#if L'\U0001f600' == 0xde00
#define SHORT 1
#else
#define SHORT 0
#endif

int
main (void)
{
  printf ("%x %x %x %x %d\n", (unsigned) L'\U0001f600', (unsigned) L'ab',
          (unsigned) L'a\U0001f600', (unsigned) L'\U0001f600a',
          SHORT == (sizeof (__WCHAR_TYPE__) == 2));
  return 0;
}
