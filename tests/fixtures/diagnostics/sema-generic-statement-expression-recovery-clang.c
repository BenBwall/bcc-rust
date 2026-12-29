// A file-scope selection whose association holds a statement expression,
// in syntax the parser recovered: the refusal is withheld beside the
// parser's error, and nothing more is reported of the selection.
int c = (signed _Generic(1, int: ({ 1; }), default: 0));
int u = (unsigned _Generic(1, int: ({ 1; }), default: 0));
int i = (int _Generic(1, int: ({ 1; }), default: 0));
int a[(signed _Generic(1, int: ({ 1; }), default: 0))];
void p(int q[(signed _Generic(1, int: ({ 1; }), default: 0))]);
signed char s = (signed _Generic(1, int: ({ char; }), default: ({ ({ 0; }); }))) 0xffffffff;
struct S { int a, b; } t[2] = { { _Generic(1, int: ({ 6; }), default: 0), 8 }, { ({ 0, 2 } };
int g(void) {
  int x[3];
  x[0 })] = 1;
  x[_Generic(1, int: ({ 0; }), default: 0)] = 2;
}
