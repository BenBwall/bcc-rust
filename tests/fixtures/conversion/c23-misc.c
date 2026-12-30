enum E { E0, E1, E2 };
enum G { G0 = -1, G1 = 300 };
struct Bits { unsigned u3 : 3; int s5 : 5; unsigned u31 : 31; _Bool b1 : 1; long l40 : 40; };
enum F : unsigned char { F0, F1 };
_Bool g_b; void take_b(_Bool);
char g_c; void take_c(char);
unsigned char g_uc; void take_uc(unsigned char);
short g_s; void take_s(short);
int g_i; void take_i(int);
unsigned g_u; void take_u(unsigned);
long g_l; void take_l(long);
unsigned long g_ul; void take_ul(unsigned long);
enum E g_e; void take_e(enum E);
float g_f; void take_f(float);
double g_d; void take_d(double);
_BitInt(17) g_bi17; void take_bi17(_BitInt(17));
void take_old();
struct Bits gbits; int garr[1000];
void p6255(_Bool s) { gbits.u3 = s; }
void p6256(_Bool s) { gbits.u3 = s & 7; }
void p6257(_Bool s) { gbits.s5 = s; }
void p6258(_Bool s) { gbits.s5 = s & 7; }
void p6259(_Bool s) { gbits.u31 = s; }
void p6260(_Bool s) { gbits.u31 = s & 7; }
void p6261(_Bool s) { gbits.b1 = s; }
void p6262(_Bool s) { gbits.b1 = s & 7; }
void p6263(_Bool s) { gbits.l40 = s; }
void p6264(_Bool s) { gbits.l40 = s & 7; }
int p6265(_Bool s) { return garr[s]; }
int p6266(int x, _Bool s) { return x << s; }
int p6267(_Bool s) { return s ? 1 : 0; }
int p6268(_Bool s) { return s && 1; }
void p6269(char s) { gbits.u3 = s; }
void p6270(char s) { gbits.u3 = s & 7; }
void p6271(char s) { gbits.s5 = s; }
void p6272(char s) { gbits.s5 = s & 7; }
void p6273(char s) { gbits.u31 = s; }
void p6274(char s) { gbits.u31 = s & 7; }
void p6275(char s) { gbits.b1 = s; }
void p6276(char s) { gbits.b1 = s & 7; }
void p6277(char s) { gbits.l40 = s; }
void p6278(char s) { gbits.l40 = s & 7; }
int p6279(char s) { return garr[s]; }
int p6280(int x, char s) { return x << s; }
int p6281(char s) { return s ? 1 : 0; }
int p6282(char s) { return s && 1; }
void p6283(unsigned char s) { gbits.u3 = s; }
void p6284(unsigned char s) { gbits.u3 = s & 7; }
void p6285(unsigned char s) { gbits.s5 = s; }
void p6286(unsigned char s) { gbits.s5 = s & 7; }
void p6287(unsigned char s) { gbits.u31 = s; }
void p6288(unsigned char s) { gbits.u31 = s & 7; }
void p6289(unsigned char s) { gbits.b1 = s; }
void p6290(unsigned char s) { gbits.b1 = s & 7; }
void p6291(unsigned char s) { gbits.l40 = s; }
void p6292(unsigned char s) { gbits.l40 = s & 7; }
int p6293(unsigned char s) { return garr[s]; }
int p6294(int x, unsigned char s) { return x << s; }
int p6295(unsigned char s) { return s ? 1 : 0; }
int p6296(unsigned char s) { return s && 1; }
void p6297(short s) { gbits.u3 = s; }
void p6298(short s) { gbits.u3 = s & 7; }
void p6299(short s) { gbits.s5 = s; }
void p6300(short s) { gbits.s5 = s & 7; }
void p6301(short s) { gbits.u31 = s; }
void p6302(short s) { gbits.u31 = s & 7; }
void p6303(short s) { gbits.b1 = s; }
void p6304(short s) { gbits.b1 = s & 7; }
void p6305(short s) { gbits.l40 = s; }
void p6306(short s) { gbits.l40 = s & 7; }
int p6307(short s) { return garr[s]; }
int p6308(int x, short s) { return x << s; }
int p6309(short s) { return s ? 1 : 0; }
int p6310(short s) { return s && 1; }
void p6311(int s) { gbits.u3 = s; }
void p6312(int s) { gbits.u3 = s & 7; }
void p6313(int s) { gbits.s5 = s; }
void p6314(int s) { gbits.s5 = s & 7; }
void p6315(int s) { gbits.u31 = s; }
void p6316(int s) { gbits.u31 = s & 7; }
void p6317(int s) { gbits.b1 = s; }
void p6318(int s) { gbits.b1 = s & 7; }
void p6319(int s) { gbits.l40 = s; }
void p6320(int s) { gbits.l40 = s & 7; }
int p6321(int s) { return garr[s]; }
int p6322(int x, int s) { return x << s; }
int p6323(int s) { return s ? 1 : 0; }
int p6324(int s) { return s && 1; }
void p6325(unsigned s) { gbits.u3 = s; }
void p6326(unsigned s) { gbits.u3 = s & 7; }
void p6327(unsigned s) { gbits.s5 = s; }
void p6328(unsigned s) { gbits.s5 = s & 7; }
void p6329(unsigned s) { gbits.u31 = s; }
void p6330(unsigned s) { gbits.u31 = s & 7; }
void p6331(unsigned s) { gbits.b1 = s; }
void p6332(unsigned s) { gbits.b1 = s & 7; }
void p6333(unsigned s) { gbits.l40 = s; }
void p6334(unsigned s) { gbits.l40 = s & 7; }
int p6335(unsigned s) { return garr[s]; }
int p6336(int x, unsigned s) { return x << s; }
int p6337(unsigned s) { return s ? 1 : 0; }
int p6338(unsigned s) { return s && 1; }
void p6339(long s) { gbits.u3 = s; }
void p6340(long s) { gbits.u3 = s & 7; }
void p6341(long s) { gbits.s5 = s; }
void p6342(long s) { gbits.s5 = s & 7; }
void p6343(long s) { gbits.u31 = s; }
void p6344(long s) { gbits.u31 = s & 7; }
void p6345(long s) { gbits.b1 = s; }
void p6346(long s) { gbits.b1 = s & 7; }
void p6347(long s) { gbits.l40 = s; }
void p6348(long s) { gbits.l40 = s & 7; }
int p6349(long s) { return garr[s]; }
int p6350(int x, long s) { return x << s; }
int p6351(long s) { return s ? 1 : 0; }
int p6352(long s) { return s && 1; }
void p6353(unsigned long s) { gbits.u3 = s; }
void p6354(unsigned long s) { gbits.u3 = s & 7; }
void p6355(unsigned long s) { gbits.s5 = s; }
void p6356(unsigned long s) { gbits.s5 = s & 7; }
void p6357(unsigned long s) { gbits.u31 = s; }
void p6358(unsigned long s) { gbits.u31 = s & 7; }
void p6359(unsigned long s) { gbits.b1 = s; }
void p6360(unsigned long s) { gbits.b1 = s & 7; }
void p6361(unsigned long s) { gbits.l40 = s; }
void p6362(unsigned long s) { gbits.l40 = s & 7; }
int p6363(unsigned long s) { return garr[s]; }
int p6364(int x, unsigned long s) { return x << s; }
int p6365(unsigned long s) { return s ? 1 : 0; }
int p6366(unsigned long s) { return s && 1; }
void p6367(enum E s) { gbits.u3 = s; }
void p6368(enum E s) { gbits.u3 = s & 7; }
void p6369(enum E s) { gbits.s5 = s; }
void p6370(enum E s) { gbits.s5 = s & 7; }
void p6371(enum E s) { gbits.u31 = s; }
void p6372(enum E s) { gbits.u31 = s & 7; }
void p6373(enum E s) { gbits.b1 = s; }
void p6374(enum E s) { gbits.b1 = s & 7; }
void p6375(enum E s) { gbits.l40 = s; }
void p6376(enum E s) { gbits.l40 = s & 7; }
int p6377(enum E s) { return garr[s]; }
int p6378(int x, enum E s) { return x << s; }
int p6379(enum E s) { return s ? 1 : 0; }
int p6380(enum E s) { return s && 1; }
void p6381(float s) { gbits.u3 = s; }
void p6382(float s) { gbits.s5 = s; }
void p6383(float s) { gbits.u31 = s; }
void p6384(float s) { gbits.b1 = s; }
void p6385(float s) { gbits.l40 = s; }
int p6386(float s) { return s ? 1 : 0; }
int p6387(float s) { return s && 1; }
void p6388(double s) { gbits.u3 = s; }
void p6389(double s) { gbits.s5 = s; }
void p6390(double s) { gbits.u31 = s; }
void p6391(double s) { gbits.b1 = s; }
void p6392(double s) { gbits.l40 = s; }
int p6393(double s) { return s ? 1 : 0; }
int p6394(double s) { return s && 1; }
void p6395(_BitInt(17) s) { gbits.u3 = s; }
void p6396(_BitInt(17) s) { gbits.u3 = s & 7; }
void p6397(_BitInt(17) s) { gbits.s5 = s; }
void p6398(_BitInt(17) s) { gbits.s5 = s & 7; }
void p6399(_BitInt(17) s) { gbits.u31 = s; }
void p6400(_BitInt(17) s) { gbits.u31 = s & 7; }
void p6401(_BitInt(17) s) { gbits.b1 = s; }
void p6402(_BitInt(17) s) { gbits.b1 = s & 7; }
void p6403(_BitInt(17) s) { gbits.l40 = s; }
void p6404(_BitInt(17) s) { gbits.l40 = s & 7; }
int p6405(_BitInt(17) s) { return garr[s]; }
int p6406(int x, _BitInt(17) s) { return x << s; }
int p6407(_BitInt(17) s) { return s ? 1 : 0; }
int p6408(_BitInt(17) s) { return s && 1; }
void p6409(void) { gbits.u3 = 0; }
void p6410(void) { gbits.u3 = 1; }
void p6411(void) { gbits.u3 = 7; }
void p6412(void) { gbits.u3 = 8; }
void p6413(void) { gbits.u3 = -1; }
void p6414(void) { gbits.u3 = 15; }
void p6415(void) { gbits.u3 = 16; }
void p6416(void) { gbits.u3 = -16; }
void p6417(void) { gbits.u3 = -17; }
void p6418(void) { gbits.u3 = 255; }
void p6419(void) { gbits.u3 = 1.5; }
void p6420(void) { gbits.u3 = 0; }
void p6421(void) { gbits.u3 = 1; }
void p6422(void) { gbits.u3 = 7; }
void p6423(void) { gbits.u3 = 8; }
void p6424(void) { gbits.u3 = -1; }
void p6425(void) { gbits.u3 = 15; }
void p6426(void) { gbits.u3 = 16; }
void p6427(void) { gbits.u3 = -16; }
void p6428(void) { gbits.u3 = -17; }
void p6429(void) { gbits.u3 = 255; }
void p6430(void) { gbits.u3 = 1.5; }
void p6431(void) { gbits.u3 = 0; }
void p6432(void) { gbits.u3 = 1; }
void p6433(void) { gbits.u3 = 7; }
void p6434(void) { gbits.u3 = 8; }
void p6435(void) { gbits.u3 = -1; }
void p6436(void) { gbits.u3 = 15; }
void p6437(void) { gbits.u3 = 16; }
void p6438(void) { gbits.u3 = -16; }
void p6439(void) { gbits.u3 = -17; }
void p6440(void) { gbits.u3 = 255; }
void p6441(void) { gbits.u3 = 1.5; }
void p6442(void) { gbits.u3 = 0; }
void p6443(void) { gbits.u3 = 1; }
void p6444(void) { gbits.u3 = 7; }
void p6445(void) { gbits.u3 = 8; }
void p6446(void) { gbits.u3 = -1; }
void p6447(void) { gbits.u3 = 15; }
void p6448(void) { gbits.u3 = 16; }
void p6449(void) { gbits.u3 = -16; }
void p6450(void) { gbits.u3 = -17; }
void p6451(void) { gbits.u3 = 255; }
void p6452(void) { gbits.u3 = 1.5; }
void p6453(void) { gbits.u3 = 0; }
void p6454(void) { gbits.u3 = 1; }
void p6455(void) { gbits.u3 = 7; }
void p6456(void) { gbits.u3 = 8; }
void p6457(void) { gbits.u3 = -1; }
void p6458(void) { gbits.u3 = 15; }
void p6459(void) { gbits.u3 = 16; }
void p6460(void) { gbits.u3 = -16; }
void p6461(void) { gbits.u3 = -17; }
void p6462(void) { gbits.u3 = 255; }
void p6463(void) { gbits.u3 = 1.5; }
void p6464(void) { gbits.u3 = 0; }
void p6465(void) { gbits.u3 = 1; }
void p6466(void) { gbits.u3 = 7; }
void p6467(void) { gbits.u3 = 8; }
void p6468(void) { gbits.u3 = -1; }
void p6469(void) { gbits.u3 = 15; }
void p6470(void) { gbits.u3 = 16; }
void p6471(void) { gbits.u3 = -16; }
void p6472(void) { gbits.u3 = -17; }
void p6473(void) { gbits.u3 = 255; }
void p6474(void) { gbits.u3 = 1.5; }
void p6475(void) { gbits.u3 = 0; }
void p6476(void) { gbits.u3 = 1; }
void p6477(void) { gbits.u3 = 7; }
void p6478(void) { gbits.u3 = 8; }
void p6479(void) { gbits.u3 = -1; }
void p6480(void) { gbits.u3 = 15; }
void p6481(void) { gbits.u3 = 16; }
void p6482(void) { gbits.u3 = -16; }
void p6483(void) { gbits.u3 = -17; }
void p6484(void) { gbits.u3 = 255; }
void p6485(void) { gbits.u3 = 1.5; }
void p6486(void) { gbits.u3 = 0; }
void p6487(void) { gbits.u3 = 1; }
void p6488(void) { gbits.u3 = 7; }
void p6489(void) { gbits.u3 = 8; }
void p6490(void) { gbits.u3 = -1; }
void p6491(void) { gbits.u3 = 15; }
void p6492(void) { gbits.u3 = 16; }
void p6493(void) { gbits.u3 = -16; }
void p6494(void) { gbits.u3 = -17; }
void p6495(void) { gbits.u3 = 255; }
void p6496(void) { gbits.u3 = 1.5; }
void p6497(void) { gbits.u3 = 0; }
void p6498(void) { gbits.u3 = 1; }
void p6499(void) { gbits.u3 = 7; }
void p6500(void) { gbits.u3 = 8; }
void p6501(void) { gbits.u3 = -1; }
void p6502(void) { gbits.u3 = 15; }
void p6503(void) { gbits.u3 = 16; }
void p6504(void) { gbits.u3 = -16; }
void p6505(void) { gbits.u3 = -17; }
void p6506(void) { gbits.u3 = 255; }
void p6507(void) { gbits.u3 = 1.5; }
void p6508(void) { gbits.u3 = 0; }
void p6509(void) { gbits.u3 = 1; }
void p6510(void) { gbits.u3 = 7; }
void p6511(void) { gbits.u3 = 8; }
void p6512(void) { gbits.u3 = -1; }
void p6513(void) { gbits.u3 = 15; }
void p6514(void) { gbits.u3 = 16; }
void p6515(void) { gbits.u3 = -16; }
void p6516(void) { gbits.u3 = -17; }
void p6517(void) { gbits.u3 = 255; }
void p6518(void) { gbits.u3 = 1.5; }
void p6519(void) { gbits.u3 = 0; }
void p6520(void) { gbits.u3 = 1; }
void p6521(void) { gbits.u3 = 7; }
void p6522(void) { gbits.u3 = 8; }
void p6523(void) { gbits.u3 = -1; }
void p6524(void) { gbits.u3 = 15; }
void p6525(void) { gbits.u3 = 16; }
void p6526(void) { gbits.u3 = -16; }
void p6527(void) { gbits.u3 = -17; }
void p6528(void) { gbits.u3 = 255; }
void p6529(void) { gbits.u3 = 1.5; }
void p6530(void) { gbits.u3 = 0; }
void p6531(void) { gbits.u3 = 1; }
void p6532(void) { gbits.u3 = 7; }
void p6533(void) { gbits.u3 = 8; }
void p6534(void) { gbits.u3 = -1; }
void p6535(void) { gbits.u3 = 15; }
void p6536(void) { gbits.u3 = 16; }
void p6537(void) { gbits.u3 = -16; }
void p6538(void) { gbits.u3 = -17; }
void p6539(void) { gbits.u3 = 255; }
void p6540(void) { gbits.u3 = 1.5; }
void p6541(void) { gbits.u3 = 0; }
void p6542(void) { struct Bits b = { .u3 = 0 }; gbits = b; }
void p6543(void) { gbits.s5 = 0; }
void p6544(void) { struct Bits b = { .s5 = 0 }; gbits = b; }
void p6545(void) { gbits.u31 = 0; }
void p6546(void) { struct Bits b = { .u31 = 0 }; gbits = b; }
void p6547(void) { gbits.b1 = 0; }
void p6548(void) { struct Bits b = { .b1 = 0 }; gbits = b; }
void p6549(void) { gbits.l40 = 0; }
void p6550(void) { struct Bits b = { .l40 = 0 }; gbits = b; }
void p6551(void) { gbits.u3 = 1; }
void p6552(void) { struct Bits b = { .u3 = 1 }; gbits = b; }
void p6553(void) { gbits.s5 = 1; }
void p6554(void) { struct Bits b = { .s5 = 1 }; gbits = b; }
void p6555(void) { gbits.u31 = 1; }
void p6556(void) { struct Bits b = { .u31 = 1 }; gbits = b; }
void p6557(void) { gbits.b1 = 1; }
void p6558(void) { struct Bits b = { .b1 = 1 }; gbits = b; }
void p6559(void) { gbits.l40 = 1; }
void p6560(void) { struct Bits b = { .l40 = 1 }; gbits = b; }
void p6561(void) { gbits.u3 = 7; }
void p6562(void) { struct Bits b = { .u3 = 7 }; gbits = b; }
void p6563(void) { gbits.s5 = 7; }
void p6564(void) { struct Bits b = { .s5 = 7 }; gbits = b; }
void p6565(void) { gbits.u31 = 7; }
void p6566(void) { struct Bits b = { .u31 = 7 }; gbits = b; }
void p6567(void) { gbits.b1 = 7; }
void p6568(void) { struct Bits b = { .b1 = 7 }; gbits = b; }
void p6569(void) { gbits.l40 = 7; }
void p6570(void) { struct Bits b = { .l40 = 7 }; gbits = b; }
void p6571(void) { gbits.u3 = 8; }
void p6572(void) { struct Bits b = { .u3 = 8 }; gbits = b; }
void p6573(void) { gbits.s5 = 8; }
void p6574(void) { struct Bits b = { .s5 = 8 }; gbits = b; }
void p6575(void) { gbits.u31 = 8; }
void p6576(void) { struct Bits b = { .u31 = 8 }; gbits = b; }
void p6577(void) { gbits.b1 = 8; }
void p6578(void) { struct Bits b = { .b1 = 8 }; gbits = b; }
void p6579(void) { gbits.l40 = 8; }
void p6580(void) { struct Bits b = { .l40 = 8 }; gbits = b; }
void p6581(void) { gbits.u3 = -1; }
void p6582(void) { struct Bits b = { .u3 = -1 }; gbits = b; }
void p6583(void) { gbits.s5 = -1; }
void p6584(void) { struct Bits b = { .s5 = -1 }; gbits = b; }
void p6585(void) { gbits.u31 = -1; }
void p6586(void) { struct Bits b = { .u31 = -1 }; gbits = b; }
void p6587(void) { gbits.b1 = -1; }
void p6588(void) { struct Bits b = { .b1 = -1 }; gbits = b; }
void p6589(void) { gbits.l40 = -1; }
void p6590(void) { struct Bits b = { .l40 = -1 }; gbits = b; }
void p6591(void) { gbits.u3 = 15; }
void p6592(void) { struct Bits b = { .u3 = 15 }; gbits = b; }
void p6593(void) { gbits.s5 = 15; }
void p6594(void) { struct Bits b = { .s5 = 15 }; gbits = b; }
void p6595(void) { gbits.u31 = 15; }
void p6596(void) { struct Bits b = { .u31 = 15 }; gbits = b; }
void p6597(void) { gbits.b1 = 15; }
void p6598(void) { struct Bits b = { .b1 = 15 }; gbits = b; }
void p6599(void) { gbits.l40 = 15; }
void p6600(void) { struct Bits b = { .l40 = 15 }; gbits = b; }
void p6601(void) { gbits.u3 = 16; }
void p6602(void) { struct Bits b = { .u3 = 16 }; gbits = b; }
void p6603(void) { gbits.s5 = 16; }
void p6604(void) { struct Bits b = { .s5 = 16 }; gbits = b; }
void p6605(void) { gbits.u31 = 16; }
void p6606(void) { struct Bits b = { .u31 = 16 }; gbits = b; }
void p6607(void) { gbits.b1 = 16; }
void p6608(void) { struct Bits b = { .b1 = 16 }; gbits = b; }
void p6609(void) { gbits.l40 = 16; }
void p6610(void) { struct Bits b = { .l40 = 16 }; gbits = b; }
void p6611(void) { gbits.u3 = -16; }
void p6612(void) { struct Bits b = { .u3 = -16 }; gbits = b; }
void p6613(void) { gbits.s5 = -16; }
void p6614(void) { struct Bits b = { .s5 = -16 }; gbits = b; }
void p6615(void) { gbits.u31 = -16; }
void p6616(void) { struct Bits b = { .u31 = -16 }; gbits = b; }
void p6617(void) { gbits.b1 = -16; }
void p6618(void) { struct Bits b = { .b1 = -16 }; gbits = b; }
void p6619(void) { gbits.l40 = -16; }
void p6620(void) { struct Bits b = { .l40 = -16 }; gbits = b; }
void p6621(void) { gbits.u3 = -17; }
void p6622(void) { struct Bits b = { .u3 = -17 }; gbits = b; }
void p6623(void) { gbits.s5 = -17; }
void p6624(void) { struct Bits b = { .s5 = -17 }; gbits = b; }
void p6625(void) { gbits.u31 = -17; }
void p6626(void) { struct Bits b = { .u31 = -17 }; gbits = b; }
void p6627(void) { gbits.b1 = -17; }
void p6628(void) { struct Bits b = { .b1 = -17 }; gbits = b; }
void p6629(void) { gbits.l40 = -17; }
void p6630(void) { struct Bits b = { .l40 = -17 }; gbits = b; }
void p6631(void) { gbits.u3 = 255; }
void p6632(void) { struct Bits b = { .u3 = 255 }; gbits = b; }
void p6633(void) { gbits.s5 = 255; }
void p6634(void) { struct Bits b = { .s5 = 255 }; gbits = b; }
void p6635(void) { gbits.u31 = 255; }
void p6636(void) { struct Bits b = { .u31 = 255 }; gbits = b; }
void p6637(void) { gbits.b1 = 255; }
void p6638(void) { struct Bits b = { .b1 = 255 }; gbits = b; }
void p6639(void) { gbits.l40 = 255; }
void p6640(void) { struct Bits b = { .l40 = 255 }; gbits = b; }
void p6641(void) { gbits.u3 = 1.5; }
void p6642(void) { struct Bits b = { .u3 = 1.5 }; gbits = b; }
void p6643(void) { gbits.s5 = 1.5; }
void p6644(void) { struct Bits b = { .s5 = 1.5 }; gbits = b; }
void p6645(void) { gbits.u31 = 1.5; }
void p6646(void) { struct Bits b = { .u31 = 1.5 }; gbits = b; }
void p6647(void) { gbits.b1 = 1.5; }
void p6648(void) { struct Bits b = { .b1 = 1.5 }; gbits = b; }
void p6649(void) { gbits.l40 = 1.5; }
void p6650(void) { struct Bits b = { .l40 = 1.5 }; gbits = b; }
void p6651(void) { gbits.u3 = 2; }
void p6652(void) { struct Bits b = { .u3 = 2 }; gbits = b; }
void p6653(void) { gbits.s5 = 2; }
void p6654(void) { struct Bits b = { .s5 = 2 }; gbits = b; }
void p6655(void) { gbits.u31 = 2; }
void p6656(void) { struct Bits b = { .u31 = 2 }; gbits = b; }
void p6657(void) { gbits.b1 = 2; }
void p6658(void) { struct Bits b = { .b1 = 2 }; gbits = b; }
void p6659(void) { gbits.l40 = 2; }
void p6660(void) { struct Bits b = { .l40 = 2 }; gbits = b; }
void p6661(void) { gbits.u3 = -2; }
void p6662(void) { struct Bits b = { .u3 = -2 }; gbits = b; }
void p6663(void) { gbits.s5 = -2; }
void p6664(void) { struct Bits b = { .s5 = -2 }; gbits = b; }
void p6665(void) { gbits.u31 = -2; }
void p6666(void) { struct Bits b = { .u31 = -2 }; gbits = b; }
void p6667(void) { gbits.b1 = -2; }
void p6668(void) { struct Bits b = { .b1 = -2 }; gbits = b; }
void p6669(void) { gbits.l40 = -2; }
void p6670(void) { struct Bits b = { .l40 = -2 }; gbits = b; }
int p6671(void) { return "x" ? 1 : 0; }
_Bool p6672(void) { return "x"; }
int p6673(int x) { return x && "y"; }
void p6674(void) { g_b = "x"; }
void p6675(enum G g) { g_e = g; }
void p6676(void) { g_e = G1; }
void p6677(int x) { g_b = x * 2; }
void p6678(int x) { g_b = x << 1; }
int p6679(int x) { if (x * 2) return 1; return 0; }
int p6680(int x, int y) { return x ? y : 2; }
