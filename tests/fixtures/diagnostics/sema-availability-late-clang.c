/* An attribute after the definition: Clang ignores a GNU one with a
   warning, and takes a standard one. */
int late(void) { return 0; }
int late(void) __attribute__((deprecated));
int late2(void) { return 0; }
[[deprecated]] int late2(void);
int gone(void) { return 0; }
int gone(void) __attribute__((unavailable));
int m(void) { return late() + late2() + gone(); }
