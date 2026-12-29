/* Clang classifies "only applies to function types" with the diagnostic
   settings at the attribute, whichever pragma comes later. */
#pragma clang diagnostic error "-Wignored-attributes"
int __attribute__((preserve_most)) a;
#pragma clang diagnostic warning "-Wignored-attributes"
int __attribute__((preserve_most)) b;
#pragma clang diagnostic error "-Wignored-attributes"
int __attribute__((preserve_most)) c;
#pragma clang diagnostic ignored "-Wignored-attributes"
int __attribute__((preserve_most)) d;
