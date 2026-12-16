/* A vector of more lanes than Clang counts (u32) or GCC takes (2147483646)
   is refused; analysis once took it and left lowering without a layout. */
typedef __attribute__((vector_size(1LL << 40))) int huge;
typedef __attribute__((vector_size(1LL << 34))) char lanes;
