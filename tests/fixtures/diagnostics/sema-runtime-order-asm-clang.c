// Clang finishes no full expression for a GNU asm operand, so it does not
// check the operand's conversions: a sign comparison as an input, in an
// output's subscript or in an asm goto input, and a compound literal's
// changed constant, say nothing. A statement expression's own full
// expression in an operand is checked, and an operator's warning is given as
// the operator is built (Clang 23.1.5, -fsyntax-only -Wall -Wextra).
int inputs(unsigned u, int i, int *a) {
    __asm__ ("" : : "r" (u < i));
    __asm__ ("" : "=r" (a[u < i]));
    __asm__ ("" : : "r" (((unsigned char){300})));
    __asm__ goto ("" : : "r" (u < i) : : end);
end:
    return 0;
}

void nested(unsigned u, int i) {
    __asm__ ("" : : "r" (({ u < i; })));
    __asm__ ("" : : "r" (i << 40));
}
