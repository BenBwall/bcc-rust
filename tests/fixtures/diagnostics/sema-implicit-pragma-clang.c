// A call a pragma silenced declares nothing Clang would not report again.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wimplicit-function-declaration"
void a(void) { puts("a"); }
#pragma clang diagnostic pop
void b(void) { puts("b"); }
