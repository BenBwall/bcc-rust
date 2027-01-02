/* An implicit int leaves a declaration no specifiers: GCC reports an
   attribute's fault there at the declaration's first token. */
a(int) __attribute__((alloc_size()));
b(void) __attribute__((ms_abi, sysv_abi));
c(void) __attribute__((strub("bogus")));
#pragma GCC optimize("-fbogus")
d(void);
e(void) { return 0; }
