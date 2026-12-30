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
void p6790(char s) { g_c = -s; }
void p6791(char s) { g_c = (char)(-s); }
void p6982(unsigned s) { g_c = -s; }
void p6983(unsigned s) { g_c = (char)(-s); }
void p7014(long s) { g_c = -s; }
void p7015(long s) { g_c = (char)(-s); }
void p7046(unsigned long s) { g_c = -s; }
void p7047(unsigned long s) { g_c = (char)(-s); }
void p7078(long long s) { g_c = -s; }
void p7079(long long s) { g_c = (char)(-s); }
void p7110(unsigned long long s) { g_c = -s; }
void p7111(unsigned long long s) { g_c = (char)(-s); }
