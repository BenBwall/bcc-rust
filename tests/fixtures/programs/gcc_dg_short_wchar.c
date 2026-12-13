/* -fshort-wchar: wchar_t is unsigned short, its macros say so, and wide
   literals are UTF-16, a character outside the BMP taking a surrogate
   pair.  */
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

int
main (void)
{
  __WCHAR_TYPE__ all = ~(__WCHAR_TYPE__) 0;
  static const wchar_t text[] = L"aé\U0001F600";
  wchar_t minus = L'\xffff';
  printf ("%d %d %d %d %d\n", (int) sizeof (wchar_t), all == __WCHAR_MAX__,
          (int) WCHAR_MAX, minus > 0, (int) (sizeof text / sizeof text[0]));
  for (size_t i = 0; i < sizeof text / sizeof text[0]; i++)
    printf ("%04x ", (unsigned) text[i]);
  puts ("");
  return 0;
}
