/* A _BitInt width whose own type is wider than 128 bits: its value is read
   from the low bits (analysis once shifted by a negative count). */
_BitInt((_BitInt(1000))1) a;
unsigned _BitInt((_BitInt(1000))8) b;
_BitInt((unsigned _BitInt(200))-1) c;
