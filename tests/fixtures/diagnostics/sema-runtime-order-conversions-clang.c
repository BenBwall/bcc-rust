// Clang checks the conversions of a full expression once it is finished
// (`AnalyzeImplicitConversions`) and queues what it finds after what the
// operators queued as they were built: operands last first, an initializer
// list's elements and a call's arguments included; a conditional's condition
// before its operands; an assignment's left operand before its right; a
// comparison's tautology before its operands and its sign mismatch after
// them (Clang 23.1.5, -fsyntax-only -Wall -Wextra).
void take(unsigned char, unsigned char);

int f(int i, unsigned u, unsigned char c, unsigned char d, float fl) {
    unsigned char list[] = {300, 301};
    take(302, 303);
    int r = (u < i) + (c > 304) + (u > i);
    r += (c > 305) + (u < i ? (u > i) : (c > 306));
    r += (c = 307) + (d > 308) + (i << 40);
    fl = (u < i) ? 16777217 : 16777219;
    return r + list[0] + (int)fl;
}
