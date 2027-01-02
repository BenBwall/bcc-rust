/* Several declarators after no specifiers: GCC reports at the declaration's
   first token, or at the first token of the declarator's line when that is
   a later line. */
f(), g() __attribute__((format()));
a(int), b(int) __attribute__((alloc_size()));
c(void), d(void) __attribute__((ms_abi, sysv_abi));
e(void), h(void) __attribute__((strub("bogus")));
i(),
    j() __attribute__((format()));
k(),
  l(), m() __attribute__((format()));
#pragma GCC optimize("-fbogus")
n(void), o(void);
r(void),
   s(void);
