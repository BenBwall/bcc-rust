// A nested definition without a prototype, which no earlier declaration
// in its block gives one.
int local(void);
void outer(void)
{
  int local() { return 1; }
  int nested(int x) { return x; }
  (void)local();
  (void)nested(1);
}
