// Fifth review on wasm32: a binary128 constant's truth in `||`.
struct { unsigned eb : 1; } bf;
void take(unsigned _BitInt(1));
unsigned char uc;
void f(void) {
  take(255 - (bf.eb || 1.0L));
  uc = 300 - (bf.eb || 1.0L);
  uc = 300 - !1.0L;
}
