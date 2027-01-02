/* The last diagnostic before the `#embed` is the invalid imaginary
   constant's error, queued after its withdrawn extension report: the limit
   expression is still read. */
int x = 1if;
const char d[] = {
#embed "pp-withdrawn-imaginary-embed-clang.c" limit(2)
};
