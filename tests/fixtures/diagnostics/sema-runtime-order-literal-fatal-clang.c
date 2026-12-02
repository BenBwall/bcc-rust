// The comparison in the compound literal waits for the full expression
// around it, so the shift's error, which `<<` queued first, is the one that
// stops the output (Clang 23.1.5).
int f(unsigned u, int i) {
    return ((int[]){u < i})[0] + (i << 40);
}
