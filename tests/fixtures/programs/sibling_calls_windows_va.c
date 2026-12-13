/* Win64 forwarding of variable arguments: the va_list addresses the
   caller's home area, which the callee owns after a jump. */
#include <stdarg.h>
int vfoo (const char *, va_list);
int
f (const char *fmt, ...)
{
  va_list ap;
  va_start (ap, fmt);
  return vfoo (fmt, ap);
}
