// After an error Clang reports each queued warning without asking its
// control-flow graph, but an asm operand's conversion checks were never
// queued, in code that does not run as elsewhere (Clang 23.1.5,
// -fsyntax-only -Wall -Wextra).
int f(unsigned u, int i) {
    int bad = missing;
    __asm__ ("" : : "r" (u < i));
    if (0) __asm__ ("" : : "r" (u < i));
    return bad;
}
