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
void p20243(void) { g_f = 0x7fffffff; }
void p20244(void) { float t = 0x7fffffff; take_f(t); }
void p20261(void) { g_f = 4294967295u; }
void p20262(void) { float t = 4294967295u; take_f(t); }
void p20303(void) { g_f = 16777217; }
void p20304(void) { float t = 16777217; take_f(t); }
void p20717(void) { g_h = 65535; }
void p20718(void) { _Float16 t = 65535; take_h(t); }
void p20723(void) { g_h = 65536; }
void p20724(void) { _Float16 t = 65536; take_h(t); }
void p20729(void) { g_h = 0x7fffffff; }
void p20730(void) { _Float16 t = 0x7fffffff; take_h(t); }
