/* -Wcast-qual of casts a system header writes. */
static inline char *cast_qual_system(const char *p) { return (char *)p; }
#define CAST_QUAL_MACRO(p) ((char *)(p))
