int a[3];
int n = _Countof a;
int t = _Generic(int, int: 1, default: 0);
_Complex double z = 1.0i;
int c = __COUNTER__;
void step(_Complex float w) { w++; --w; }
int range(int v) { switch (v) { case 1 ... 3: return 1; } return 0; }
