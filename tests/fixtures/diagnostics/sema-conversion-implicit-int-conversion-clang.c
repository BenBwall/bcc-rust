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
void p21067(__int128 s) { gbits.u3 = s; }
void p21068(__int128 s) { gbits.u3 = s & 7; }
void p21069(__int128 s) { gbits.s5 = s; }
void p21070(__int128 s) { gbits.s5 = s & 7; }
void p21075(__int128 s) { gbits.l40 = s; }
void p21076(__int128 s) { gbits.l40 = s & 7; }
void p21082(unsigned __int128 s) { gbits.u3 = s; }
void p21083(unsigned __int128 s) { gbits.u3 = s & 7; }
void p21084(unsigned __int128 s) { gbits.s5 = s; }
void p21085(unsigned __int128 s) { gbits.s5 = s & 7; }
void p21090(unsigned __int128 s) { gbits.l40 = s; }
void p21091(unsigned __int128 s) { gbits.l40 = s & 7; }
