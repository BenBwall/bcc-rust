int a[3];
int n = _Countof a;
int t = _Generic(int, int: 1, default: 0);
_Complex double z = 1.0i;
int c = __COUNTER__;
int o = 0o17;
char e = '\x{41}';
int range(int v) { switch (v) { case 1 ... 3: return 1; } return 0; }
