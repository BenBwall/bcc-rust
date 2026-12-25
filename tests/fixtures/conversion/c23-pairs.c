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
void p0(_Bool s) { g_b = s; }
void p1(_Bool s) { _Bool t = s; take_b(t); }
void p2(_Bool s) { take_b(s); }
_Bool p3(_Bool s) { return s; }
void p4(_Bool s, int c) { g_b = c ? s : g_b; }
void p5(_Bool s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p6(_Bool s, _Bool t) { (void)(s < t); }
void p7(_Bool s, _Bool t) { (void)(s == t); }
void p8(_Bool s, _Bool t) { (void)(s + t); }
void p9(_Bool s, _Bool t) { (void)(s & t); }
void p10(_Bool s, _Bool t) { (void)(s - t); }
void p11(char s) { g_b = s; }
void p12(char s) { _Bool t = s; take_b(t); }
void p13(char s) { take_b(s); }
_Bool p14(char s) { return s; }
void p15(char s, int c) { g_b = c ? s : g_b; }
void p16(char s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p17(char s, _Bool t) { (void)(s < t); }
void p18(char s, _Bool t) { (void)(s == t); }
void p19(char s, _Bool t) { (void)(s + t); }
void p20(char s, _Bool t) { (void)(s & t); }
void p21(char s, _Bool t) { (void)(s - t); }
void p22(unsigned char s) { g_b = s; }
void p23(unsigned char s) { _Bool t = s; take_b(t); }
void p24(unsigned char s) { take_b(s); }
_Bool p25(unsigned char s) { return s; }
void p26(unsigned char s, int c) { g_b = c ? s : g_b; }
void p27(unsigned char s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p28(unsigned char s, _Bool t) { (void)(s < t); }
void p29(unsigned char s, _Bool t) { (void)(s == t); }
void p30(unsigned char s, _Bool t) { (void)(s + t); }
void p31(unsigned char s, _Bool t) { (void)(s & t); }
void p32(unsigned char s, _Bool t) { (void)(s - t); }
void p33(short s) { g_b = s; }
void p34(short s) { _Bool t = s; take_b(t); }
void p35(short s) { take_b(s); }
_Bool p36(short s) { return s; }
void p37(short s, int c) { g_b = c ? s : g_b; }
void p38(short s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p39(short s, _Bool t) { (void)(s < t); }
void p40(short s, _Bool t) { (void)(s == t); }
void p41(short s, _Bool t) { (void)(s + t); }
void p42(short s, _Bool t) { (void)(s & t); }
void p43(short s, _Bool t) { (void)(s - t); }
void p44(int s) { g_b = s; }
void p45(int s) { _Bool t = s; take_b(t); }
void p46(int s) { take_b(s); }
_Bool p47(int s) { return s; }
void p48(int s, int c) { g_b = c ? s : g_b; }
void p49(int s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p50(int s, _Bool t) { (void)(s < t); }
void p51(int s, _Bool t) { (void)(s == t); }
void p52(int s, _Bool t) { (void)(s + t); }
void p53(int s, _Bool t) { (void)(s & t); }
void p54(int s, _Bool t) { (void)(s - t); }
void p55(unsigned s) { g_b = s; }
void p56(unsigned s) { _Bool t = s; take_b(t); }
void p57(unsigned s) { take_b(s); }
_Bool p58(unsigned s) { return s; }
void p59(unsigned s, int c) { g_b = c ? s : g_b; }
void p60(unsigned s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p61(unsigned s, _Bool t) { (void)(s < t); }
void p62(unsigned s, _Bool t) { (void)(s == t); }
void p63(unsigned s, _Bool t) { (void)(s + t); }
void p64(unsigned s, _Bool t) { (void)(s & t); }
void p65(unsigned s, _Bool t) { (void)(s - t); }
void p66(long s) { g_b = s; }
void p67(long s) { _Bool t = s; take_b(t); }
void p68(long s) { take_b(s); }
_Bool p69(long s) { return s; }
void p70(long s, int c) { g_b = c ? s : g_b; }
void p71(long s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p72(long s, _Bool t) { (void)(s < t); }
void p73(long s, _Bool t) { (void)(s == t); }
void p74(long s, _Bool t) { (void)(s + t); }
void p75(long s, _Bool t) { (void)(s & t); }
void p76(long s, _Bool t) { (void)(s - t); }
void p77(unsigned long s) { g_b = s; }
void p78(unsigned long s) { _Bool t = s; take_b(t); }
void p79(unsigned long s) { take_b(s); }
_Bool p80(unsigned long s) { return s; }
void p81(unsigned long s, int c) { g_b = c ? s : g_b; }
void p82(unsigned long s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p83(unsigned long s, _Bool t) { (void)(s < t); }
void p84(unsigned long s, _Bool t) { (void)(s == t); }
void p85(unsigned long s, _Bool t) { (void)(s + t); }
void p86(unsigned long s, _Bool t) { (void)(s & t); }
void p87(unsigned long s, _Bool t) { (void)(s - t); }
void p88(enum E s) { g_b = s; }
void p89(enum E s) { _Bool t = s; take_b(t); }
void p90(enum E s) { take_b(s); }
_Bool p91(enum E s) { return s; }
void p92(enum E s, int c) { g_b = c ? s : g_b; }
void p93(enum E s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p94(enum E s, _Bool t) { (void)(s < t); }
void p95(enum E s, _Bool t) { (void)(s == t); }
void p96(enum E s, _Bool t) { (void)(s + t); }
void p97(enum E s, _Bool t) { (void)(s & t); }
void p98(enum E s, _Bool t) { (void)(s - t); }
void p99(float s) { g_b = s; }
void p100(float s) { _Bool t = s; take_b(t); }
void p101(float s) { take_b(s); }
_Bool p102(float s) { return s; }
void p103(float s, int c) { g_b = c ? s : g_b; }
void p104(float s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p105(float s, _Bool t) { (void)(s < t); }
void p106(float s, _Bool t) { (void)(s == t); }
void p107(float s, _Bool t) { (void)(s + t); }
void p108(float s, _Bool t) { (void)(s - t); }
void p109(double s) { g_b = s; }
void p110(double s) { _Bool t = s; take_b(t); }
void p111(double s) { take_b(s); }
_Bool p112(double s) { return s; }
void p113(double s, int c) { g_b = c ? s : g_b; }
void p114(double s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p115(double s, _Bool t) { (void)(s < t); }
void p116(double s, _Bool t) { (void)(s == t); }
void p117(double s, _Bool t) { (void)(s + t); }
void p118(double s, _Bool t) { (void)(s - t); }
void p119(_BitInt(17) s) { g_b = s; }
void p120(_BitInt(17) s) { _Bool t = s; take_b(t); }
void p121(_BitInt(17) s) { take_b(s); }
_Bool p122(_BitInt(17) s) { return s; }
void p123(_BitInt(17) s, int c) { g_b = c ? s : g_b; }
void p124(_BitInt(17) s) { _Bool a[2] = { s, 0 }; take_b(a[0]); }
void p125(_BitInt(17) s, _Bool t) { (void)(s < t); }
void p126(_BitInt(17) s, _Bool t) { (void)(s == t); }
void p127(_BitInt(17) s, _Bool t) { (void)(s + t); }
void p128(_BitInt(17) s, _Bool t) { (void)(s & t); }
void p129(_BitInt(17) s, _Bool t) { (void)(s - t); }
void p130(_Bool s) { g_c = s; }
void p131(_Bool s) { char t = s; take_c(t); }
void p132(_Bool s) { take_c(s); }
char p133(_Bool s) { return s; }
void p134(_Bool s, int c) { g_c = c ? s : g_c; }
void p135(_Bool s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p136(_Bool s, char t) { (void)(s < t); }
void p137(_Bool s, char t) { (void)(s == t); }
void p138(_Bool s, char t) { (void)(s + t); }
void p139(_Bool s, char t) { (void)(s & t); }
void p140(_Bool s, char t) { (void)(s - t); }
void p141(char s) { g_c = s; }
void p142(char s) { char t = s; take_c(t); }
void p143(char s) { take_c(s); }
char p144(char s) { return s; }
void p145(char s, int c) { g_c = c ? s : g_c; }
void p146(char s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p147(char s) { g_c += s; }
void p148(char s) { g_c *= s; }
void p149(char s) { g_c -= s; }
void p150(char s) { g_c |= s; }
void p151(char s) { g_c <<= s; }
void p152(char s) { g_c /= s; }
void p153(char s, char t) { (void)(s < t); }
void p154(char s, char t) { (void)(s == t); }
void p155(char s, char t) { (void)(s + t); }
void p156(char s, char t) { (void)(s & t); }
void p157(char s, char t) { (void)(s - t); }
void p158(unsigned char s) { g_c = s; }
void p159(unsigned char s) { char t = s; take_c(t); }
void p160(unsigned char s) { take_c(s); }
char p161(unsigned char s) { return s; }
void p162(unsigned char s, int c) { g_c = c ? s : g_c; }
void p163(unsigned char s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p164(unsigned char s) { g_c += s; }
void p165(unsigned char s) { g_c *= s; }
void p166(unsigned char s) { g_c -= s; }
void p167(unsigned char s) { g_c |= s; }
void p168(unsigned char s) { g_c <<= s; }
void p169(unsigned char s) { g_c /= s; }
void p170(unsigned char s, char t) { (void)(s < t); }
void p171(unsigned char s, char t) { (void)(s == t); }
void p172(unsigned char s, char t) { (void)(s + t); }
void p173(unsigned char s, char t) { (void)(s & t); }
void p174(unsigned char s, char t) { (void)(s - t); }
void p175(short s) { g_c = s; }
void p176(short s) { char t = s; take_c(t); }
void p177(short s) { take_c(s); }
char p178(short s) { return s; }
void p179(short s, int c) { g_c = c ? s : g_c; }
void p180(short s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p181(short s) { g_c += s; }
void p182(short s) { g_c *= s; }
void p183(short s) { g_c -= s; }
void p184(short s) { g_c |= s; }
void p185(short s) { g_c <<= s; }
void p186(short s) { g_c /= s; }
void p187(short s, char t) { (void)(s < t); }
void p188(short s, char t) { (void)(s == t); }
void p189(short s, char t) { (void)(s + t); }
void p190(short s, char t) { (void)(s & t); }
void p191(short s, char t) { (void)(s - t); }
void p192(int s) { g_c = s; }
void p193(int s) { char t = s; take_c(t); }
void p194(int s) { take_c(s); }
char p195(int s) { return s; }
void p196(int s, int c) { g_c = c ? s : g_c; }
void p197(int s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p198(int s) { g_c += s; }
void p199(int s) { g_c *= s; }
void p200(int s) { g_c -= s; }
void p201(int s) { g_c |= s; }
void p202(int s) { g_c <<= s; }
void p203(int s) { g_c /= s; }
void p204(int s, char t) { (void)(s < t); }
void p205(int s, char t) { (void)(s == t); }
void p206(int s, char t) { (void)(s + t); }
void p207(int s, char t) { (void)(s & t); }
void p208(int s, char t) { (void)(s - t); }
void p209(unsigned s) { g_c = s; }
void p210(unsigned s) { char t = s; take_c(t); }
void p211(unsigned s) { take_c(s); }
char p212(unsigned s) { return s; }
void p213(unsigned s, int c) { g_c = c ? s : g_c; }
void p214(unsigned s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p215(unsigned s) { g_c += s; }
void p216(unsigned s) { g_c *= s; }
void p217(unsigned s) { g_c -= s; }
void p218(unsigned s) { g_c |= s; }
void p219(unsigned s) { g_c <<= s; }
void p220(unsigned s) { g_c /= s; }
void p221(unsigned s, char t) { (void)(s < t); }
void p222(unsigned s, char t) { (void)(s == t); }
void p223(unsigned s, char t) { (void)(s + t); }
void p224(unsigned s, char t) { (void)(s & t); }
void p225(unsigned s, char t) { (void)(s - t); }
void p226(long s) { g_c = s; }
void p227(long s) { char t = s; take_c(t); }
void p228(long s) { take_c(s); }
char p229(long s) { return s; }
void p230(long s, int c) { g_c = c ? s : g_c; }
void p231(long s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p232(long s) { g_c += s; }
void p233(long s) { g_c *= s; }
void p234(long s) { g_c -= s; }
void p235(long s) { g_c |= s; }
void p236(long s) { g_c <<= s; }
void p237(long s) { g_c /= s; }
void p238(long s, char t) { (void)(s < t); }
void p239(long s, char t) { (void)(s == t); }
void p240(long s, char t) { (void)(s + t); }
void p241(long s, char t) { (void)(s & t); }
void p242(long s, char t) { (void)(s - t); }
void p243(unsigned long s) { g_c = s; }
void p244(unsigned long s) { char t = s; take_c(t); }
void p245(unsigned long s) { take_c(s); }
char p246(unsigned long s) { return s; }
void p247(unsigned long s, int c) { g_c = c ? s : g_c; }
void p248(unsigned long s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p249(unsigned long s) { g_c += s; }
void p250(unsigned long s) { g_c *= s; }
void p251(unsigned long s) { g_c -= s; }
void p252(unsigned long s) { g_c |= s; }
void p253(unsigned long s) { g_c <<= s; }
void p254(unsigned long s) { g_c /= s; }
void p255(unsigned long s, char t) { (void)(s < t); }
void p256(unsigned long s, char t) { (void)(s == t); }
void p257(unsigned long s, char t) { (void)(s + t); }
void p258(unsigned long s, char t) { (void)(s & t); }
void p259(unsigned long s, char t) { (void)(s - t); }
void p260(enum E s) { g_c = s; }
void p261(enum E s) { char t = s; take_c(t); }
void p262(enum E s) { take_c(s); }
char p263(enum E s) { return s; }
void p264(enum E s, int c) { g_c = c ? s : g_c; }
void p265(enum E s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p266(enum E s) { g_c += s; }
void p267(enum E s) { g_c *= s; }
void p268(enum E s) { g_c -= s; }
void p269(enum E s) { g_c |= s; }
void p270(enum E s) { g_c <<= s; }
void p271(enum E s) { g_c /= s; }
void p272(enum E s, char t) { (void)(s < t); }
void p273(enum E s, char t) { (void)(s == t); }
void p274(enum E s, char t) { (void)(s + t); }
void p275(enum E s, char t) { (void)(s & t); }
void p276(enum E s, char t) { (void)(s - t); }
void p277(float s) { g_c = s; }
void p278(float s) { char t = s; take_c(t); }
void p279(float s) { take_c(s); }
char p280(float s) { return s; }
void p281(float s, int c) { g_c = c ? s : g_c; }
void p282(float s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p283(float s) { g_c += s; }
void p284(float s) { g_c *= s; }
void p285(float s) { g_c -= s; }
void p286(float s) { g_c /= s; }
void p287(float s, char t) { (void)(s < t); }
void p288(float s, char t) { (void)(s == t); }
void p289(float s, char t) { (void)(s + t); }
void p290(float s, char t) { (void)(s - t); }
void p291(double s) { g_c = s; }
void p292(double s) { char t = s; take_c(t); }
void p293(double s) { take_c(s); }
char p294(double s) { return s; }
void p295(double s, int c) { g_c = c ? s : g_c; }
void p296(double s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p297(double s) { g_c += s; }
void p298(double s) { g_c *= s; }
void p299(double s) { g_c -= s; }
void p300(double s) { g_c /= s; }
void p301(double s, char t) { (void)(s < t); }
void p302(double s, char t) { (void)(s == t); }
void p303(double s, char t) { (void)(s + t); }
void p304(double s, char t) { (void)(s - t); }
void p305(_BitInt(17) s) { g_c = s; }
void p306(_BitInt(17) s) { char t = s; take_c(t); }
void p307(_BitInt(17) s) { take_c(s); }
char p308(_BitInt(17) s) { return s; }
void p309(_BitInt(17) s, int c) { g_c = c ? s : g_c; }
void p310(_BitInt(17) s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p311(_BitInt(17) s) { g_c += s; }
void p312(_BitInt(17) s) { g_c *= s; }
void p313(_BitInt(17) s) { g_c -= s; }
void p314(_BitInt(17) s) { g_c |= s; }
void p315(_BitInt(17) s) { g_c <<= s; }
void p316(_BitInt(17) s) { g_c /= s; }
void p317(_BitInt(17) s, char t) { (void)(s < t); }
void p318(_BitInt(17) s, char t) { (void)(s == t); }
void p319(_BitInt(17) s, char t) { (void)(s + t); }
void p320(_BitInt(17) s, char t) { (void)(s & t); }
void p321(_BitInt(17) s, char t) { (void)(s - t); }
void p322(_Bool s) { g_uc = s; }
void p323(_Bool s) { unsigned char t = s; take_uc(t); }
void p324(_Bool s) { take_uc(s); }
unsigned char p325(_Bool s) { return s; }
void p326(_Bool s, int c) { g_uc = c ? s : g_uc; }
void p327(_Bool s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p328(_Bool s, unsigned char t) { (void)(s < t); }
void p329(_Bool s, unsigned char t) { (void)(s == t); }
void p330(_Bool s, unsigned char t) { (void)(s + t); }
void p331(_Bool s, unsigned char t) { (void)(s & t); }
void p332(_Bool s, unsigned char t) { (void)(s - t); }
void p333(char s) { g_uc = s; }
void p334(char s) { unsigned char t = s; take_uc(t); }
void p335(char s) { take_uc(s); }
unsigned char p336(char s) { return s; }
void p337(char s, int c) { g_uc = c ? s : g_uc; }
void p338(char s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p339(char s) { g_uc += s; }
void p340(char s) { g_uc *= s; }
void p341(char s) { g_uc -= s; }
void p342(char s) { g_uc |= s; }
void p343(char s) { g_uc <<= s; }
void p344(char s) { g_uc /= s; }
void p345(char s, unsigned char t) { (void)(s < t); }
void p346(char s, unsigned char t) { (void)(s == t); }
void p347(char s, unsigned char t) { (void)(s + t); }
void p348(char s, unsigned char t) { (void)(s & t); }
void p349(char s, unsigned char t) { (void)(s - t); }
void p350(unsigned char s) { g_uc = s; }
void p351(unsigned char s) { unsigned char t = s; take_uc(t); }
void p352(unsigned char s) { take_uc(s); }
unsigned char p353(unsigned char s) { return s; }
void p354(unsigned char s, int c) { g_uc = c ? s : g_uc; }
void p355(unsigned char s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p356(unsigned char s) { g_uc += s; }
void p357(unsigned char s) { g_uc *= s; }
void p358(unsigned char s) { g_uc -= s; }
void p359(unsigned char s) { g_uc |= s; }
void p360(unsigned char s) { g_uc <<= s; }
void p361(unsigned char s) { g_uc /= s; }
void p362(unsigned char s, unsigned char t) { (void)(s < t); }
void p363(unsigned char s, unsigned char t) { (void)(s == t); }
void p364(unsigned char s, unsigned char t) { (void)(s + t); }
void p365(unsigned char s, unsigned char t) { (void)(s & t); }
void p366(unsigned char s, unsigned char t) { (void)(s - t); }
void p367(short s) { g_uc = s; }
void p368(short s) { unsigned char t = s; take_uc(t); }
void p369(short s) { take_uc(s); }
unsigned char p370(short s) { return s; }
void p371(short s, int c) { g_uc = c ? s : g_uc; }
void p372(short s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p373(short s) { g_uc += s; }
void p374(short s) { g_uc *= s; }
void p375(short s) { g_uc -= s; }
void p376(short s) { g_uc |= s; }
void p377(short s) { g_uc <<= s; }
void p378(short s) { g_uc /= s; }
void p379(short s, unsigned char t) { (void)(s < t); }
void p380(short s, unsigned char t) { (void)(s == t); }
void p381(short s, unsigned char t) { (void)(s + t); }
void p382(short s, unsigned char t) { (void)(s & t); }
void p383(short s, unsigned char t) { (void)(s - t); }
void p384(int s) { g_uc = s; }
void p385(int s) { unsigned char t = s; take_uc(t); }
void p386(int s) { take_uc(s); }
unsigned char p387(int s) { return s; }
void p388(int s, int c) { g_uc = c ? s : g_uc; }
void p389(int s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p390(int s) { g_uc += s; }
void p391(int s) { g_uc *= s; }
void p392(int s) { g_uc -= s; }
void p393(int s) { g_uc |= s; }
void p394(int s) { g_uc <<= s; }
void p395(int s) { g_uc /= s; }
void p396(int s, unsigned char t) { (void)(s < t); }
void p397(int s, unsigned char t) { (void)(s == t); }
void p398(int s, unsigned char t) { (void)(s + t); }
void p399(int s, unsigned char t) { (void)(s & t); }
void p400(int s, unsigned char t) { (void)(s - t); }
void p401(unsigned s) { g_uc = s; }
void p402(unsigned s) { unsigned char t = s; take_uc(t); }
void p403(unsigned s) { take_uc(s); }
unsigned char p404(unsigned s) { return s; }
void p405(unsigned s, int c) { g_uc = c ? s : g_uc; }
void p406(unsigned s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p407(unsigned s) { g_uc += s; }
void p408(unsigned s) { g_uc *= s; }
void p409(unsigned s) { g_uc -= s; }
void p410(unsigned s) { g_uc |= s; }
void p411(unsigned s) { g_uc <<= s; }
void p412(unsigned s) { g_uc /= s; }
void p413(unsigned s, unsigned char t) { (void)(s < t); }
void p414(unsigned s, unsigned char t) { (void)(s == t); }
void p415(unsigned s, unsigned char t) { (void)(s + t); }
void p416(unsigned s, unsigned char t) { (void)(s & t); }
void p417(unsigned s, unsigned char t) { (void)(s - t); }
void p418(long s) { g_uc = s; }
void p419(long s) { unsigned char t = s; take_uc(t); }
void p420(long s) { take_uc(s); }
unsigned char p421(long s) { return s; }
void p422(long s, int c) { g_uc = c ? s : g_uc; }
void p423(long s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p424(long s) { g_uc += s; }
void p425(long s) { g_uc *= s; }
void p426(long s) { g_uc -= s; }
void p427(long s) { g_uc |= s; }
void p428(long s) { g_uc <<= s; }
void p429(long s) { g_uc /= s; }
void p430(long s, unsigned char t) { (void)(s < t); }
void p431(long s, unsigned char t) { (void)(s == t); }
void p432(long s, unsigned char t) { (void)(s + t); }
void p433(long s, unsigned char t) { (void)(s & t); }
void p434(long s, unsigned char t) { (void)(s - t); }
void p435(unsigned long s) { g_uc = s; }
void p436(unsigned long s) { unsigned char t = s; take_uc(t); }
void p437(unsigned long s) { take_uc(s); }
unsigned char p438(unsigned long s) { return s; }
void p439(unsigned long s, int c) { g_uc = c ? s : g_uc; }
void p440(unsigned long s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p441(unsigned long s) { g_uc += s; }
void p442(unsigned long s) { g_uc *= s; }
void p443(unsigned long s) { g_uc -= s; }
void p444(unsigned long s) { g_uc |= s; }
void p445(unsigned long s) { g_uc <<= s; }
void p446(unsigned long s) { g_uc /= s; }
void p447(unsigned long s, unsigned char t) { (void)(s < t); }
void p448(unsigned long s, unsigned char t) { (void)(s == t); }
void p449(unsigned long s, unsigned char t) { (void)(s + t); }
void p450(unsigned long s, unsigned char t) { (void)(s & t); }
void p451(unsigned long s, unsigned char t) { (void)(s - t); }
void p452(enum E s) { g_uc = s; }
void p453(enum E s) { unsigned char t = s; take_uc(t); }
void p454(enum E s) { take_uc(s); }
unsigned char p455(enum E s) { return s; }
void p456(enum E s, int c) { g_uc = c ? s : g_uc; }
void p457(enum E s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p458(enum E s) { g_uc += s; }
void p459(enum E s) { g_uc *= s; }
void p460(enum E s) { g_uc -= s; }
void p461(enum E s) { g_uc |= s; }
void p462(enum E s) { g_uc <<= s; }
void p463(enum E s) { g_uc /= s; }
void p464(enum E s, unsigned char t) { (void)(s < t); }
void p465(enum E s, unsigned char t) { (void)(s == t); }
void p466(enum E s, unsigned char t) { (void)(s + t); }
void p467(enum E s, unsigned char t) { (void)(s & t); }
void p468(enum E s, unsigned char t) { (void)(s - t); }
void p469(float s) { g_uc = s; }
void p470(float s) { unsigned char t = s; take_uc(t); }
void p471(float s) { take_uc(s); }
unsigned char p472(float s) { return s; }
void p473(float s, int c) { g_uc = c ? s : g_uc; }
void p474(float s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p475(float s) { g_uc += s; }
void p476(float s) { g_uc *= s; }
void p477(float s) { g_uc -= s; }
void p478(float s) { g_uc /= s; }
void p479(float s, unsigned char t) { (void)(s < t); }
void p480(float s, unsigned char t) { (void)(s == t); }
void p481(float s, unsigned char t) { (void)(s + t); }
void p482(float s, unsigned char t) { (void)(s - t); }
void p483(double s) { g_uc = s; }
void p484(double s) { unsigned char t = s; take_uc(t); }
void p485(double s) { take_uc(s); }
unsigned char p486(double s) { return s; }
void p487(double s, int c) { g_uc = c ? s : g_uc; }
void p488(double s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p489(double s) { g_uc += s; }
void p490(double s) { g_uc *= s; }
void p491(double s) { g_uc -= s; }
void p492(double s) { g_uc /= s; }
void p493(double s, unsigned char t) { (void)(s < t); }
void p494(double s, unsigned char t) { (void)(s == t); }
void p495(double s, unsigned char t) { (void)(s + t); }
void p496(double s, unsigned char t) { (void)(s - t); }
void p497(_BitInt(17) s) { g_uc = s; }
void p498(_BitInt(17) s) { unsigned char t = s; take_uc(t); }
void p499(_BitInt(17) s) { take_uc(s); }
unsigned char p500(_BitInt(17) s) { return s; }
void p501(_BitInt(17) s, int c) { g_uc = c ? s : g_uc; }
void p502(_BitInt(17) s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p503(_BitInt(17) s) { g_uc += s; }
void p504(_BitInt(17) s) { g_uc *= s; }
void p505(_BitInt(17) s) { g_uc -= s; }
void p506(_BitInt(17) s) { g_uc |= s; }
void p507(_BitInt(17) s) { g_uc <<= s; }
void p508(_BitInt(17) s) { g_uc /= s; }
void p509(_BitInt(17) s, unsigned char t) { (void)(s < t); }
void p510(_BitInt(17) s, unsigned char t) { (void)(s == t); }
void p511(_BitInt(17) s, unsigned char t) { (void)(s + t); }
void p512(_BitInt(17) s, unsigned char t) { (void)(s & t); }
void p513(_BitInt(17) s, unsigned char t) { (void)(s - t); }
void p514(_Bool s) { g_s = s; }
void p515(_Bool s) { short t = s; take_s(t); }
void p516(_Bool s) { take_s(s); }
short p517(_Bool s) { return s; }
void p518(_Bool s, int c) { g_s = c ? s : g_s; }
void p519(_Bool s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p520(_Bool s, short t) { (void)(s < t); }
void p521(_Bool s, short t) { (void)(s == t); }
void p522(_Bool s, short t) { (void)(s + t); }
void p523(_Bool s, short t) { (void)(s & t); }
void p524(_Bool s, short t) { (void)(s - t); }
void p525(char s) { g_s = s; }
void p526(char s) { short t = s; take_s(t); }
void p527(char s) { take_s(s); }
short p528(char s) { return s; }
void p529(char s, int c) { g_s = c ? s : g_s; }
void p530(char s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p531(char s) { g_s += s; }
void p532(char s) { g_s *= s; }
void p533(char s) { g_s -= s; }
void p534(char s) { g_s |= s; }
void p535(char s) { g_s <<= s; }
void p536(char s) { g_s /= s; }
void p537(char s, short t) { (void)(s < t); }
void p538(char s, short t) { (void)(s == t); }
void p539(char s, short t) { (void)(s + t); }
void p540(char s, short t) { (void)(s & t); }
void p541(char s, short t) { (void)(s - t); }
void p542(unsigned char s) { g_s = s; }
void p543(unsigned char s) { short t = s; take_s(t); }
void p544(unsigned char s) { take_s(s); }
short p545(unsigned char s) { return s; }
void p546(unsigned char s, int c) { g_s = c ? s : g_s; }
void p547(unsigned char s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p548(unsigned char s) { g_s += s; }
void p549(unsigned char s) { g_s *= s; }
void p550(unsigned char s) { g_s -= s; }
void p551(unsigned char s) { g_s |= s; }
void p552(unsigned char s) { g_s <<= s; }
void p553(unsigned char s) { g_s /= s; }
void p554(unsigned char s, short t) { (void)(s < t); }
void p555(unsigned char s, short t) { (void)(s == t); }
void p556(unsigned char s, short t) { (void)(s + t); }
void p557(unsigned char s, short t) { (void)(s & t); }
void p558(unsigned char s, short t) { (void)(s - t); }
void p559(short s) { g_s = s; }
void p560(short s) { short t = s; take_s(t); }
void p561(short s) { take_s(s); }
short p562(short s) { return s; }
void p563(short s, int c) { g_s = c ? s : g_s; }
void p564(short s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p565(short s) { g_s += s; }
void p566(short s) { g_s *= s; }
void p567(short s) { g_s -= s; }
void p568(short s) { g_s |= s; }
void p569(short s) { g_s <<= s; }
void p570(short s) { g_s /= s; }
void p571(short s, short t) { (void)(s < t); }
void p572(short s, short t) { (void)(s == t); }
void p573(short s, short t) { (void)(s + t); }
void p574(short s, short t) { (void)(s & t); }
void p575(short s, short t) { (void)(s - t); }
void p576(int s) { g_s = s; }
void p577(int s) { short t = s; take_s(t); }
void p578(int s) { take_s(s); }
short p579(int s) { return s; }
void p580(int s, int c) { g_s = c ? s : g_s; }
void p581(int s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p582(int s) { g_s += s; }
void p583(int s) { g_s *= s; }
void p584(int s) { g_s -= s; }
void p585(int s) { g_s |= s; }
void p586(int s) { g_s <<= s; }
void p587(int s) { g_s /= s; }
void p588(int s, short t) { (void)(s < t); }
void p589(int s, short t) { (void)(s == t); }
void p590(int s, short t) { (void)(s + t); }
void p591(int s, short t) { (void)(s & t); }
void p592(int s, short t) { (void)(s - t); }
void p593(unsigned s) { g_s = s; }
void p594(unsigned s) { short t = s; take_s(t); }
void p595(unsigned s) { take_s(s); }
short p596(unsigned s) { return s; }
void p597(unsigned s, int c) { g_s = c ? s : g_s; }
void p598(unsigned s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p599(unsigned s) { g_s += s; }
void p600(unsigned s) { g_s *= s; }
void p601(unsigned s) { g_s -= s; }
void p602(unsigned s) { g_s |= s; }
void p603(unsigned s) { g_s <<= s; }
void p604(unsigned s) { g_s /= s; }
void p605(unsigned s, short t) { (void)(s < t); }
void p606(unsigned s, short t) { (void)(s == t); }
void p607(unsigned s, short t) { (void)(s + t); }
void p608(unsigned s, short t) { (void)(s & t); }
void p609(unsigned s, short t) { (void)(s - t); }
void p610(long s) { g_s = s; }
void p611(long s) { short t = s; take_s(t); }
void p612(long s) { take_s(s); }
short p613(long s) { return s; }
void p614(long s, int c) { g_s = c ? s : g_s; }
void p615(long s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p616(long s) { g_s += s; }
void p617(long s) { g_s *= s; }
void p618(long s) { g_s -= s; }
void p619(long s) { g_s |= s; }
void p620(long s) { g_s <<= s; }
void p621(long s) { g_s /= s; }
void p622(long s, short t) { (void)(s < t); }
void p623(long s, short t) { (void)(s == t); }
void p624(long s, short t) { (void)(s + t); }
void p625(long s, short t) { (void)(s & t); }
void p626(long s, short t) { (void)(s - t); }
void p627(unsigned long s) { g_s = s; }
void p628(unsigned long s) { short t = s; take_s(t); }
void p629(unsigned long s) { take_s(s); }
short p630(unsigned long s) { return s; }
void p631(unsigned long s, int c) { g_s = c ? s : g_s; }
void p632(unsigned long s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p633(unsigned long s) { g_s += s; }
void p634(unsigned long s) { g_s *= s; }
void p635(unsigned long s) { g_s -= s; }
void p636(unsigned long s) { g_s |= s; }
void p637(unsigned long s) { g_s <<= s; }
void p638(unsigned long s) { g_s /= s; }
void p639(unsigned long s, short t) { (void)(s < t); }
void p640(unsigned long s, short t) { (void)(s == t); }
void p641(unsigned long s, short t) { (void)(s + t); }
void p642(unsigned long s, short t) { (void)(s & t); }
void p643(unsigned long s, short t) { (void)(s - t); }
void p644(enum E s) { g_s = s; }
void p645(enum E s) { short t = s; take_s(t); }
void p646(enum E s) { take_s(s); }
short p647(enum E s) { return s; }
void p648(enum E s, int c) { g_s = c ? s : g_s; }
void p649(enum E s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p650(enum E s) { g_s += s; }
void p651(enum E s) { g_s *= s; }
void p652(enum E s) { g_s -= s; }
void p653(enum E s) { g_s |= s; }
void p654(enum E s) { g_s <<= s; }
void p655(enum E s) { g_s /= s; }
void p656(enum E s, short t) { (void)(s < t); }
void p657(enum E s, short t) { (void)(s == t); }
void p658(enum E s, short t) { (void)(s + t); }
void p659(enum E s, short t) { (void)(s & t); }
void p660(enum E s, short t) { (void)(s - t); }
void p661(float s) { g_s = s; }
void p662(float s) { short t = s; take_s(t); }
void p663(float s) { take_s(s); }
short p664(float s) { return s; }
void p665(float s, int c) { g_s = c ? s : g_s; }
void p666(float s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p667(float s) { g_s += s; }
void p668(float s) { g_s *= s; }
void p669(float s) { g_s -= s; }
void p670(float s) { g_s /= s; }
void p671(float s, short t) { (void)(s < t); }
void p672(float s, short t) { (void)(s == t); }
void p673(float s, short t) { (void)(s + t); }
void p674(float s, short t) { (void)(s - t); }
void p675(double s) { g_s = s; }
void p676(double s) { short t = s; take_s(t); }
void p677(double s) { take_s(s); }
short p678(double s) { return s; }
void p679(double s, int c) { g_s = c ? s : g_s; }
void p680(double s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p681(double s) { g_s += s; }
void p682(double s) { g_s *= s; }
void p683(double s) { g_s -= s; }
void p684(double s) { g_s /= s; }
void p685(double s, short t) { (void)(s < t); }
void p686(double s, short t) { (void)(s == t); }
void p687(double s, short t) { (void)(s + t); }
void p688(double s, short t) { (void)(s - t); }
void p689(_BitInt(17) s) { g_s = s; }
void p690(_BitInt(17) s) { short t = s; take_s(t); }
void p691(_BitInt(17) s) { take_s(s); }
short p692(_BitInt(17) s) { return s; }
void p693(_BitInt(17) s, int c) { g_s = c ? s : g_s; }
void p694(_BitInt(17) s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p695(_BitInt(17) s) { g_s += s; }
void p696(_BitInt(17) s) { g_s *= s; }
void p697(_BitInt(17) s) { g_s -= s; }
void p698(_BitInt(17) s) { g_s |= s; }
void p699(_BitInt(17) s) { g_s <<= s; }
void p700(_BitInt(17) s) { g_s /= s; }
void p701(_BitInt(17) s, short t) { (void)(s < t); }
void p702(_BitInt(17) s, short t) { (void)(s == t); }
void p703(_BitInt(17) s, short t) { (void)(s + t); }
void p704(_BitInt(17) s, short t) { (void)(s & t); }
void p705(_BitInt(17) s, short t) { (void)(s - t); }
void p706(_Bool s) { g_i = s; }
void p707(_Bool s) { int t = s; take_i(t); }
void p708(_Bool s) { take_i(s); }
int p709(_Bool s) { return s; }
void p710(_Bool s, int c) { g_i = c ? s : g_i; }
void p711(_Bool s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p712(_Bool s, int t) { (void)(s < t); }
void p713(_Bool s, int t) { (void)(s == t); }
void p714(_Bool s, int t) { (void)(s + t); }
void p715(_Bool s, int t) { (void)(s & t); }
void p716(_Bool s, int t) { (void)(s - t); }
void p717(char s) { g_i = s; }
void p718(char s) { int t = s; take_i(t); }
void p719(char s) { take_i(s); }
int p720(char s) { return s; }
void p721(char s, int c) { g_i = c ? s : g_i; }
void p722(char s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p723(char s) { g_i += s; }
void p724(char s) { g_i *= s; }
void p725(char s) { g_i -= s; }
void p726(char s) { g_i |= s; }
void p727(char s) { g_i <<= s; }
void p728(char s) { g_i /= s; }
void p729(char s, int t) { (void)(s < t); }
void p730(char s, int t) { (void)(s == t); }
void p731(char s, int t) { (void)(s + t); }
void p732(char s, int t) { (void)(s & t); }
void p733(char s, int t) { (void)(s - t); }
void p734(unsigned char s) { g_i = s; }
void p735(unsigned char s) { int t = s; take_i(t); }
void p736(unsigned char s) { take_i(s); }
int p737(unsigned char s) { return s; }
void p738(unsigned char s, int c) { g_i = c ? s : g_i; }
void p739(unsigned char s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p740(unsigned char s) { g_i += s; }
void p741(unsigned char s) { g_i *= s; }
void p742(unsigned char s) { g_i -= s; }
void p743(unsigned char s) { g_i |= s; }
void p744(unsigned char s) { g_i <<= s; }
void p745(unsigned char s) { g_i /= s; }
void p746(unsigned char s, int t) { (void)(s < t); }
void p747(unsigned char s, int t) { (void)(s == t); }
void p748(unsigned char s, int t) { (void)(s + t); }
void p749(unsigned char s, int t) { (void)(s & t); }
void p750(unsigned char s, int t) { (void)(s - t); }
void p751(short s) { g_i = s; }
void p752(short s) { int t = s; take_i(t); }
void p753(short s) { take_i(s); }
int p754(short s) { return s; }
void p755(short s, int c) { g_i = c ? s : g_i; }
void p756(short s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p757(short s) { g_i += s; }
void p758(short s) { g_i *= s; }
void p759(short s) { g_i -= s; }
void p760(short s) { g_i |= s; }
void p761(short s) { g_i <<= s; }
void p762(short s) { g_i /= s; }
void p763(short s, int t) { (void)(s < t); }
void p764(short s, int t) { (void)(s == t); }
void p765(short s, int t) { (void)(s + t); }
void p766(short s, int t) { (void)(s & t); }
void p767(short s, int t) { (void)(s - t); }
void p768(int s) { g_i = s; }
void p769(int s) { int t = s; take_i(t); }
void p770(int s) { take_i(s); }
int p771(int s) { return s; }
void p772(int s, int c) { g_i = c ? s : g_i; }
void p773(int s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p774(int s) { g_i += s; }
void p775(int s) { g_i *= s; }
void p776(int s) { g_i -= s; }
void p777(int s) { g_i |= s; }
void p778(int s) { g_i <<= s; }
void p779(int s) { g_i /= s; }
void p780(int s, int t) { (void)(s < t); }
void p781(int s, int t) { (void)(s == t); }
void p782(int s, int t) { (void)(s + t); }
void p783(int s, int t) { (void)(s & t); }
void p784(int s, int t) { (void)(s - t); }
void p785(unsigned s) { g_i = s; }
void p786(unsigned s) { int t = s; take_i(t); }
void p787(unsigned s) { take_i(s); }
int p788(unsigned s) { return s; }
void p789(unsigned s, int c) { g_i = c ? s : g_i; }
void p790(unsigned s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p791(unsigned s) { g_i += s; }
void p792(unsigned s) { g_i *= s; }
void p793(unsigned s) { g_i -= s; }
void p794(unsigned s) { g_i |= s; }
void p795(unsigned s) { g_i <<= s; }
void p796(unsigned s) { g_i /= s; }
void p797(unsigned s, int t) { (void)(s < t); }
void p798(unsigned s, int t) { (void)(s == t); }
void p799(unsigned s, int t) { (void)(s + t); }
void p800(unsigned s, int t) { (void)(s & t); }
void p801(unsigned s, int t) { (void)(s - t); }
void p802(long s) { g_i = s; }
void p803(long s) { int t = s; take_i(t); }
void p804(long s) { take_i(s); }
int p805(long s) { return s; }
void p806(long s, int c) { g_i = c ? s : g_i; }
void p807(long s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p808(long s) { g_i += s; }
void p809(long s) { g_i *= s; }
void p810(long s) { g_i -= s; }
void p811(long s) { g_i |= s; }
void p812(long s) { g_i <<= s; }
void p813(long s) { g_i /= s; }
void p814(long s, int t) { (void)(s < t); }
void p815(long s, int t) { (void)(s == t); }
void p816(long s, int t) { (void)(s + t); }
void p817(long s, int t) { (void)(s & t); }
void p818(long s, int t) { (void)(s - t); }
void p819(unsigned long s) { g_i = s; }
void p820(unsigned long s) { int t = s; take_i(t); }
void p821(unsigned long s) { take_i(s); }
int p822(unsigned long s) { return s; }
void p823(unsigned long s, int c) { g_i = c ? s : g_i; }
void p824(unsigned long s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p825(unsigned long s) { g_i += s; }
void p826(unsigned long s) { g_i *= s; }
void p827(unsigned long s) { g_i -= s; }
void p828(unsigned long s) { g_i |= s; }
void p829(unsigned long s) { g_i <<= s; }
void p830(unsigned long s) { g_i /= s; }
void p831(unsigned long s, int t) { (void)(s < t); }
void p832(unsigned long s, int t) { (void)(s == t); }
void p833(unsigned long s, int t) { (void)(s + t); }
void p834(unsigned long s, int t) { (void)(s & t); }
void p835(unsigned long s, int t) { (void)(s - t); }
void p836(enum E s) { g_i = s; }
void p837(enum E s) { int t = s; take_i(t); }
void p838(enum E s) { take_i(s); }
int p839(enum E s) { return s; }
void p840(enum E s, int c) { g_i = c ? s : g_i; }
void p841(enum E s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p842(enum E s) { g_i += s; }
void p843(enum E s) { g_i *= s; }
void p844(enum E s) { g_i -= s; }
void p845(enum E s) { g_i |= s; }
void p846(enum E s) { g_i <<= s; }
void p847(enum E s) { g_i /= s; }
void p848(enum E s, int t) { (void)(s < t); }
void p849(enum E s, int t) { (void)(s == t); }
void p850(enum E s, int t) { (void)(s + t); }
void p851(enum E s, int t) { (void)(s & t); }
void p852(enum E s, int t) { (void)(s - t); }
void p853(float s) { g_i = s; }
void p854(float s) { int t = s; take_i(t); }
void p855(float s) { take_i(s); }
int p856(float s) { return s; }
void p857(float s, int c) { g_i = c ? s : g_i; }
void p858(float s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p859(float s) { g_i += s; }
void p860(float s) { g_i *= s; }
void p861(float s) { g_i -= s; }
void p862(float s) { g_i /= s; }
void p863(float s, int t) { (void)(s < t); }
void p864(float s, int t) { (void)(s == t); }
void p865(float s, int t) { (void)(s + t); }
void p866(float s, int t) { (void)(s - t); }
void p867(double s) { g_i = s; }
void p868(double s) { int t = s; take_i(t); }
void p869(double s) { take_i(s); }
int p870(double s) { return s; }
void p871(double s, int c) { g_i = c ? s : g_i; }
void p872(double s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p873(double s) { g_i += s; }
void p874(double s) { g_i *= s; }
void p875(double s) { g_i -= s; }
void p876(double s) { g_i /= s; }
void p877(double s, int t) { (void)(s < t); }
void p878(double s, int t) { (void)(s == t); }
void p879(double s, int t) { (void)(s + t); }
void p880(double s, int t) { (void)(s - t); }
void p881(_BitInt(17) s) { g_i = s; }
void p882(_BitInt(17) s) { int t = s; take_i(t); }
void p883(_BitInt(17) s) { take_i(s); }
int p884(_BitInt(17) s) { return s; }
void p885(_BitInt(17) s, int c) { g_i = c ? s : g_i; }
void p886(_BitInt(17) s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p887(_BitInt(17) s) { g_i += s; }
void p888(_BitInt(17) s) { g_i *= s; }
void p889(_BitInt(17) s) { g_i -= s; }
void p890(_BitInt(17) s) { g_i |= s; }
void p891(_BitInt(17) s) { g_i <<= s; }
void p892(_BitInt(17) s) { g_i /= s; }
void p893(_BitInt(17) s, int t) { (void)(s < t); }
void p894(_BitInt(17) s, int t) { (void)(s == t); }
void p895(_BitInt(17) s, int t) { (void)(s + t); }
void p896(_BitInt(17) s, int t) { (void)(s & t); }
void p897(_BitInt(17) s, int t) { (void)(s - t); }
void p898(_Bool s) { g_u = s; }
void p899(_Bool s) { unsigned t = s; take_u(t); }
void p900(_Bool s) { take_u(s); }
unsigned p901(_Bool s) { return s; }
void p902(_Bool s, int c) { g_u = c ? s : g_u; }
void p903(_Bool s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p904(_Bool s, unsigned t) { (void)(s < t); }
void p905(_Bool s, unsigned t) { (void)(s == t); }
void p906(_Bool s, unsigned t) { (void)(s + t); }
void p907(_Bool s, unsigned t) { (void)(s & t); }
void p908(_Bool s, unsigned t) { (void)(s - t); }
void p909(char s) { g_u = s; }
void p910(char s) { unsigned t = s; take_u(t); }
void p911(char s) { take_u(s); }
unsigned p912(char s) { return s; }
void p913(char s, int c) { g_u = c ? s : g_u; }
void p914(char s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p915(char s) { g_u += s; }
void p916(char s) { g_u *= s; }
void p917(char s) { g_u -= s; }
void p918(char s) { g_u |= s; }
void p919(char s) { g_u <<= s; }
void p920(char s) { g_u /= s; }
void p921(char s, unsigned t) { (void)(s < t); }
void p922(char s, unsigned t) { (void)(s == t); }
void p923(char s, unsigned t) { (void)(s + t); }
void p924(char s, unsigned t) { (void)(s & t); }
void p925(char s, unsigned t) { (void)(s - t); }
void p926(unsigned char s) { g_u = s; }
void p927(unsigned char s) { unsigned t = s; take_u(t); }
void p928(unsigned char s) { take_u(s); }
unsigned p929(unsigned char s) { return s; }
void p930(unsigned char s, int c) { g_u = c ? s : g_u; }
void p931(unsigned char s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p932(unsigned char s) { g_u += s; }
void p933(unsigned char s) { g_u *= s; }
void p934(unsigned char s) { g_u -= s; }
void p935(unsigned char s) { g_u |= s; }
void p936(unsigned char s) { g_u <<= s; }
void p937(unsigned char s) { g_u /= s; }
void p938(unsigned char s, unsigned t) { (void)(s < t); }
void p939(unsigned char s, unsigned t) { (void)(s == t); }
void p940(unsigned char s, unsigned t) { (void)(s + t); }
void p941(unsigned char s, unsigned t) { (void)(s & t); }
void p942(unsigned char s, unsigned t) { (void)(s - t); }
void p943(short s) { g_u = s; }
void p944(short s) { unsigned t = s; take_u(t); }
void p945(short s) { take_u(s); }
unsigned p946(short s) { return s; }
void p947(short s, int c) { g_u = c ? s : g_u; }
void p948(short s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p949(short s) { g_u += s; }
void p950(short s) { g_u *= s; }
void p951(short s) { g_u -= s; }
void p952(short s) { g_u |= s; }
void p953(short s) { g_u <<= s; }
void p954(short s) { g_u /= s; }
void p955(short s, unsigned t) { (void)(s < t); }
void p956(short s, unsigned t) { (void)(s == t); }
void p957(short s, unsigned t) { (void)(s + t); }
void p958(short s, unsigned t) { (void)(s & t); }
void p959(short s, unsigned t) { (void)(s - t); }
void p960(int s) { g_u = s; }
void p961(int s) { unsigned t = s; take_u(t); }
void p962(int s) { take_u(s); }
unsigned p963(int s) { return s; }
void p964(int s, int c) { g_u = c ? s : g_u; }
void p965(int s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p966(int s) { g_u += s; }
void p967(int s) { g_u *= s; }
void p968(int s) { g_u -= s; }
void p969(int s) { g_u |= s; }
void p970(int s) { g_u <<= s; }
void p971(int s) { g_u /= s; }
void p972(int s, unsigned t) { (void)(s < t); }
void p973(int s, unsigned t) { (void)(s == t); }
void p974(int s, unsigned t) { (void)(s + t); }
void p975(int s, unsigned t) { (void)(s & t); }
void p976(int s, unsigned t) { (void)(s - t); }
void p977(unsigned s) { g_u = s; }
void p978(unsigned s) { unsigned t = s; take_u(t); }
void p979(unsigned s) { take_u(s); }
unsigned p980(unsigned s) { return s; }
void p981(unsigned s, int c) { g_u = c ? s : g_u; }
void p982(unsigned s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p983(unsigned s) { g_u += s; }
void p984(unsigned s) { g_u *= s; }
void p985(unsigned s) { g_u -= s; }
void p986(unsigned s) { g_u |= s; }
void p987(unsigned s) { g_u <<= s; }
void p988(unsigned s) { g_u /= s; }
void p989(unsigned s, unsigned t) { (void)(s < t); }
void p990(unsigned s, unsigned t) { (void)(s == t); }
void p991(unsigned s, unsigned t) { (void)(s + t); }
void p992(unsigned s, unsigned t) { (void)(s & t); }
void p993(unsigned s, unsigned t) { (void)(s - t); }
void p994(long s) { g_u = s; }
void p995(long s) { unsigned t = s; take_u(t); }
void p996(long s) { take_u(s); }
unsigned p997(long s) { return s; }
void p998(long s, int c) { g_u = c ? s : g_u; }
void p999(long s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p1000(long s) { g_u += s; }
void p1001(long s) { g_u *= s; }
void p1002(long s) { g_u -= s; }
void p1003(long s) { g_u |= s; }
void p1004(long s) { g_u <<= s; }
void p1005(long s) { g_u /= s; }
void p1006(long s, unsigned t) { (void)(s < t); }
void p1007(long s, unsigned t) { (void)(s == t); }
void p1008(long s, unsigned t) { (void)(s + t); }
void p1009(long s, unsigned t) { (void)(s & t); }
void p1010(long s, unsigned t) { (void)(s - t); }
void p1011(unsigned long s) { g_u = s; }
void p1012(unsigned long s) { unsigned t = s; take_u(t); }
void p1013(unsigned long s) { take_u(s); }
unsigned p1014(unsigned long s) { return s; }
void p1015(unsigned long s, int c) { g_u = c ? s : g_u; }
void p1016(unsigned long s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p1017(unsigned long s) { g_u += s; }
void p1018(unsigned long s) { g_u *= s; }
void p1019(unsigned long s) { g_u -= s; }
void p1020(unsigned long s) { g_u |= s; }
void p1021(unsigned long s) { g_u <<= s; }
void p1022(unsigned long s) { g_u /= s; }
void p1023(unsigned long s, unsigned t) { (void)(s < t); }
void p1024(unsigned long s, unsigned t) { (void)(s == t); }
void p1025(unsigned long s, unsigned t) { (void)(s + t); }
void p1026(unsigned long s, unsigned t) { (void)(s & t); }
void p1027(unsigned long s, unsigned t) { (void)(s - t); }
void p1028(enum E s) { g_u = s; }
void p1029(enum E s) { unsigned t = s; take_u(t); }
void p1030(enum E s) { take_u(s); }
unsigned p1031(enum E s) { return s; }
void p1032(enum E s, int c) { g_u = c ? s : g_u; }
void p1033(enum E s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p1034(enum E s) { g_u += s; }
void p1035(enum E s) { g_u *= s; }
void p1036(enum E s) { g_u -= s; }
void p1037(enum E s) { g_u |= s; }
void p1038(enum E s) { g_u <<= s; }
void p1039(enum E s) { g_u /= s; }
void p1040(enum E s, unsigned t) { (void)(s < t); }
void p1041(enum E s, unsigned t) { (void)(s == t); }
void p1042(enum E s, unsigned t) { (void)(s + t); }
void p1043(enum E s, unsigned t) { (void)(s & t); }
void p1044(enum E s, unsigned t) { (void)(s - t); }
void p1045(float s) { g_u = s; }
void p1046(float s) { unsigned t = s; take_u(t); }
void p1047(float s) { take_u(s); }
unsigned p1048(float s) { return s; }
void p1049(float s, int c) { g_u = c ? s : g_u; }
void p1050(float s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p1051(float s) { g_u += s; }
void p1052(float s) { g_u *= s; }
void p1053(float s) { g_u -= s; }
void p1054(float s) { g_u /= s; }
void p1055(float s, unsigned t) { (void)(s < t); }
void p1056(float s, unsigned t) { (void)(s == t); }
void p1057(float s, unsigned t) { (void)(s + t); }
void p1058(float s, unsigned t) { (void)(s - t); }
void p1059(double s) { g_u = s; }
void p1060(double s) { unsigned t = s; take_u(t); }
void p1061(double s) { take_u(s); }
unsigned p1062(double s) { return s; }
void p1063(double s, int c) { g_u = c ? s : g_u; }
void p1064(double s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p1065(double s) { g_u += s; }
void p1066(double s) { g_u *= s; }
void p1067(double s) { g_u -= s; }
void p1068(double s) { g_u /= s; }
void p1069(double s, unsigned t) { (void)(s < t); }
void p1070(double s, unsigned t) { (void)(s == t); }
void p1071(double s, unsigned t) { (void)(s + t); }
void p1072(double s, unsigned t) { (void)(s - t); }
void p1073(_BitInt(17) s) { g_u = s; }
void p1074(_BitInt(17) s) { unsigned t = s; take_u(t); }
void p1075(_BitInt(17) s) { take_u(s); }
unsigned p1076(_BitInt(17) s) { return s; }
void p1077(_BitInt(17) s, int c) { g_u = c ? s : g_u; }
void p1078(_BitInt(17) s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p1079(_BitInt(17) s) { g_u += s; }
void p1080(_BitInt(17) s) { g_u *= s; }
void p1081(_BitInt(17) s) { g_u -= s; }
void p1082(_BitInt(17) s) { g_u |= s; }
void p1083(_BitInt(17) s) { g_u <<= s; }
void p1084(_BitInt(17) s) { g_u /= s; }
void p1085(_BitInt(17) s, unsigned t) { (void)(s < t); }
void p1086(_BitInt(17) s, unsigned t) { (void)(s == t); }
void p1087(_BitInt(17) s, unsigned t) { (void)(s + t); }
void p1088(_BitInt(17) s, unsigned t) { (void)(s & t); }
void p1089(_BitInt(17) s, unsigned t) { (void)(s - t); }
void p1090(_Bool s) { g_l = s; }
void p1091(_Bool s) { long t = s; take_l(t); }
void p1092(_Bool s) { take_l(s); }
long p1093(_Bool s) { return s; }
void p1094(_Bool s, int c) { g_l = c ? s : g_l; }
void p1095(_Bool s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1096(_Bool s, long t) { (void)(s < t); }
void p1097(_Bool s, long t) { (void)(s == t); }
void p1098(_Bool s, long t) { (void)(s + t); }
void p1099(_Bool s, long t) { (void)(s & t); }
void p1100(_Bool s, long t) { (void)(s - t); }
void p1101(char s) { g_l = s; }
void p1102(char s) { long t = s; take_l(t); }
void p1103(char s) { take_l(s); }
long p1104(char s) { return s; }
void p1105(char s, int c) { g_l = c ? s : g_l; }
void p1106(char s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1107(char s) { g_l += s; }
void p1108(char s) { g_l *= s; }
void p1109(char s) { g_l -= s; }
void p1110(char s) { g_l |= s; }
void p1111(char s) { g_l <<= s; }
void p1112(char s) { g_l /= s; }
void p1113(char s, long t) { (void)(s < t); }
void p1114(char s, long t) { (void)(s == t); }
void p1115(char s, long t) { (void)(s + t); }
void p1116(char s, long t) { (void)(s & t); }
void p1117(char s, long t) { (void)(s - t); }
void p1118(unsigned char s) { g_l = s; }
void p1119(unsigned char s) { long t = s; take_l(t); }
void p1120(unsigned char s) { take_l(s); }
long p1121(unsigned char s) { return s; }
void p1122(unsigned char s, int c) { g_l = c ? s : g_l; }
void p1123(unsigned char s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1124(unsigned char s) { g_l += s; }
void p1125(unsigned char s) { g_l *= s; }
void p1126(unsigned char s) { g_l -= s; }
void p1127(unsigned char s) { g_l |= s; }
void p1128(unsigned char s) { g_l <<= s; }
void p1129(unsigned char s) { g_l /= s; }
void p1130(unsigned char s, long t) { (void)(s < t); }
void p1131(unsigned char s, long t) { (void)(s == t); }
void p1132(unsigned char s, long t) { (void)(s + t); }
void p1133(unsigned char s, long t) { (void)(s & t); }
void p1134(unsigned char s, long t) { (void)(s - t); }
void p1135(short s) { g_l = s; }
void p1136(short s) { long t = s; take_l(t); }
void p1137(short s) { take_l(s); }
long p1138(short s) { return s; }
void p1139(short s, int c) { g_l = c ? s : g_l; }
void p1140(short s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1141(short s) { g_l += s; }
void p1142(short s) { g_l *= s; }
void p1143(short s) { g_l -= s; }
void p1144(short s) { g_l |= s; }
void p1145(short s) { g_l <<= s; }
void p1146(short s) { g_l /= s; }
void p1147(short s, long t) { (void)(s < t); }
void p1148(short s, long t) { (void)(s == t); }
void p1149(short s, long t) { (void)(s + t); }
void p1150(short s, long t) { (void)(s & t); }
void p1151(short s, long t) { (void)(s - t); }
void p1152(int s) { g_l = s; }
void p1153(int s) { long t = s; take_l(t); }
void p1154(int s) { take_l(s); }
long p1155(int s) { return s; }
void p1156(int s, int c) { g_l = c ? s : g_l; }
void p1157(int s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1158(int s) { g_l += s; }
void p1159(int s) { g_l *= s; }
void p1160(int s) { g_l -= s; }
void p1161(int s) { g_l |= s; }
void p1162(int s) { g_l <<= s; }
void p1163(int s) { g_l /= s; }
void p1164(int s, long t) { (void)(s < t); }
void p1165(int s, long t) { (void)(s == t); }
void p1166(int s, long t) { (void)(s + t); }
void p1167(int s, long t) { (void)(s & t); }
void p1168(int s, long t) { (void)(s - t); }
void p1169(unsigned s) { g_l = s; }
void p1170(unsigned s) { long t = s; take_l(t); }
void p1171(unsigned s) { take_l(s); }
long p1172(unsigned s) { return s; }
void p1173(unsigned s, int c) { g_l = c ? s : g_l; }
void p1174(unsigned s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1175(unsigned s) { g_l += s; }
void p1176(unsigned s) { g_l *= s; }
void p1177(unsigned s) { g_l -= s; }
void p1178(unsigned s) { g_l |= s; }
void p1179(unsigned s) { g_l <<= s; }
void p1180(unsigned s) { g_l /= s; }
void p1181(unsigned s, long t) { (void)(s < t); }
void p1182(unsigned s, long t) { (void)(s == t); }
void p1183(unsigned s, long t) { (void)(s + t); }
void p1184(unsigned s, long t) { (void)(s & t); }
void p1185(unsigned s, long t) { (void)(s - t); }
void p1186(long s) { g_l = s; }
void p1187(long s) { long t = s; take_l(t); }
void p1188(long s) { take_l(s); }
long p1189(long s) { return s; }
void p1190(long s, int c) { g_l = c ? s : g_l; }
void p1191(long s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1192(long s) { g_l += s; }
void p1193(long s) { g_l *= s; }
void p1194(long s) { g_l -= s; }
void p1195(long s) { g_l |= s; }
void p1196(long s) { g_l <<= s; }
void p1197(long s) { g_l /= s; }
void p1198(long s, long t) { (void)(s < t); }
void p1199(long s, long t) { (void)(s == t); }
void p1200(long s, long t) { (void)(s + t); }
void p1201(long s, long t) { (void)(s & t); }
void p1202(long s, long t) { (void)(s - t); }
void p1203(unsigned long s) { g_l = s; }
void p1204(unsigned long s) { long t = s; take_l(t); }
void p1205(unsigned long s) { take_l(s); }
long p1206(unsigned long s) { return s; }
void p1207(unsigned long s, int c) { g_l = c ? s : g_l; }
void p1208(unsigned long s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1209(unsigned long s) { g_l += s; }
void p1210(unsigned long s) { g_l *= s; }
void p1211(unsigned long s) { g_l -= s; }
void p1212(unsigned long s) { g_l |= s; }
void p1213(unsigned long s) { g_l <<= s; }
void p1214(unsigned long s) { g_l /= s; }
void p1215(unsigned long s, long t) { (void)(s < t); }
void p1216(unsigned long s, long t) { (void)(s == t); }
void p1217(unsigned long s, long t) { (void)(s + t); }
void p1218(unsigned long s, long t) { (void)(s & t); }
void p1219(unsigned long s, long t) { (void)(s - t); }
void p1220(enum E s) { g_l = s; }
void p1221(enum E s) { long t = s; take_l(t); }
void p1222(enum E s) { take_l(s); }
long p1223(enum E s) { return s; }
void p1224(enum E s, int c) { g_l = c ? s : g_l; }
void p1225(enum E s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1226(enum E s) { g_l += s; }
void p1227(enum E s) { g_l *= s; }
void p1228(enum E s) { g_l -= s; }
void p1229(enum E s) { g_l |= s; }
void p1230(enum E s) { g_l <<= s; }
void p1231(enum E s) { g_l /= s; }
void p1232(enum E s, long t) { (void)(s < t); }
void p1233(enum E s, long t) { (void)(s == t); }
void p1234(enum E s, long t) { (void)(s + t); }
void p1235(enum E s, long t) { (void)(s & t); }
void p1236(enum E s, long t) { (void)(s - t); }
void p1237(float s) { g_l = s; }
void p1238(float s) { long t = s; take_l(t); }
void p1239(float s) { take_l(s); }
long p1240(float s) { return s; }
void p1241(float s, int c) { g_l = c ? s : g_l; }
void p1242(float s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1243(float s) { g_l += s; }
void p1244(float s) { g_l *= s; }
void p1245(float s) { g_l -= s; }
void p1246(float s) { g_l /= s; }
void p1247(float s, long t) { (void)(s < t); }
void p1248(float s, long t) { (void)(s == t); }
void p1249(float s, long t) { (void)(s + t); }
void p1250(float s, long t) { (void)(s - t); }
void p1251(double s) { g_l = s; }
void p1252(double s) { long t = s; take_l(t); }
void p1253(double s) { take_l(s); }
long p1254(double s) { return s; }
void p1255(double s, int c) { g_l = c ? s : g_l; }
void p1256(double s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1257(double s) { g_l += s; }
void p1258(double s) { g_l *= s; }
void p1259(double s) { g_l -= s; }
void p1260(double s) { g_l /= s; }
void p1261(double s, long t) { (void)(s < t); }
void p1262(double s, long t) { (void)(s == t); }
void p1263(double s, long t) { (void)(s + t); }
void p1264(double s, long t) { (void)(s - t); }
void p1265(_BitInt(17) s) { g_l = s; }
void p1266(_BitInt(17) s) { long t = s; take_l(t); }
void p1267(_BitInt(17) s) { take_l(s); }
long p1268(_BitInt(17) s) { return s; }
void p1269(_BitInt(17) s, int c) { g_l = c ? s : g_l; }
void p1270(_BitInt(17) s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1271(_BitInt(17) s) { g_l += s; }
void p1272(_BitInt(17) s) { g_l *= s; }
void p1273(_BitInt(17) s) { g_l -= s; }
void p1274(_BitInt(17) s) { g_l |= s; }
void p1275(_BitInt(17) s) { g_l <<= s; }
void p1276(_BitInt(17) s) { g_l /= s; }
void p1277(_BitInt(17) s, long t) { (void)(s < t); }
void p1278(_BitInt(17) s, long t) { (void)(s == t); }
void p1279(_BitInt(17) s, long t) { (void)(s + t); }
void p1280(_BitInt(17) s, long t) { (void)(s & t); }
void p1281(_BitInt(17) s, long t) { (void)(s - t); }
void p1282(_Bool s) { g_ul = s; }
void p1283(_Bool s) { unsigned long t = s; take_ul(t); }
void p1284(_Bool s) { take_ul(s); }
unsigned long p1285(_Bool s) { return s; }
void p1286(_Bool s, int c) { g_ul = c ? s : g_ul; }
void p1287(_Bool s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1288(_Bool s, unsigned long t) { (void)(s < t); }
void p1289(_Bool s, unsigned long t) { (void)(s == t); }
void p1290(_Bool s, unsigned long t) { (void)(s + t); }
void p1291(_Bool s, unsigned long t) { (void)(s & t); }
void p1292(_Bool s, unsigned long t) { (void)(s - t); }
void p1293(char s) { g_ul = s; }
void p1294(char s) { unsigned long t = s; take_ul(t); }
void p1295(char s) { take_ul(s); }
unsigned long p1296(char s) { return s; }
void p1297(char s, int c) { g_ul = c ? s : g_ul; }
void p1298(char s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1299(char s) { g_ul += s; }
void p1300(char s) { g_ul *= s; }
void p1301(char s) { g_ul -= s; }
void p1302(char s) { g_ul |= s; }
void p1303(char s) { g_ul <<= s; }
void p1304(char s) { g_ul /= s; }
void p1305(char s, unsigned long t) { (void)(s < t); }
void p1306(char s, unsigned long t) { (void)(s == t); }
void p1307(char s, unsigned long t) { (void)(s + t); }
void p1308(char s, unsigned long t) { (void)(s & t); }
void p1309(char s, unsigned long t) { (void)(s - t); }
void p1310(unsigned char s) { g_ul = s; }
void p1311(unsigned char s) { unsigned long t = s; take_ul(t); }
void p1312(unsigned char s) { take_ul(s); }
unsigned long p1313(unsigned char s) { return s; }
void p1314(unsigned char s, int c) { g_ul = c ? s : g_ul; }
void p1315(unsigned char s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1316(unsigned char s) { g_ul += s; }
void p1317(unsigned char s) { g_ul *= s; }
void p1318(unsigned char s) { g_ul -= s; }
void p1319(unsigned char s) { g_ul |= s; }
void p1320(unsigned char s) { g_ul <<= s; }
void p1321(unsigned char s) { g_ul /= s; }
void p1322(unsigned char s, unsigned long t) { (void)(s < t); }
void p1323(unsigned char s, unsigned long t) { (void)(s == t); }
void p1324(unsigned char s, unsigned long t) { (void)(s + t); }
void p1325(unsigned char s, unsigned long t) { (void)(s & t); }
void p1326(unsigned char s, unsigned long t) { (void)(s - t); }
void p1327(short s) { g_ul = s; }
void p1328(short s) { unsigned long t = s; take_ul(t); }
void p1329(short s) { take_ul(s); }
unsigned long p1330(short s) { return s; }
void p1331(short s, int c) { g_ul = c ? s : g_ul; }
void p1332(short s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1333(short s) { g_ul += s; }
void p1334(short s) { g_ul *= s; }
void p1335(short s) { g_ul -= s; }
void p1336(short s) { g_ul |= s; }
void p1337(short s) { g_ul <<= s; }
void p1338(short s) { g_ul /= s; }
void p1339(short s, unsigned long t) { (void)(s < t); }
void p1340(short s, unsigned long t) { (void)(s == t); }
void p1341(short s, unsigned long t) { (void)(s + t); }
void p1342(short s, unsigned long t) { (void)(s & t); }
void p1343(short s, unsigned long t) { (void)(s - t); }
void p1344(int s) { g_ul = s; }
void p1345(int s) { unsigned long t = s; take_ul(t); }
void p1346(int s) { take_ul(s); }
unsigned long p1347(int s) { return s; }
void p1348(int s, int c) { g_ul = c ? s : g_ul; }
void p1349(int s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1350(int s) { g_ul += s; }
void p1351(int s) { g_ul *= s; }
void p1352(int s) { g_ul -= s; }
void p1353(int s) { g_ul |= s; }
void p1354(int s) { g_ul <<= s; }
void p1355(int s) { g_ul /= s; }
void p1356(int s, unsigned long t) { (void)(s < t); }
void p1357(int s, unsigned long t) { (void)(s == t); }
void p1358(int s, unsigned long t) { (void)(s + t); }
void p1359(int s, unsigned long t) { (void)(s & t); }
void p1360(int s, unsigned long t) { (void)(s - t); }
void p1361(unsigned s) { g_ul = s; }
void p1362(unsigned s) { unsigned long t = s; take_ul(t); }
void p1363(unsigned s) { take_ul(s); }
unsigned long p1364(unsigned s) { return s; }
void p1365(unsigned s, int c) { g_ul = c ? s : g_ul; }
void p1366(unsigned s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1367(unsigned s) { g_ul += s; }
void p1368(unsigned s) { g_ul *= s; }
void p1369(unsigned s) { g_ul -= s; }
void p1370(unsigned s) { g_ul |= s; }
void p1371(unsigned s) { g_ul <<= s; }
void p1372(unsigned s) { g_ul /= s; }
void p1373(unsigned s, unsigned long t) { (void)(s < t); }
void p1374(unsigned s, unsigned long t) { (void)(s == t); }
void p1375(unsigned s, unsigned long t) { (void)(s + t); }
void p1376(unsigned s, unsigned long t) { (void)(s & t); }
void p1377(unsigned s, unsigned long t) { (void)(s - t); }
void p1378(long s) { g_ul = s; }
void p1379(long s) { unsigned long t = s; take_ul(t); }
void p1380(long s) { take_ul(s); }
unsigned long p1381(long s) { return s; }
void p1382(long s, int c) { g_ul = c ? s : g_ul; }
void p1383(long s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1384(long s) { g_ul += s; }
void p1385(long s) { g_ul *= s; }
void p1386(long s) { g_ul -= s; }
void p1387(long s) { g_ul |= s; }
void p1388(long s) { g_ul <<= s; }
void p1389(long s) { g_ul /= s; }
void p1390(long s, unsigned long t) { (void)(s < t); }
void p1391(long s, unsigned long t) { (void)(s == t); }
void p1392(long s, unsigned long t) { (void)(s + t); }
void p1393(long s, unsigned long t) { (void)(s & t); }
void p1394(long s, unsigned long t) { (void)(s - t); }
void p1395(unsigned long s) { g_ul = s; }
void p1396(unsigned long s) { unsigned long t = s; take_ul(t); }
void p1397(unsigned long s) { take_ul(s); }
unsigned long p1398(unsigned long s) { return s; }
void p1399(unsigned long s, int c) { g_ul = c ? s : g_ul; }
void p1400(unsigned long s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1401(unsigned long s) { g_ul += s; }
void p1402(unsigned long s) { g_ul *= s; }
void p1403(unsigned long s) { g_ul -= s; }
void p1404(unsigned long s) { g_ul |= s; }
void p1405(unsigned long s) { g_ul <<= s; }
void p1406(unsigned long s) { g_ul /= s; }
void p1407(unsigned long s, unsigned long t) { (void)(s < t); }
void p1408(unsigned long s, unsigned long t) { (void)(s == t); }
void p1409(unsigned long s, unsigned long t) { (void)(s + t); }
void p1410(unsigned long s, unsigned long t) { (void)(s & t); }
void p1411(unsigned long s, unsigned long t) { (void)(s - t); }
void p1412(enum E s) { g_ul = s; }
void p1413(enum E s) { unsigned long t = s; take_ul(t); }
void p1414(enum E s) { take_ul(s); }
unsigned long p1415(enum E s) { return s; }
void p1416(enum E s, int c) { g_ul = c ? s : g_ul; }
void p1417(enum E s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1418(enum E s) { g_ul += s; }
void p1419(enum E s) { g_ul *= s; }
void p1420(enum E s) { g_ul -= s; }
void p1421(enum E s) { g_ul |= s; }
void p1422(enum E s) { g_ul <<= s; }
void p1423(enum E s) { g_ul /= s; }
void p1424(enum E s, unsigned long t) { (void)(s < t); }
void p1425(enum E s, unsigned long t) { (void)(s == t); }
void p1426(enum E s, unsigned long t) { (void)(s + t); }
void p1427(enum E s, unsigned long t) { (void)(s & t); }
void p1428(enum E s, unsigned long t) { (void)(s - t); }
void p1429(float s) { g_ul = s; }
void p1430(float s) { unsigned long t = s; take_ul(t); }
void p1431(float s) { take_ul(s); }
unsigned long p1432(float s) { return s; }
void p1433(float s, int c) { g_ul = c ? s : g_ul; }
void p1434(float s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1435(float s) { g_ul += s; }
void p1436(float s) { g_ul *= s; }
void p1437(float s) { g_ul -= s; }
void p1438(float s) { g_ul /= s; }
void p1439(float s, unsigned long t) { (void)(s < t); }
void p1440(float s, unsigned long t) { (void)(s == t); }
void p1441(float s, unsigned long t) { (void)(s + t); }
void p1442(float s, unsigned long t) { (void)(s - t); }
void p1443(double s) { g_ul = s; }
void p1444(double s) { unsigned long t = s; take_ul(t); }
void p1445(double s) { take_ul(s); }
unsigned long p1446(double s) { return s; }
void p1447(double s, int c) { g_ul = c ? s : g_ul; }
void p1448(double s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1449(double s) { g_ul += s; }
void p1450(double s) { g_ul *= s; }
void p1451(double s) { g_ul -= s; }
void p1452(double s) { g_ul /= s; }
void p1453(double s, unsigned long t) { (void)(s < t); }
void p1454(double s, unsigned long t) { (void)(s == t); }
void p1455(double s, unsigned long t) { (void)(s + t); }
void p1456(double s, unsigned long t) { (void)(s - t); }
void p1457(_BitInt(17) s) { g_ul = s; }
void p1458(_BitInt(17) s) { unsigned long t = s; take_ul(t); }
void p1459(_BitInt(17) s) { take_ul(s); }
unsigned long p1460(_BitInt(17) s) { return s; }
void p1461(_BitInt(17) s, int c) { g_ul = c ? s : g_ul; }
void p1462(_BitInt(17) s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1463(_BitInt(17) s) { g_ul += s; }
void p1464(_BitInt(17) s) { g_ul *= s; }
void p1465(_BitInt(17) s) { g_ul -= s; }
void p1466(_BitInt(17) s) { g_ul |= s; }
void p1467(_BitInt(17) s) { g_ul <<= s; }
void p1468(_BitInt(17) s) { g_ul /= s; }
void p1469(_BitInt(17) s, unsigned long t) { (void)(s < t); }
void p1470(_BitInt(17) s, unsigned long t) { (void)(s == t); }
void p1471(_BitInt(17) s, unsigned long t) { (void)(s + t); }
void p1472(_BitInt(17) s, unsigned long t) { (void)(s & t); }
void p1473(_BitInt(17) s, unsigned long t) { (void)(s - t); }
void p1474(_Bool s) { g_e = s; }
void p1475(_Bool s) { enum E t = s; take_e(t); }
void p1476(_Bool s) { take_e(s); }
enum E p1477(_Bool s) { return s; }
void p1478(_Bool s, int c) { g_e = c ? s : g_e; }
void p1479(_Bool s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1480(_Bool s, enum E t) { (void)(s < t); }
void p1481(_Bool s, enum E t) { (void)(s == t); }
void p1482(_Bool s, enum E t) { (void)(s + t); }
void p1483(_Bool s, enum E t) { (void)(s & t); }
void p1484(_Bool s, enum E t) { (void)(s - t); }
void p1485(char s) { g_e = s; }
void p1486(char s) { enum E t = s; take_e(t); }
void p1487(char s) { take_e(s); }
enum E p1488(char s) { return s; }
void p1489(char s, int c) { g_e = c ? s : g_e; }
void p1490(char s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1491(char s) { g_e += s; }
void p1492(char s) { g_e *= s; }
void p1493(char s) { g_e -= s; }
void p1494(char s) { g_e |= s; }
void p1495(char s) { g_e <<= s; }
void p1496(char s) { g_e /= s; }
void p1497(char s, enum E t) { (void)(s < t); }
void p1498(char s, enum E t) { (void)(s == t); }
void p1499(char s, enum E t) { (void)(s + t); }
void p1500(char s, enum E t) { (void)(s & t); }
void p1501(char s, enum E t) { (void)(s - t); }
void p1502(unsigned char s) { g_e = s; }
void p1503(unsigned char s) { enum E t = s; take_e(t); }
void p1504(unsigned char s) { take_e(s); }
enum E p1505(unsigned char s) { return s; }
void p1506(unsigned char s, int c) { g_e = c ? s : g_e; }
void p1507(unsigned char s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1508(unsigned char s) { g_e += s; }
void p1509(unsigned char s) { g_e *= s; }
void p1510(unsigned char s) { g_e -= s; }
void p1511(unsigned char s) { g_e |= s; }
void p1512(unsigned char s) { g_e <<= s; }
void p1513(unsigned char s) { g_e /= s; }
void p1514(unsigned char s, enum E t) { (void)(s < t); }
void p1515(unsigned char s, enum E t) { (void)(s == t); }
void p1516(unsigned char s, enum E t) { (void)(s + t); }
void p1517(unsigned char s, enum E t) { (void)(s & t); }
void p1518(unsigned char s, enum E t) { (void)(s - t); }
void p1519(short s) { g_e = s; }
void p1520(short s) { enum E t = s; take_e(t); }
void p1521(short s) { take_e(s); }
enum E p1522(short s) { return s; }
void p1523(short s, int c) { g_e = c ? s : g_e; }
void p1524(short s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1525(short s) { g_e += s; }
void p1526(short s) { g_e *= s; }
void p1527(short s) { g_e -= s; }
void p1528(short s) { g_e |= s; }
void p1529(short s) { g_e <<= s; }
void p1530(short s) { g_e /= s; }
void p1531(short s, enum E t) { (void)(s < t); }
void p1532(short s, enum E t) { (void)(s == t); }
void p1533(short s, enum E t) { (void)(s + t); }
void p1534(short s, enum E t) { (void)(s & t); }
void p1535(short s, enum E t) { (void)(s - t); }
void p1536(int s) { g_e = s; }
void p1537(int s) { enum E t = s; take_e(t); }
void p1538(int s) { take_e(s); }
enum E p1539(int s) { return s; }
void p1540(int s, int c) { g_e = c ? s : g_e; }
void p1541(int s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1542(int s) { g_e += s; }
void p1543(int s) { g_e *= s; }
void p1544(int s) { g_e -= s; }
void p1545(int s) { g_e |= s; }
void p1546(int s) { g_e <<= s; }
void p1547(int s) { g_e /= s; }
void p1548(int s, enum E t) { (void)(s < t); }
void p1549(int s, enum E t) { (void)(s == t); }
void p1550(int s, enum E t) { (void)(s + t); }
void p1551(int s, enum E t) { (void)(s & t); }
void p1552(int s, enum E t) { (void)(s - t); }
void p1553(unsigned s) { g_e = s; }
void p1554(unsigned s) { enum E t = s; take_e(t); }
void p1555(unsigned s) { take_e(s); }
enum E p1556(unsigned s) { return s; }
void p1557(unsigned s, int c) { g_e = c ? s : g_e; }
void p1558(unsigned s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1559(unsigned s) { g_e += s; }
void p1560(unsigned s) { g_e *= s; }
void p1561(unsigned s) { g_e -= s; }
void p1562(unsigned s) { g_e |= s; }
void p1563(unsigned s) { g_e <<= s; }
void p1564(unsigned s) { g_e /= s; }
void p1565(unsigned s, enum E t) { (void)(s < t); }
void p1566(unsigned s, enum E t) { (void)(s == t); }
void p1567(unsigned s, enum E t) { (void)(s + t); }
void p1568(unsigned s, enum E t) { (void)(s & t); }
void p1569(unsigned s, enum E t) { (void)(s - t); }
void p1570(long s) { g_e = s; }
void p1571(long s) { enum E t = s; take_e(t); }
void p1572(long s) { take_e(s); }
enum E p1573(long s) { return s; }
void p1574(long s, int c) { g_e = c ? s : g_e; }
void p1575(long s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1576(long s) { g_e += s; }
void p1577(long s) { g_e *= s; }
void p1578(long s) { g_e -= s; }
void p1579(long s) { g_e |= s; }
void p1580(long s) { g_e <<= s; }
void p1581(long s) { g_e /= s; }
void p1582(long s, enum E t) { (void)(s < t); }
void p1583(long s, enum E t) { (void)(s == t); }
void p1584(long s, enum E t) { (void)(s + t); }
void p1585(long s, enum E t) { (void)(s & t); }
void p1586(long s, enum E t) { (void)(s - t); }
void p1587(unsigned long s) { g_e = s; }
void p1588(unsigned long s) { enum E t = s; take_e(t); }
void p1589(unsigned long s) { take_e(s); }
enum E p1590(unsigned long s) { return s; }
void p1591(unsigned long s, int c) { g_e = c ? s : g_e; }
void p1592(unsigned long s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1593(unsigned long s) { g_e += s; }
void p1594(unsigned long s) { g_e *= s; }
void p1595(unsigned long s) { g_e -= s; }
void p1596(unsigned long s) { g_e |= s; }
void p1597(unsigned long s) { g_e <<= s; }
void p1598(unsigned long s) { g_e /= s; }
void p1599(unsigned long s, enum E t) { (void)(s < t); }
void p1600(unsigned long s, enum E t) { (void)(s == t); }
void p1601(unsigned long s, enum E t) { (void)(s + t); }
void p1602(unsigned long s, enum E t) { (void)(s & t); }
void p1603(unsigned long s, enum E t) { (void)(s - t); }
void p1604(enum E s) { g_e = s; }
void p1605(enum E s) { enum E t = s; take_e(t); }
void p1606(enum E s) { take_e(s); }
enum E p1607(enum E s) { return s; }
void p1608(enum E s, int c) { g_e = c ? s : g_e; }
void p1609(enum E s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1610(enum E s) { g_e += s; }
void p1611(enum E s) { g_e *= s; }
void p1612(enum E s) { g_e -= s; }
void p1613(enum E s) { g_e |= s; }
void p1614(enum E s) { g_e <<= s; }
void p1615(enum E s) { g_e /= s; }
void p1616(enum E s, enum E t) { (void)(s < t); }
void p1617(enum E s, enum E t) { (void)(s == t); }
void p1618(enum E s, enum E t) { (void)(s + t); }
void p1619(enum E s, enum E t) { (void)(s & t); }
void p1620(enum E s, enum E t) { (void)(s - t); }
void p1621(float s) { g_e = s; }
void p1622(float s) { enum E t = s; take_e(t); }
void p1623(float s) { take_e(s); }
enum E p1624(float s) { return s; }
void p1625(float s, int c) { g_e = c ? s : g_e; }
void p1626(float s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1627(float s) { g_e += s; }
void p1628(float s) { g_e *= s; }
void p1629(float s) { g_e -= s; }
void p1630(float s) { g_e /= s; }
void p1631(float s, enum E t) { (void)(s < t); }
void p1632(float s, enum E t) { (void)(s == t); }
void p1633(float s, enum E t) { (void)(s + t); }
void p1634(float s, enum E t) { (void)(s - t); }
void p1635(double s) { g_e = s; }
void p1636(double s) { enum E t = s; take_e(t); }
void p1637(double s) { take_e(s); }
enum E p1638(double s) { return s; }
void p1639(double s, int c) { g_e = c ? s : g_e; }
void p1640(double s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1641(double s) { g_e += s; }
void p1642(double s) { g_e *= s; }
void p1643(double s) { g_e -= s; }
void p1644(double s) { g_e /= s; }
void p1645(double s, enum E t) { (void)(s < t); }
void p1646(double s, enum E t) { (void)(s == t); }
void p1647(double s, enum E t) { (void)(s + t); }
void p1648(double s, enum E t) { (void)(s - t); }
void p1649(_BitInt(17) s) { g_e = s; }
void p1650(_BitInt(17) s) { enum E t = s; take_e(t); }
void p1651(_BitInt(17) s) { take_e(s); }
enum E p1652(_BitInt(17) s) { return s; }
void p1653(_BitInt(17) s, int c) { g_e = c ? s : g_e; }
void p1654(_BitInt(17) s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1655(_BitInt(17) s) { g_e += s; }
void p1656(_BitInt(17) s) { g_e *= s; }
void p1657(_BitInt(17) s) { g_e -= s; }
void p1658(_BitInt(17) s) { g_e |= s; }
void p1659(_BitInt(17) s) { g_e <<= s; }
void p1660(_BitInt(17) s) { g_e /= s; }
void p1661(_BitInt(17) s, enum E t) { (void)(s < t); }
void p1662(_BitInt(17) s, enum E t) { (void)(s == t); }
void p1663(_BitInt(17) s, enum E t) { (void)(s + t); }
void p1664(_BitInt(17) s, enum E t) { (void)(s & t); }
void p1665(_BitInt(17) s, enum E t) { (void)(s - t); }
void p1666(_Bool s) { g_f = s; }
void p1667(_Bool s) { float t = s; take_f(t); }
void p1668(_Bool s) { take_f(s); }
float p1669(_Bool s) { return s; }
void p1670(_Bool s, int c) { g_f = c ? s : g_f; }
void p1671(_Bool s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1672(_Bool s, float t) { (void)(s < t); }
void p1673(_Bool s, float t) { (void)(s == t); }
void p1674(_Bool s, float t) { (void)(s + t); }
void p1675(_Bool s, float t) { (void)(s - t); }
void p1676(char s) { g_f = s; }
void p1677(char s) { float t = s; take_f(t); }
void p1678(char s) { take_f(s); }
float p1679(char s) { return s; }
void p1680(char s, int c) { g_f = c ? s : g_f; }
void p1681(char s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1682(char s) { g_f += s; }
void p1683(char s) { g_f *= s; }
void p1684(char s) { g_f -= s; }
void p1685(char s) { g_f /= s; }
void p1686(char s, float t) { (void)(s < t); }
void p1687(char s, float t) { (void)(s == t); }
void p1688(char s, float t) { (void)(s + t); }
void p1689(char s, float t) { (void)(s - t); }
void p1690(unsigned char s) { g_f = s; }
void p1691(unsigned char s) { float t = s; take_f(t); }
void p1692(unsigned char s) { take_f(s); }
float p1693(unsigned char s) { return s; }
void p1694(unsigned char s, int c) { g_f = c ? s : g_f; }
void p1695(unsigned char s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1696(unsigned char s) { g_f += s; }
void p1697(unsigned char s) { g_f *= s; }
void p1698(unsigned char s) { g_f -= s; }
void p1699(unsigned char s) { g_f /= s; }
void p1700(unsigned char s, float t) { (void)(s < t); }
void p1701(unsigned char s, float t) { (void)(s == t); }
void p1702(unsigned char s, float t) { (void)(s + t); }
void p1703(unsigned char s, float t) { (void)(s - t); }
void p1704(short s) { g_f = s; }
void p1705(short s) { float t = s; take_f(t); }
void p1706(short s) { take_f(s); }
float p1707(short s) { return s; }
void p1708(short s, int c) { g_f = c ? s : g_f; }
void p1709(short s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1710(short s) { g_f += s; }
void p1711(short s) { g_f *= s; }
void p1712(short s) { g_f -= s; }
void p1713(short s) { g_f /= s; }
void p1714(short s, float t) { (void)(s < t); }
void p1715(short s, float t) { (void)(s == t); }
void p1716(short s, float t) { (void)(s + t); }
void p1717(short s, float t) { (void)(s - t); }
void p1718(int s) { g_f = s; }
void p1719(int s) { float t = s; take_f(t); }
void p1720(int s) { take_f(s); }
float p1721(int s) { return s; }
void p1722(int s, int c) { g_f = c ? s : g_f; }
void p1723(int s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1724(int s) { g_f += s; }
void p1725(int s) { g_f *= s; }
void p1726(int s) { g_f -= s; }
void p1727(int s) { g_f /= s; }
void p1728(int s, float t) { (void)(s < t); }
void p1729(int s, float t) { (void)(s == t); }
void p1730(int s, float t) { (void)(s + t); }
void p1731(int s, float t) { (void)(s - t); }
void p1732(unsigned s) { g_f = s; }
void p1733(unsigned s) { float t = s; take_f(t); }
void p1734(unsigned s) { take_f(s); }
float p1735(unsigned s) { return s; }
void p1736(unsigned s, int c) { g_f = c ? s : g_f; }
void p1737(unsigned s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1738(unsigned s) { g_f += s; }
void p1739(unsigned s) { g_f *= s; }
void p1740(unsigned s) { g_f -= s; }
void p1741(unsigned s) { g_f /= s; }
void p1742(unsigned s, float t) { (void)(s < t); }
void p1743(unsigned s, float t) { (void)(s == t); }
void p1744(unsigned s, float t) { (void)(s + t); }
void p1745(unsigned s, float t) { (void)(s - t); }
void p1746(long s) { g_f = s; }
void p1747(long s) { float t = s; take_f(t); }
void p1748(long s) { take_f(s); }
float p1749(long s) { return s; }
void p1750(long s, int c) { g_f = c ? s : g_f; }
void p1751(long s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1752(long s) { g_f += s; }
void p1753(long s) { g_f *= s; }
void p1754(long s) { g_f -= s; }
void p1755(long s) { g_f /= s; }
void p1756(long s, float t) { (void)(s < t); }
void p1757(long s, float t) { (void)(s == t); }
void p1758(long s, float t) { (void)(s + t); }
void p1759(long s, float t) { (void)(s - t); }
void p1760(unsigned long s) { g_f = s; }
void p1761(unsigned long s) { float t = s; take_f(t); }
void p1762(unsigned long s) { take_f(s); }
float p1763(unsigned long s) { return s; }
void p1764(unsigned long s, int c) { g_f = c ? s : g_f; }
void p1765(unsigned long s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1766(unsigned long s) { g_f += s; }
void p1767(unsigned long s) { g_f *= s; }
void p1768(unsigned long s) { g_f -= s; }
void p1769(unsigned long s) { g_f /= s; }
void p1770(unsigned long s, float t) { (void)(s < t); }
void p1771(unsigned long s, float t) { (void)(s == t); }
void p1772(unsigned long s, float t) { (void)(s + t); }
void p1773(unsigned long s, float t) { (void)(s - t); }
void p1774(enum E s) { g_f = s; }
void p1775(enum E s) { float t = s; take_f(t); }
void p1776(enum E s) { take_f(s); }
float p1777(enum E s) { return s; }
void p1778(enum E s, int c) { g_f = c ? s : g_f; }
void p1779(enum E s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1780(enum E s) { g_f += s; }
void p1781(enum E s) { g_f *= s; }
void p1782(enum E s) { g_f -= s; }
void p1783(enum E s) { g_f /= s; }
void p1784(enum E s, float t) { (void)(s < t); }
void p1785(enum E s, float t) { (void)(s == t); }
void p1786(enum E s, float t) { (void)(s + t); }
void p1787(enum E s, float t) { (void)(s - t); }
void p1788(float s) { g_f = s; }
void p1789(float s) { float t = s; take_f(t); }
void p1790(float s) { take_f(s); }
float p1791(float s) { return s; }
void p1792(float s, int c) { g_f = c ? s : g_f; }
void p1793(float s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1794(float s) { g_f += s; }
void p1795(float s) { g_f *= s; }
void p1796(float s) { g_f -= s; }
void p1797(float s) { g_f /= s; }
void p1798(float s, float t) { (void)(s < t); }
void p1799(float s, float t) { (void)(s == t); }
void p1800(float s, float t) { (void)(s + t); }
void p1801(float s, float t) { (void)(s - t); }
void p1802(double s) { g_f = s; }
void p1803(double s) { float t = s; take_f(t); }
void p1804(double s) { take_f(s); }
float p1805(double s) { return s; }
void p1806(double s, int c) { g_f = c ? s : g_f; }
void p1807(double s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1808(double s) { g_f += s; }
void p1809(double s) { g_f *= s; }
void p1810(double s) { g_f -= s; }
void p1811(double s) { g_f /= s; }
void p1812(double s, float t) { (void)(s < t); }
void p1813(double s, float t) { (void)(s == t); }
void p1814(double s, float t) { (void)(s + t); }
void p1815(double s, float t) { (void)(s - t); }
void p1816(_BitInt(17) s) { g_f = s; }
void p1817(_BitInt(17) s) { float t = s; take_f(t); }
void p1818(_BitInt(17) s) { take_f(s); }
float p1819(_BitInt(17) s) { return s; }
void p1820(_BitInt(17) s, int c) { g_f = c ? s : g_f; }
void p1821(_BitInt(17) s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1822(_BitInt(17) s) { g_f += s; }
void p1823(_BitInt(17) s) { g_f *= s; }
void p1824(_BitInt(17) s) { g_f -= s; }
void p1825(_BitInt(17) s) { g_f /= s; }
void p1826(_BitInt(17) s, float t) { (void)(s < t); }
void p1827(_BitInt(17) s, float t) { (void)(s == t); }
void p1828(_BitInt(17) s, float t) { (void)(s + t); }
void p1829(_BitInt(17) s, float t) { (void)(s - t); }
void p1830(_Bool s) { g_d = s; }
void p1831(_Bool s) { double t = s; take_d(t); }
void p1832(_Bool s) { take_d(s); }
double p1833(_Bool s) { return s; }
void p1834(_Bool s, int c) { g_d = c ? s : g_d; }
void p1835(_Bool s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1836(_Bool s, double t) { (void)(s < t); }
void p1837(_Bool s, double t) { (void)(s == t); }
void p1838(_Bool s, double t) { (void)(s + t); }
void p1839(_Bool s, double t) { (void)(s - t); }
void p1840(char s) { g_d = s; }
void p1841(char s) { double t = s; take_d(t); }
void p1842(char s) { take_d(s); }
double p1843(char s) { return s; }
void p1844(char s, int c) { g_d = c ? s : g_d; }
void p1845(char s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1846(char s) { g_d += s; }
void p1847(char s) { g_d *= s; }
void p1848(char s) { g_d -= s; }
void p1849(char s) { g_d /= s; }
void p1850(char s, double t) { (void)(s < t); }
void p1851(char s, double t) { (void)(s == t); }
void p1852(char s, double t) { (void)(s + t); }
void p1853(char s, double t) { (void)(s - t); }
void p1854(unsigned char s) { g_d = s; }
void p1855(unsigned char s) { double t = s; take_d(t); }
void p1856(unsigned char s) { take_d(s); }
double p1857(unsigned char s) { return s; }
void p1858(unsigned char s, int c) { g_d = c ? s : g_d; }
void p1859(unsigned char s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1860(unsigned char s) { g_d += s; }
void p1861(unsigned char s) { g_d *= s; }
void p1862(unsigned char s) { g_d -= s; }
void p1863(unsigned char s) { g_d /= s; }
void p1864(unsigned char s, double t) { (void)(s < t); }
void p1865(unsigned char s, double t) { (void)(s == t); }
void p1866(unsigned char s, double t) { (void)(s + t); }
void p1867(unsigned char s, double t) { (void)(s - t); }
void p1868(short s) { g_d = s; }
void p1869(short s) { double t = s; take_d(t); }
void p1870(short s) { take_d(s); }
double p1871(short s) { return s; }
void p1872(short s, int c) { g_d = c ? s : g_d; }
void p1873(short s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1874(short s) { g_d += s; }
void p1875(short s) { g_d *= s; }
void p1876(short s) { g_d -= s; }
void p1877(short s) { g_d /= s; }
void p1878(short s, double t) { (void)(s < t); }
void p1879(short s, double t) { (void)(s == t); }
void p1880(short s, double t) { (void)(s + t); }
void p1881(short s, double t) { (void)(s - t); }
void p1882(int s) { g_d = s; }
void p1883(int s) { double t = s; take_d(t); }
void p1884(int s) { take_d(s); }
double p1885(int s) { return s; }
void p1886(int s, int c) { g_d = c ? s : g_d; }
void p1887(int s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1888(int s) { g_d += s; }
void p1889(int s) { g_d *= s; }
void p1890(int s) { g_d -= s; }
void p1891(int s) { g_d /= s; }
void p1892(int s, double t) { (void)(s < t); }
void p1893(int s, double t) { (void)(s == t); }
void p1894(int s, double t) { (void)(s + t); }
void p1895(int s, double t) { (void)(s - t); }
void p1896(unsigned s) { g_d = s; }
void p1897(unsigned s) { double t = s; take_d(t); }
void p1898(unsigned s) { take_d(s); }
double p1899(unsigned s) { return s; }
void p1900(unsigned s, int c) { g_d = c ? s : g_d; }
void p1901(unsigned s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1902(unsigned s) { g_d += s; }
void p1903(unsigned s) { g_d *= s; }
void p1904(unsigned s) { g_d -= s; }
void p1905(unsigned s) { g_d /= s; }
void p1906(unsigned s, double t) { (void)(s < t); }
void p1907(unsigned s, double t) { (void)(s == t); }
void p1908(unsigned s, double t) { (void)(s + t); }
void p1909(unsigned s, double t) { (void)(s - t); }
void p1910(long s) { g_d = s; }
void p1911(long s) { double t = s; take_d(t); }
void p1912(long s) { take_d(s); }
double p1913(long s) { return s; }
void p1914(long s, int c) { g_d = c ? s : g_d; }
void p1915(long s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1916(long s) { g_d += s; }
void p1917(long s) { g_d *= s; }
void p1918(long s) { g_d -= s; }
void p1919(long s) { g_d /= s; }
void p1920(long s, double t) { (void)(s < t); }
void p1921(long s, double t) { (void)(s == t); }
void p1922(long s, double t) { (void)(s + t); }
void p1923(long s, double t) { (void)(s - t); }
void p1924(unsigned long s) { g_d = s; }
void p1925(unsigned long s) { double t = s; take_d(t); }
void p1926(unsigned long s) { take_d(s); }
double p1927(unsigned long s) { return s; }
void p1928(unsigned long s, int c) { g_d = c ? s : g_d; }
void p1929(unsigned long s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1930(unsigned long s) { g_d += s; }
void p1931(unsigned long s) { g_d *= s; }
void p1932(unsigned long s) { g_d -= s; }
void p1933(unsigned long s) { g_d /= s; }
void p1934(unsigned long s, double t) { (void)(s < t); }
void p1935(unsigned long s, double t) { (void)(s == t); }
void p1936(unsigned long s, double t) { (void)(s + t); }
void p1937(unsigned long s, double t) { (void)(s - t); }
void p1938(enum E s) { g_d = s; }
void p1939(enum E s) { double t = s; take_d(t); }
void p1940(enum E s) { take_d(s); }
double p1941(enum E s) { return s; }
void p1942(enum E s, int c) { g_d = c ? s : g_d; }
void p1943(enum E s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1944(enum E s) { g_d += s; }
void p1945(enum E s) { g_d *= s; }
void p1946(enum E s) { g_d -= s; }
void p1947(enum E s) { g_d /= s; }
void p1948(enum E s, double t) { (void)(s < t); }
void p1949(enum E s, double t) { (void)(s == t); }
void p1950(enum E s, double t) { (void)(s + t); }
void p1951(enum E s, double t) { (void)(s - t); }
void p1952(float s) { g_d = s; }
void p1953(float s) { double t = s; take_d(t); }
void p1954(float s) { take_d(s); }
double p1955(float s) { return s; }
void p1956(float s, int c) { g_d = c ? s : g_d; }
void p1957(float s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1958(float s) { g_d += s; }
void p1959(float s) { g_d *= s; }
void p1960(float s) { g_d -= s; }
void p1961(float s) { g_d /= s; }
void p1962(float s, double t) { (void)(s < t); }
void p1963(float s, double t) { (void)(s == t); }
void p1964(float s, double t) { (void)(s + t); }
void p1965(float s, double t) { (void)(s - t); }
void p1966(double s) { g_d = s; }
void p1967(double s) { double t = s; take_d(t); }
void p1968(double s) { take_d(s); }
double p1969(double s) { return s; }
void p1970(double s, int c) { g_d = c ? s : g_d; }
void p1971(double s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1972(double s) { g_d += s; }
void p1973(double s) { g_d *= s; }
void p1974(double s) { g_d -= s; }
void p1975(double s) { g_d /= s; }
void p1976(double s, double t) { (void)(s < t); }
void p1977(double s, double t) { (void)(s == t); }
void p1978(double s, double t) { (void)(s + t); }
void p1979(double s, double t) { (void)(s - t); }
void p1980(_BitInt(17) s) { g_d = s; }
void p1981(_BitInt(17) s) { double t = s; take_d(t); }
void p1982(_BitInt(17) s) { take_d(s); }
double p1983(_BitInt(17) s) { return s; }
void p1984(_BitInt(17) s, int c) { g_d = c ? s : g_d; }
void p1985(_BitInt(17) s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1986(_BitInt(17) s) { g_d += s; }
void p1987(_BitInt(17) s) { g_d *= s; }
void p1988(_BitInt(17) s) { g_d -= s; }
void p1989(_BitInt(17) s) { g_d /= s; }
void p1990(_BitInt(17) s, double t) { (void)(s < t); }
void p1991(_BitInt(17) s, double t) { (void)(s == t); }
void p1992(_BitInt(17) s, double t) { (void)(s + t); }
void p1993(_BitInt(17) s, double t) { (void)(s - t); }
void p1994(_Bool s) { g_bi17 = s; }
void p1995(_Bool s) { _BitInt(17) t = s; take_bi17(t); }
void p1996(_Bool s) { take_bi17(s); }
_BitInt(17) p1997(_Bool s) { return s; }
void p1998(_Bool s, int c) { g_bi17 = c ? s : g_bi17; }
void p1999(_Bool s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2000(_Bool s, _BitInt(17) t) { (void)(s < t); }
void p2001(_Bool s, _BitInt(17) t) { (void)(s == t); }
void p2002(_Bool s, _BitInt(17) t) { (void)(s + t); }
void p2003(_Bool s, _BitInt(17) t) { (void)(s & t); }
void p2004(_Bool s, _BitInt(17) t) { (void)(s - t); }
void p2005(char s) { g_bi17 = s; }
void p2006(char s) { _BitInt(17) t = s; take_bi17(t); }
void p2007(char s) { take_bi17(s); }
_BitInt(17) p2008(char s) { return s; }
void p2009(char s, int c) { g_bi17 = c ? s : g_bi17; }
void p2010(char s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2011(char s) { g_bi17 += s; }
void p2012(char s) { g_bi17 *= s; }
void p2013(char s) { g_bi17 -= s; }
void p2014(char s) { g_bi17 |= s; }
void p2015(char s) { g_bi17 <<= s; }
void p2016(char s) { g_bi17 /= s; }
void p2017(char s, _BitInt(17) t) { (void)(s < t); }
void p2018(char s, _BitInt(17) t) { (void)(s == t); }
void p2019(char s, _BitInt(17) t) { (void)(s + t); }
void p2020(char s, _BitInt(17) t) { (void)(s & t); }
void p2021(char s, _BitInt(17) t) { (void)(s - t); }
void p2022(unsigned char s) { g_bi17 = s; }
void p2023(unsigned char s) { _BitInt(17) t = s; take_bi17(t); }
void p2024(unsigned char s) { take_bi17(s); }
_BitInt(17) p2025(unsigned char s) { return s; }
void p2026(unsigned char s, int c) { g_bi17 = c ? s : g_bi17; }
void p2027(unsigned char s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2028(unsigned char s) { g_bi17 += s; }
void p2029(unsigned char s) { g_bi17 *= s; }
void p2030(unsigned char s) { g_bi17 -= s; }
void p2031(unsigned char s) { g_bi17 |= s; }
void p2032(unsigned char s) { g_bi17 <<= s; }
void p2033(unsigned char s) { g_bi17 /= s; }
void p2034(unsigned char s, _BitInt(17) t) { (void)(s < t); }
void p2035(unsigned char s, _BitInt(17) t) { (void)(s == t); }
void p2036(unsigned char s, _BitInt(17) t) { (void)(s + t); }
void p2037(unsigned char s, _BitInt(17) t) { (void)(s & t); }
void p2038(unsigned char s, _BitInt(17) t) { (void)(s - t); }
void p2039(short s) { g_bi17 = s; }
void p2040(short s) { _BitInt(17) t = s; take_bi17(t); }
void p2041(short s) { take_bi17(s); }
_BitInt(17) p2042(short s) { return s; }
void p2043(short s, int c) { g_bi17 = c ? s : g_bi17; }
void p2044(short s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2045(short s) { g_bi17 += s; }
void p2046(short s) { g_bi17 *= s; }
void p2047(short s) { g_bi17 -= s; }
void p2048(short s) { g_bi17 |= s; }
void p2049(short s) { g_bi17 <<= s; }
void p2050(short s) { g_bi17 /= s; }
void p2051(short s, _BitInt(17) t) { (void)(s < t); }
void p2052(short s, _BitInt(17) t) { (void)(s == t); }
void p2053(short s, _BitInt(17) t) { (void)(s + t); }
void p2054(short s, _BitInt(17) t) { (void)(s & t); }
void p2055(short s, _BitInt(17) t) { (void)(s - t); }
void p2056(int s) { g_bi17 = s; }
void p2057(int s) { _BitInt(17) t = s; take_bi17(t); }
void p2058(int s) { take_bi17(s); }
_BitInt(17) p2059(int s) { return s; }
void p2060(int s, int c) { g_bi17 = c ? s : g_bi17; }
void p2061(int s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2062(int s) { g_bi17 += s; }
void p2063(int s) { g_bi17 *= s; }
void p2064(int s) { g_bi17 -= s; }
void p2065(int s) { g_bi17 |= s; }
void p2066(int s) { g_bi17 <<= s; }
void p2067(int s) { g_bi17 /= s; }
void p2068(int s, _BitInt(17) t) { (void)(s < t); }
void p2069(int s, _BitInt(17) t) { (void)(s == t); }
void p2070(int s, _BitInt(17) t) { (void)(s + t); }
void p2071(int s, _BitInt(17) t) { (void)(s & t); }
void p2072(int s, _BitInt(17) t) { (void)(s - t); }
void p2073(unsigned s) { g_bi17 = s; }
void p2074(unsigned s) { _BitInt(17) t = s; take_bi17(t); }
void p2075(unsigned s) { take_bi17(s); }
_BitInt(17) p2076(unsigned s) { return s; }
void p2077(unsigned s, int c) { g_bi17 = c ? s : g_bi17; }
void p2078(unsigned s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2079(unsigned s) { g_bi17 += s; }
void p2080(unsigned s) { g_bi17 *= s; }
void p2081(unsigned s) { g_bi17 -= s; }
void p2082(unsigned s) { g_bi17 |= s; }
void p2083(unsigned s) { g_bi17 <<= s; }
void p2084(unsigned s) { g_bi17 /= s; }
void p2085(unsigned s, _BitInt(17) t) { (void)(s < t); }
void p2086(unsigned s, _BitInt(17) t) { (void)(s == t); }
void p2087(unsigned s, _BitInt(17) t) { (void)(s + t); }
void p2088(unsigned s, _BitInt(17) t) { (void)(s & t); }
void p2089(unsigned s, _BitInt(17) t) { (void)(s - t); }
void p2090(long s) { g_bi17 = s; }
void p2091(long s) { _BitInt(17) t = s; take_bi17(t); }
void p2092(long s) { take_bi17(s); }
_BitInt(17) p2093(long s) { return s; }
void p2094(long s, int c) { g_bi17 = c ? s : g_bi17; }
void p2095(long s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2096(long s) { g_bi17 += s; }
void p2097(long s) { g_bi17 *= s; }
void p2098(long s) { g_bi17 -= s; }
void p2099(long s) { g_bi17 |= s; }
void p2100(long s) { g_bi17 <<= s; }
void p2101(long s) { g_bi17 /= s; }
void p2102(long s, _BitInt(17) t) { (void)(s < t); }
void p2103(long s, _BitInt(17) t) { (void)(s == t); }
void p2104(long s, _BitInt(17) t) { (void)(s + t); }
void p2105(long s, _BitInt(17) t) { (void)(s & t); }
void p2106(long s, _BitInt(17) t) { (void)(s - t); }
void p2107(unsigned long s) { g_bi17 = s; }
void p2108(unsigned long s) { _BitInt(17) t = s; take_bi17(t); }
void p2109(unsigned long s) { take_bi17(s); }
_BitInt(17) p2110(unsigned long s) { return s; }
void p2111(unsigned long s, int c) { g_bi17 = c ? s : g_bi17; }
void p2112(unsigned long s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2113(unsigned long s) { g_bi17 += s; }
void p2114(unsigned long s) { g_bi17 *= s; }
void p2115(unsigned long s) { g_bi17 -= s; }
void p2116(unsigned long s) { g_bi17 |= s; }
void p2117(unsigned long s) { g_bi17 <<= s; }
void p2118(unsigned long s) { g_bi17 /= s; }
void p2119(unsigned long s, _BitInt(17) t) { (void)(s < t); }
void p2120(unsigned long s, _BitInt(17) t) { (void)(s == t); }
void p2121(unsigned long s, _BitInt(17) t) { (void)(s + t); }
void p2122(unsigned long s, _BitInt(17) t) { (void)(s & t); }
void p2123(unsigned long s, _BitInt(17) t) { (void)(s - t); }
void p2124(enum E s) { g_bi17 = s; }
void p2125(enum E s) { _BitInt(17) t = s; take_bi17(t); }
void p2126(enum E s) { take_bi17(s); }
_BitInt(17) p2127(enum E s) { return s; }
void p2128(enum E s, int c) { g_bi17 = c ? s : g_bi17; }
void p2129(enum E s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2130(enum E s) { g_bi17 += s; }
void p2131(enum E s) { g_bi17 *= s; }
void p2132(enum E s) { g_bi17 -= s; }
void p2133(enum E s) { g_bi17 |= s; }
void p2134(enum E s) { g_bi17 <<= s; }
void p2135(enum E s) { g_bi17 /= s; }
void p2136(enum E s, _BitInt(17) t) { (void)(s < t); }
void p2137(enum E s, _BitInt(17) t) { (void)(s == t); }
void p2138(enum E s, _BitInt(17) t) { (void)(s + t); }
void p2139(enum E s, _BitInt(17) t) { (void)(s & t); }
void p2140(enum E s, _BitInt(17) t) { (void)(s - t); }
void p2141(float s) { g_bi17 = s; }
void p2142(float s) { _BitInt(17) t = s; take_bi17(t); }
void p2143(float s) { take_bi17(s); }
_BitInt(17) p2144(float s) { return s; }
void p2145(float s, int c) { g_bi17 = c ? s : g_bi17; }
void p2146(float s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2147(float s) { g_bi17 += s; }
void p2148(float s) { g_bi17 *= s; }
void p2149(float s) { g_bi17 -= s; }
void p2150(float s) { g_bi17 /= s; }
void p2151(float s, _BitInt(17) t) { (void)(s < t); }
void p2152(float s, _BitInt(17) t) { (void)(s == t); }
void p2153(float s, _BitInt(17) t) { (void)(s + t); }
void p2154(float s, _BitInt(17) t) { (void)(s - t); }
void p2155(double s) { g_bi17 = s; }
void p2156(double s) { _BitInt(17) t = s; take_bi17(t); }
void p2157(double s) { take_bi17(s); }
_BitInt(17) p2158(double s) { return s; }
void p2159(double s, int c) { g_bi17 = c ? s : g_bi17; }
void p2160(double s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2161(double s) { g_bi17 += s; }
void p2162(double s) { g_bi17 *= s; }
void p2163(double s) { g_bi17 -= s; }
void p2164(double s) { g_bi17 /= s; }
void p2165(double s, _BitInt(17) t) { (void)(s < t); }
void p2166(double s, _BitInt(17) t) { (void)(s == t); }
void p2167(double s, _BitInt(17) t) { (void)(s + t); }
void p2168(double s, _BitInt(17) t) { (void)(s - t); }
void p2169(_BitInt(17) s) { g_bi17 = s; }
void p2170(_BitInt(17) s) { _BitInt(17) t = s; take_bi17(t); }
void p2171(_BitInt(17) s) { take_bi17(s); }
_BitInt(17) p2172(_BitInt(17) s) { return s; }
void p2173(_BitInt(17) s, int c) { g_bi17 = c ? s : g_bi17; }
void p2174(_BitInt(17) s) { _BitInt(17) a[2] = { s, 0 }; take_bi17(a[0]); }
void p2175(_BitInt(17) s) { g_bi17 += s; }
void p2176(_BitInt(17) s) { g_bi17 *= s; }
void p2177(_BitInt(17) s) { g_bi17 -= s; }
void p2178(_BitInt(17) s) { g_bi17 |= s; }
void p2179(_BitInt(17) s) { g_bi17 <<= s; }
void p2180(_BitInt(17) s) { g_bi17 /= s; }
void p2181(_BitInt(17) s, _BitInt(17) t) { (void)(s < t); }
void p2182(_BitInt(17) s, _BitInt(17) t) { (void)(s == t); }
void p2183(_BitInt(17) s, _BitInt(17) t) { (void)(s + t); }
void p2184(_BitInt(17) s, _BitInt(17) t) { (void)(s & t); }
void p2185(_BitInt(17) s, _BitInt(17) t) { (void)(s - t); }
