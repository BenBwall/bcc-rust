// A cast in a system header is reported only under -Wsystem-headers;
// a system macro's cast of the user's operand is Clang's to report.
#include <cast-qual.h>
char *user(const char *p) { return CAST_QUAL_MACRO(p); }
#warning end
