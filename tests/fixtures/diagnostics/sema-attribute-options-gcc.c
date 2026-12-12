/* What options, pragmas and system headers do to the warnings of
   deprecated declarations and discarded results. */
#include "system-headers/attribute-macros.h"
__attribute__((deprecated)) int old(void);
[[nodiscard]] int checked(void);

int uses(void) {
  int a = sys_old();
  int b = SYS_OLD();
  sys_checked();
  SYS_CHECKED();
#pragma GCC diagnostic push
#pragma GCC diagnostic ignored "-Wdeprecated-declarations"
#pragma GCC diagnostic ignored "-Wunused-result"
  int c = old();
  checked();
#pragma GCC diagnostic pop
  int d = old();
  checked();
#pragma GCC diagnostic error "-Wdeprecated-declarations"
  int e = old();
  return a + b + c + d + e;
}
