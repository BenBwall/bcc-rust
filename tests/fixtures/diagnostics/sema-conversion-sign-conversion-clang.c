enum E { E0, E1, E2 };
enum G { G0 = -1, G1 = 300 };
struct Bits { unsigned u3 : 3; int s5 : 5; unsigned u31 : 31; _Bool b1 : 1; long l40 : 40; };
_Bool g_b; void take_b(_Bool);
char g_c; void take_c(char);
signed char g_sc; void take_sc(signed char);
unsigned char g_uc; void take_uc(unsigned char);
short g_s; void take_s(short);
unsigned short g_us; void take_us(unsigned short);
int g_i; void take_i(int);
unsigned g_u; void take_u(unsigned);
long g_l; void take_l(long);
unsigned long g_ul; void take_ul(unsigned long);
long long g_ll; void take_ll(long long);
unsigned long long g_ull; void take_ull(unsigned long long);
__int128 g_i128; void take_i128(__int128);
unsigned __int128 g_u128; void take_u128(unsigned __int128);
enum E g_e; void take_e(enum E);
enum G g_g; void take_g(enum G);
float g_f; void take_f(float);
double g_d; void take_d(double);
long double g_ld; void take_ld(long double);
_Float16 g_h; void take_h(_Float16);
void take_old();
struct Bits gbits; int garr[1000];
void p18101(void) { g_uc = -1; }
void p18102(void) { unsigned char t = -1; take_uc(t); }
void p18425(void) { g_us = -1; }
void p18426(void) { unsigned short t = -1; take_us(t); }
void p18641(void) { g_i = 4294967295u; }
void p18642(void) { int t = 4294967295u; take_i(t); }
void p18749(void) { g_u = -1; }
void p18750(void) { unsigned t = -1; take_u(t); }
void p18815(void) { g_u = -2147483648; }
void p18816(void) { unsigned t = -2147483648; take_u(t); }
void p19073(void) { g_ul = -1; }
void p19074(void) { unsigned long t = -1; take_ul(t); }
