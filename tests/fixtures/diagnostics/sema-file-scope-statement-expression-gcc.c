// A statement expression outside a function body is refused, and its body
// is not read: Clang's parser and GCC's both stop at it.
int fs = _Generic(1, int: ({ 1; }), default: 0);
int a[_Generic(1, int: ({ 1; }), default: 0) + 1];
char fc = _Generic(1, int: 300 + ({ 1; }), default: 0);
int unselected = _Generic(1, int: 1, default: ({ 1; }));
char wrapped = 300 + ({ 1; });
int nested = ({ ({ 1; }); });
int twice = ({ 1; }) + ({ 2; });
int bound[({ 2; })];
enum { E = ({ 1; }) };
struct S { int b : ({ 3; }); int m[({ 2; })]; };
_Static_assert(({ 1; }), "x");
int size = sizeof(({ 1; }));
__typeof__(({ 1; })) typed;
int controlling = _Generic(({ 1; }), int: 1, default: 0);
static int dead = 0 ? ({ 1; }) : 1;
void prototype(int p[({ 1; })]);
void definition(int p[({ 1; })]) { (void)p; }
int old_style(q) int q[({ 2; })]; { return q[0]; }
int inside(void) {
  static int s = 1;
  enum { F = 2 };
  int local[({ 2; })];
  (void)local;
  return ({ s + F; });
}
