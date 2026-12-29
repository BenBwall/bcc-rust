/* GCC classifies "attribute only applies to function types" with the
   diagnostic settings at the declaration, whichever pragma comes later. */
#pragma GCC diagnostic error "-Wattributes"
int __attribute__((ms_abi)) a;
#pragma GCC diagnostic warning "-Wattributes"
int __attribute__((ms_abi)) b;
#pragma GCC diagnostic error "-Wattributes"
int __attribute__((ms_abi)) c;
#pragma GCC diagnostic ignored "-Wattributes"
int __attribute__((ms_abi)) d;
