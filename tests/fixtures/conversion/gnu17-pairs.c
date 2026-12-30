enum E { E0, E1, E2 };
enum G { G0 = -1, G1 = 300 };
struct Bits { unsigned u3 : 3; int s5 : 5; unsigned u31 : 31; _Bool b1 : 1; long l40 : 40; };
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
void p119(_Bool s) { g_c = s; }
void p120(_Bool s) { char t = s; take_c(t); }
void p121(_Bool s) { take_c(s); }
char p122(_Bool s) { return s; }
void p123(_Bool s, int c) { g_c = c ? s : g_c; }
void p124(_Bool s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p125(_Bool s, char t) { (void)(s < t); }
void p126(_Bool s, char t) { (void)(s == t); }
void p127(_Bool s, char t) { (void)(s + t); }
void p128(_Bool s, char t) { (void)(s & t); }
void p129(_Bool s, char t) { (void)(s - t); }
void p130(char s) { g_c = s; }
void p131(char s) { char t = s; take_c(t); }
void p132(char s) { take_c(s); }
char p133(char s) { return s; }
void p134(char s, int c) { g_c = c ? s : g_c; }
void p135(char s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p136(char s) { g_c += s; }
void p137(char s) { g_c *= s; }
void p138(char s) { g_c -= s; }
void p139(char s) { g_c |= s; }
void p140(char s) { g_c <<= s; }
void p141(char s) { g_c /= s; }
void p142(char s, char t) { (void)(s < t); }
void p143(char s, char t) { (void)(s == t); }
void p144(char s, char t) { (void)(s + t); }
void p145(char s, char t) { (void)(s & t); }
void p146(char s, char t) { (void)(s - t); }
void p147(unsigned char s) { g_c = s; }
void p148(unsigned char s) { char t = s; take_c(t); }
void p149(unsigned char s) { take_c(s); }
char p150(unsigned char s) { return s; }
void p151(unsigned char s, int c) { g_c = c ? s : g_c; }
void p152(unsigned char s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p153(unsigned char s) { g_c += s; }
void p154(unsigned char s) { g_c *= s; }
void p155(unsigned char s) { g_c -= s; }
void p156(unsigned char s) { g_c |= s; }
void p157(unsigned char s) { g_c <<= s; }
void p158(unsigned char s) { g_c /= s; }
void p159(unsigned char s, char t) { (void)(s < t); }
void p160(unsigned char s, char t) { (void)(s == t); }
void p161(unsigned char s, char t) { (void)(s + t); }
void p162(unsigned char s, char t) { (void)(s & t); }
void p163(unsigned char s, char t) { (void)(s - t); }
void p164(short s) { g_c = s; }
void p165(short s) { char t = s; take_c(t); }
void p166(short s) { take_c(s); }
char p167(short s) { return s; }
void p168(short s, int c) { g_c = c ? s : g_c; }
void p169(short s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p170(short s) { g_c += s; }
void p171(short s) { g_c *= s; }
void p172(short s) { g_c -= s; }
void p173(short s) { g_c |= s; }
void p174(short s) { g_c <<= s; }
void p175(short s) { g_c /= s; }
void p176(short s, char t) { (void)(s < t); }
void p177(short s, char t) { (void)(s == t); }
void p178(short s, char t) { (void)(s + t); }
void p179(short s, char t) { (void)(s & t); }
void p180(short s, char t) { (void)(s - t); }
void p181(int s) { g_c = s; }
void p182(int s) { char t = s; take_c(t); }
void p183(int s) { take_c(s); }
char p184(int s) { return s; }
void p185(int s, int c) { g_c = c ? s : g_c; }
void p186(int s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p187(int s) { g_c += s; }
void p188(int s) { g_c *= s; }
void p189(int s) { g_c -= s; }
void p190(int s) { g_c |= s; }
void p191(int s) { g_c <<= s; }
void p192(int s) { g_c /= s; }
void p193(int s, char t) { (void)(s < t); }
void p194(int s, char t) { (void)(s == t); }
void p195(int s, char t) { (void)(s + t); }
void p196(int s, char t) { (void)(s & t); }
void p197(int s, char t) { (void)(s - t); }
void p198(unsigned s) { g_c = s; }
void p199(unsigned s) { char t = s; take_c(t); }
void p200(unsigned s) { take_c(s); }
char p201(unsigned s) { return s; }
void p202(unsigned s, int c) { g_c = c ? s : g_c; }
void p203(unsigned s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p204(unsigned s) { g_c += s; }
void p205(unsigned s) { g_c *= s; }
void p206(unsigned s) { g_c -= s; }
void p207(unsigned s) { g_c |= s; }
void p208(unsigned s) { g_c <<= s; }
void p209(unsigned s) { g_c /= s; }
void p210(unsigned s, char t) { (void)(s < t); }
void p211(unsigned s, char t) { (void)(s == t); }
void p212(unsigned s, char t) { (void)(s + t); }
void p213(unsigned s, char t) { (void)(s & t); }
void p214(unsigned s, char t) { (void)(s - t); }
void p215(long s) { g_c = s; }
void p216(long s) { char t = s; take_c(t); }
void p217(long s) { take_c(s); }
char p218(long s) { return s; }
void p219(long s, int c) { g_c = c ? s : g_c; }
void p220(long s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p221(long s) { g_c += s; }
void p222(long s) { g_c *= s; }
void p223(long s) { g_c -= s; }
void p224(long s) { g_c |= s; }
void p225(long s) { g_c <<= s; }
void p226(long s) { g_c /= s; }
void p227(long s, char t) { (void)(s < t); }
void p228(long s, char t) { (void)(s == t); }
void p229(long s, char t) { (void)(s + t); }
void p230(long s, char t) { (void)(s & t); }
void p231(long s, char t) { (void)(s - t); }
void p232(unsigned long s) { g_c = s; }
void p233(unsigned long s) { char t = s; take_c(t); }
void p234(unsigned long s) { take_c(s); }
char p235(unsigned long s) { return s; }
void p236(unsigned long s, int c) { g_c = c ? s : g_c; }
void p237(unsigned long s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p238(unsigned long s) { g_c += s; }
void p239(unsigned long s) { g_c *= s; }
void p240(unsigned long s) { g_c -= s; }
void p241(unsigned long s) { g_c |= s; }
void p242(unsigned long s) { g_c <<= s; }
void p243(unsigned long s) { g_c /= s; }
void p244(unsigned long s, char t) { (void)(s < t); }
void p245(unsigned long s, char t) { (void)(s == t); }
void p246(unsigned long s, char t) { (void)(s + t); }
void p247(unsigned long s, char t) { (void)(s & t); }
void p248(unsigned long s, char t) { (void)(s - t); }
void p249(enum E s) { g_c = s; }
void p250(enum E s) { char t = s; take_c(t); }
void p251(enum E s) { take_c(s); }
char p252(enum E s) { return s; }
void p253(enum E s, int c) { g_c = c ? s : g_c; }
void p254(enum E s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p255(enum E s) { g_c += s; }
void p256(enum E s) { g_c *= s; }
void p257(enum E s) { g_c -= s; }
void p258(enum E s) { g_c |= s; }
void p259(enum E s) { g_c <<= s; }
void p260(enum E s) { g_c /= s; }
void p261(enum E s, char t) { (void)(s < t); }
void p262(enum E s, char t) { (void)(s == t); }
void p263(enum E s, char t) { (void)(s + t); }
void p264(enum E s, char t) { (void)(s & t); }
void p265(enum E s, char t) { (void)(s - t); }
void p266(float s) { g_c = s; }
void p267(float s) { char t = s; take_c(t); }
void p268(float s) { take_c(s); }
char p269(float s) { return s; }
void p270(float s, int c) { g_c = c ? s : g_c; }
void p271(float s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p272(float s) { g_c += s; }
void p273(float s) { g_c *= s; }
void p274(float s) { g_c -= s; }
void p275(float s) { g_c /= s; }
void p276(float s, char t) { (void)(s < t); }
void p277(float s, char t) { (void)(s == t); }
void p278(float s, char t) { (void)(s + t); }
void p279(float s, char t) { (void)(s - t); }
void p280(double s) { g_c = s; }
void p281(double s) { char t = s; take_c(t); }
void p282(double s) { take_c(s); }
char p283(double s) { return s; }
void p284(double s, int c) { g_c = c ? s : g_c; }
void p285(double s) { char a[2] = { s, 0 }; take_c(a[0]); }
void p286(double s) { g_c += s; }
void p287(double s) { g_c *= s; }
void p288(double s) { g_c -= s; }
void p289(double s) { g_c /= s; }
void p290(double s, char t) { (void)(s < t); }
void p291(double s, char t) { (void)(s == t); }
void p292(double s, char t) { (void)(s + t); }
void p293(double s, char t) { (void)(s - t); }
void p294(_Bool s) { g_uc = s; }
void p295(_Bool s) { unsigned char t = s; take_uc(t); }
void p296(_Bool s) { take_uc(s); }
unsigned char p297(_Bool s) { return s; }
void p298(_Bool s, int c) { g_uc = c ? s : g_uc; }
void p299(_Bool s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p300(_Bool s, unsigned char t) { (void)(s < t); }
void p301(_Bool s, unsigned char t) { (void)(s == t); }
void p302(_Bool s, unsigned char t) { (void)(s + t); }
void p303(_Bool s, unsigned char t) { (void)(s & t); }
void p304(_Bool s, unsigned char t) { (void)(s - t); }
void p305(char s) { g_uc = s; }
void p306(char s) { unsigned char t = s; take_uc(t); }
void p307(char s) { take_uc(s); }
unsigned char p308(char s) { return s; }
void p309(char s, int c) { g_uc = c ? s : g_uc; }
void p310(char s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p311(char s) { g_uc += s; }
void p312(char s) { g_uc *= s; }
void p313(char s) { g_uc -= s; }
void p314(char s) { g_uc |= s; }
void p315(char s) { g_uc <<= s; }
void p316(char s) { g_uc /= s; }
void p317(char s, unsigned char t) { (void)(s < t); }
void p318(char s, unsigned char t) { (void)(s == t); }
void p319(char s, unsigned char t) { (void)(s + t); }
void p320(char s, unsigned char t) { (void)(s & t); }
void p321(char s, unsigned char t) { (void)(s - t); }
void p322(unsigned char s) { g_uc = s; }
void p323(unsigned char s) { unsigned char t = s; take_uc(t); }
void p324(unsigned char s) { take_uc(s); }
unsigned char p325(unsigned char s) { return s; }
void p326(unsigned char s, int c) { g_uc = c ? s : g_uc; }
void p327(unsigned char s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p328(unsigned char s) { g_uc += s; }
void p329(unsigned char s) { g_uc *= s; }
void p330(unsigned char s) { g_uc -= s; }
void p331(unsigned char s) { g_uc |= s; }
void p332(unsigned char s) { g_uc <<= s; }
void p333(unsigned char s) { g_uc /= s; }
void p334(unsigned char s, unsigned char t) { (void)(s < t); }
void p335(unsigned char s, unsigned char t) { (void)(s == t); }
void p336(unsigned char s, unsigned char t) { (void)(s + t); }
void p337(unsigned char s, unsigned char t) { (void)(s & t); }
void p338(unsigned char s, unsigned char t) { (void)(s - t); }
void p339(short s) { g_uc = s; }
void p340(short s) { unsigned char t = s; take_uc(t); }
void p341(short s) { take_uc(s); }
unsigned char p342(short s) { return s; }
void p343(short s, int c) { g_uc = c ? s : g_uc; }
void p344(short s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p345(short s) { g_uc += s; }
void p346(short s) { g_uc *= s; }
void p347(short s) { g_uc -= s; }
void p348(short s) { g_uc |= s; }
void p349(short s) { g_uc <<= s; }
void p350(short s) { g_uc /= s; }
void p351(short s, unsigned char t) { (void)(s < t); }
void p352(short s, unsigned char t) { (void)(s == t); }
void p353(short s, unsigned char t) { (void)(s + t); }
void p354(short s, unsigned char t) { (void)(s & t); }
void p355(short s, unsigned char t) { (void)(s - t); }
void p356(int s) { g_uc = s; }
void p357(int s) { unsigned char t = s; take_uc(t); }
void p358(int s) { take_uc(s); }
unsigned char p359(int s) { return s; }
void p360(int s, int c) { g_uc = c ? s : g_uc; }
void p361(int s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p362(int s) { g_uc += s; }
void p363(int s) { g_uc *= s; }
void p364(int s) { g_uc -= s; }
void p365(int s) { g_uc |= s; }
void p366(int s) { g_uc <<= s; }
void p367(int s) { g_uc /= s; }
void p368(int s, unsigned char t) { (void)(s < t); }
void p369(int s, unsigned char t) { (void)(s == t); }
void p370(int s, unsigned char t) { (void)(s + t); }
void p371(int s, unsigned char t) { (void)(s & t); }
void p372(int s, unsigned char t) { (void)(s - t); }
void p373(unsigned s) { g_uc = s; }
void p374(unsigned s) { unsigned char t = s; take_uc(t); }
void p375(unsigned s) { take_uc(s); }
unsigned char p376(unsigned s) { return s; }
void p377(unsigned s, int c) { g_uc = c ? s : g_uc; }
void p378(unsigned s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p379(unsigned s) { g_uc += s; }
void p380(unsigned s) { g_uc *= s; }
void p381(unsigned s) { g_uc -= s; }
void p382(unsigned s) { g_uc |= s; }
void p383(unsigned s) { g_uc <<= s; }
void p384(unsigned s) { g_uc /= s; }
void p385(unsigned s, unsigned char t) { (void)(s < t); }
void p386(unsigned s, unsigned char t) { (void)(s == t); }
void p387(unsigned s, unsigned char t) { (void)(s + t); }
void p388(unsigned s, unsigned char t) { (void)(s & t); }
void p389(unsigned s, unsigned char t) { (void)(s - t); }
void p390(long s) { g_uc = s; }
void p391(long s) { unsigned char t = s; take_uc(t); }
void p392(long s) { take_uc(s); }
unsigned char p393(long s) { return s; }
void p394(long s, int c) { g_uc = c ? s : g_uc; }
void p395(long s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p396(long s) { g_uc += s; }
void p397(long s) { g_uc *= s; }
void p398(long s) { g_uc -= s; }
void p399(long s) { g_uc |= s; }
void p400(long s) { g_uc <<= s; }
void p401(long s) { g_uc /= s; }
void p402(long s, unsigned char t) { (void)(s < t); }
void p403(long s, unsigned char t) { (void)(s == t); }
void p404(long s, unsigned char t) { (void)(s + t); }
void p405(long s, unsigned char t) { (void)(s & t); }
void p406(long s, unsigned char t) { (void)(s - t); }
void p407(unsigned long s) { g_uc = s; }
void p408(unsigned long s) { unsigned char t = s; take_uc(t); }
void p409(unsigned long s) { take_uc(s); }
unsigned char p410(unsigned long s) { return s; }
void p411(unsigned long s, int c) { g_uc = c ? s : g_uc; }
void p412(unsigned long s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p413(unsigned long s) { g_uc += s; }
void p414(unsigned long s) { g_uc *= s; }
void p415(unsigned long s) { g_uc -= s; }
void p416(unsigned long s) { g_uc |= s; }
void p417(unsigned long s) { g_uc <<= s; }
void p418(unsigned long s) { g_uc /= s; }
void p419(unsigned long s, unsigned char t) { (void)(s < t); }
void p420(unsigned long s, unsigned char t) { (void)(s == t); }
void p421(unsigned long s, unsigned char t) { (void)(s + t); }
void p422(unsigned long s, unsigned char t) { (void)(s & t); }
void p423(unsigned long s, unsigned char t) { (void)(s - t); }
void p424(enum E s) { g_uc = s; }
void p425(enum E s) { unsigned char t = s; take_uc(t); }
void p426(enum E s) { take_uc(s); }
unsigned char p427(enum E s) { return s; }
void p428(enum E s, int c) { g_uc = c ? s : g_uc; }
void p429(enum E s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p430(enum E s) { g_uc += s; }
void p431(enum E s) { g_uc *= s; }
void p432(enum E s) { g_uc -= s; }
void p433(enum E s) { g_uc |= s; }
void p434(enum E s) { g_uc <<= s; }
void p435(enum E s) { g_uc /= s; }
void p436(enum E s, unsigned char t) { (void)(s < t); }
void p437(enum E s, unsigned char t) { (void)(s == t); }
void p438(enum E s, unsigned char t) { (void)(s + t); }
void p439(enum E s, unsigned char t) { (void)(s & t); }
void p440(enum E s, unsigned char t) { (void)(s - t); }
void p441(float s) { g_uc = s; }
void p442(float s) { unsigned char t = s; take_uc(t); }
void p443(float s) { take_uc(s); }
unsigned char p444(float s) { return s; }
void p445(float s, int c) { g_uc = c ? s : g_uc; }
void p446(float s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p447(float s) { g_uc += s; }
void p448(float s) { g_uc *= s; }
void p449(float s) { g_uc -= s; }
void p450(float s) { g_uc /= s; }
void p451(float s, unsigned char t) { (void)(s < t); }
void p452(float s, unsigned char t) { (void)(s == t); }
void p453(float s, unsigned char t) { (void)(s + t); }
void p454(float s, unsigned char t) { (void)(s - t); }
void p455(double s) { g_uc = s; }
void p456(double s) { unsigned char t = s; take_uc(t); }
void p457(double s) { take_uc(s); }
unsigned char p458(double s) { return s; }
void p459(double s, int c) { g_uc = c ? s : g_uc; }
void p460(double s) { unsigned char a[2] = { s, 0 }; take_uc(a[0]); }
void p461(double s) { g_uc += s; }
void p462(double s) { g_uc *= s; }
void p463(double s) { g_uc -= s; }
void p464(double s) { g_uc /= s; }
void p465(double s, unsigned char t) { (void)(s < t); }
void p466(double s, unsigned char t) { (void)(s == t); }
void p467(double s, unsigned char t) { (void)(s + t); }
void p468(double s, unsigned char t) { (void)(s - t); }
void p469(_Bool s) { g_s = s; }
void p470(_Bool s) { short t = s; take_s(t); }
void p471(_Bool s) { take_s(s); }
short p472(_Bool s) { return s; }
void p473(_Bool s, int c) { g_s = c ? s : g_s; }
void p474(_Bool s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p475(_Bool s, short t) { (void)(s < t); }
void p476(_Bool s, short t) { (void)(s == t); }
void p477(_Bool s, short t) { (void)(s + t); }
void p478(_Bool s, short t) { (void)(s & t); }
void p479(_Bool s, short t) { (void)(s - t); }
void p480(char s) { g_s = s; }
void p481(char s) { short t = s; take_s(t); }
void p482(char s) { take_s(s); }
short p483(char s) { return s; }
void p484(char s, int c) { g_s = c ? s : g_s; }
void p485(char s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p486(char s) { g_s += s; }
void p487(char s) { g_s *= s; }
void p488(char s) { g_s -= s; }
void p489(char s) { g_s |= s; }
void p490(char s) { g_s <<= s; }
void p491(char s) { g_s /= s; }
void p492(char s, short t) { (void)(s < t); }
void p493(char s, short t) { (void)(s == t); }
void p494(char s, short t) { (void)(s + t); }
void p495(char s, short t) { (void)(s & t); }
void p496(char s, short t) { (void)(s - t); }
void p497(unsigned char s) { g_s = s; }
void p498(unsigned char s) { short t = s; take_s(t); }
void p499(unsigned char s) { take_s(s); }
short p500(unsigned char s) { return s; }
void p501(unsigned char s, int c) { g_s = c ? s : g_s; }
void p502(unsigned char s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p503(unsigned char s) { g_s += s; }
void p504(unsigned char s) { g_s *= s; }
void p505(unsigned char s) { g_s -= s; }
void p506(unsigned char s) { g_s |= s; }
void p507(unsigned char s) { g_s <<= s; }
void p508(unsigned char s) { g_s /= s; }
void p509(unsigned char s, short t) { (void)(s < t); }
void p510(unsigned char s, short t) { (void)(s == t); }
void p511(unsigned char s, short t) { (void)(s + t); }
void p512(unsigned char s, short t) { (void)(s & t); }
void p513(unsigned char s, short t) { (void)(s - t); }
void p514(short s) { g_s = s; }
void p515(short s) { short t = s; take_s(t); }
void p516(short s) { take_s(s); }
short p517(short s) { return s; }
void p518(short s, int c) { g_s = c ? s : g_s; }
void p519(short s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p520(short s) { g_s += s; }
void p521(short s) { g_s *= s; }
void p522(short s) { g_s -= s; }
void p523(short s) { g_s |= s; }
void p524(short s) { g_s <<= s; }
void p525(short s) { g_s /= s; }
void p526(short s, short t) { (void)(s < t); }
void p527(short s, short t) { (void)(s == t); }
void p528(short s, short t) { (void)(s + t); }
void p529(short s, short t) { (void)(s & t); }
void p530(short s, short t) { (void)(s - t); }
void p531(int s) { g_s = s; }
void p532(int s) { short t = s; take_s(t); }
void p533(int s) { take_s(s); }
short p534(int s) { return s; }
void p535(int s, int c) { g_s = c ? s : g_s; }
void p536(int s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p537(int s) { g_s += s; }
void p538(int s) { g_s *= s; }
void p539(int s) { g_s -= s; }
void p540(int s) { g_s |= s; }
void p541(int s) { g_s <<= s; }
void p542(int s) { g_s /= s; }
void p543(int s, short t) { (void)(s < t); }
void p544(int s, short t) { (void)(s == t); }
void p545(int s, short t) { (void)(s + t); }
void p546(int s, short t) { (void)(s & t); }
void p547(int s, short t) { (void)(s - t); }
void p548(unsigned s) { g_s = s; }
void p549(unsigned s) { short t = s; take_s(t); }
void p550(unsigned s) { take_s(s); }
short p551(unsigned s) { return s; }
void p552(unsigned s, int c) { g_s = c ? s : g_s; }
void p553(unsigned s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p554(unsigned s) { g_s += s; }
void p555(unsigned s) { g_s *= s; }
void p556(unsigned s) { g_s -= s; }
void p557(unsigned s) { g_s |= s; }
void p558(unsigned s) { g_s <<= s; }
void p559(unsigned s) { g_s /= s; }
void p560(unsigned s, short t) { (void)(s < t); }
void p561(unsigned s, short t) { (void)(s == t); }
void p562(unsigned s, short t) { (void)(s + t); }
void p563(unsigned s, short t) { (void)(s & t); }
void p564(unsigned s, short t) { (void)(s - t); }
void p565(long s) { g_s = s; }
void p566(long s) { short t = s; take_s(t); }
void p567(long s) { take_s(s); }
short p568(long s) { return s; }
void p569(long s, int c) { g_s = c ? s : g_s; }
void p570(long s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p571(long s) { g_s += s; }
void p572(long s) { g_s *= s; }
void p573(long s) { g_s -= s; }
void p574(long s) { g_s |= s; }
void p575(long s) { g_s <<= s; }
void p576(long s) { g_s /= s; }
void p577(long s, short t) { (void)(s < t); }
void p578(long s, short t) { (void)(s == t); }
void p579(long s, short t) { (void)(s + t); }
void p580(long s, short t) { (void)(s & t); }
void p581(long s, short t) { (void)(s - t); }
void p582(unsigned long s) { g_s = s; }
void p583(unsigned long s) { short t = s; take_s(t); }
void p584(unsigned long s) { take_s(s); }
short p585(unsigned long s) { return s; }
void p586(unsigned long s, int c) { g_s = c ? s : g_s; }
void p587(unsigned long s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p588(unsigned long s) { g_s += s; }
void p589(unsigned long s) { g_s *= s; }
void p590(unsigned long s) { g_s -= s; }
void p591(unsigned long s) { g_s |= s; }
void p592(unsigned long s) { g_s <<= s; }
void p593(unsigned long s) { g_s /= s; }
void p594(unsigned long s, short t) { (void)(s < t); }
void p595(unsigned long s, short t) { (void)(s == t); }
void p596(unsigned long s, short t) { (void)(s + t); }
void p597(unsigned long s, short t) { (void)(s & t); }
void p598(unsigned long s, short t) { (void)(s - t); }
void p599(enum E s) { g_s = s; }
void p600(enum E s) { short t = s; take_s(t); }
void p601(enum E s) { take_s(s); }
short p602(enum E s) { return s; }
void p603(enum E s, int c) { g_s = c ? s : g_s; }
void p604(enum E s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p605(enum E s) { g_s += s; }
void p606(enum E s) { g_s *= s; }
void p607(enum E s) { g_s -= s; }
void p608(enum E s) { g_s |= s; }
void p609(enum E s) { g_s <<= s; }
void p610(enum E s) { g_s /= s; }
void p611(enum E s, short t) { (void)(s < t); }
void p612(enum E s, short t) { (void)(s == t); }
void p613(enum E s, short t) { (void)(s + t); }
void p614(enum E s, short t) { (void)(s & t); }
void p615(enum E s, short t) { (void)(s - t); }
void p616(float s) { g_s = s; }
void p617(float s) { short t = s; take_s(t); }
void p618(float s) { take_s(s); }
short p619(float s) { return s; }
void p620(float s, int c) { g_s = c ? s : g_s; }
void p621(float s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p622(float s) { g_s += s; }
void p623(float s) { g_s *= s; }
void p624(float s) { g_s -= s; }
void p625(float s) { g_s /= s; }
void p626(float s, short t) { (void)(s < t); }
void p627(float s, short t) { (void)(s == t); }
void p628(float s, short t) { (void)(s + t); }
void p629(float s, short t) { (void)(s - t); }
void p630(double s) { g_s = s; }
void p631(double s) { short t = s; take_s(t); }
void p632(double s) { take_s(s); }
short p633(double s) { return s; }
void p634(double s, int c) { g_s = c ? s : g_s; }
void p635(double s) { short a[2] = { s, 0 }; take_s(a[0]); }
void p636(double s) { g_s += s; }
void p637(double s) { g_s *= s; }
void p638(double s) { g_s -= s; }
void p639(double s) { g_s /= s; }
void p640(double s, short t) { (void)(s < t); }
void p641(double s, short t) { (void)(s == t); }
void p642(double s, short t) { (void)(s + t); }
void p643(double s, short t) { (void)(s - t); }
void p644(_Bool s) { g_i = s; }
void p645(_Bool s) { int t = s; take_i(t); }
void p646(_Bool s) { take_i(s); }
int p647(_Bool s) { return s; }
void p648(_Bool s, int c) { g_i = c ? s : g_i; }
void p649(_Bool s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p650(_Bool s, int t) { (void)(s < t); }
void p651(_Bool s, int t) { (void)(s == t); }
void p652(_Bool s, int t) { (void)(s + t); }
void p653(_Bool s, int t) { (void)(s & t); }
void p654(_Bool s, int t) { (void)(s - t); }
void p655(char s) { g_i = s; }
void p656(char s) { int t = s; take_i(t); }
void p657(char s) { take_i(s); }
int p658(char s) { return s; }
void p659(char s, int c) { g_i = c ? s : g_i; }
void p660(char s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p661(char s) { g_i += s; }
void p662(char s) { g_i *= s; }
void p663(char s) { g_i -= s; }
void p664(char s) { g_i |= s; }
void p665(char s) { g_i <<= s; }
void p666(char s) { g_i /= s; }
void p667(char s, int t) { (void)(s < t); }
void p668(char s, int t) { (void)(s == t); }
void p669(char s, int t) { (void)(s + t); }
void p670(char s, int t) { (void)(s & t); }
void p671(char s, int t) { (void)(s - t); }
void p672(unsigned char s) { g_i = s; }
void p673(unsigned char s) { int t = s; take_i(t); }
void p674(unsigned char s) { take_i(s); }
int p675(unsigned char s) { return s; }
void p676(unsigned char s, int c) { g_i = c ? s : g_i; }
void p677(unsigned char s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p678(unsigned char s) { g_i += s; }
void p679(unsigned char s) { g_i *= s; }
void p680(unsigned char s) { g_i -= s; }
void p681(unsigned char s) { g_i |= s; }
void p682(unsigned char s) { g_i <<= s; }
void p683(unsigned char s) { g_i /= s; }
void p684(unsigned char s, int t) { (void)(s < t); }
void p685(unsigned char s, int t) { (void)(s == t); }
void p686(unsigned char s, int t) { (void)(s + t); }
void p687(unsigned char s, int t) { (void)(s & t); }
void p688(unsigned char s, int t) { (void)(s - t); }
void p689(short s) { g_i = s; }
void p690(short s) { int t = s; take_i(t); }
void p691(short s) { take_i(s); }
int p692(short s) { return s; }
void p693(short s, int c) { g_i = c ? s : g_i; }
void p694(short s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p695(short s) { g_i += s; }
void p696(short s) { g_i *= s; }
void p697(short s) { g_i -= s; }
void p698(short s) { g_i |= s; }
void p699(short s) { g_i <<= s; }
void p700(short s) { g_i /= s; }
void p701(short s, int t) { (void)(s < t); }
void p702(short s, int t) { (void)(s == t); }
void p703(short s, int t) { (void)(s + t); }
void p704(short s, int t) { (void)(s & t); }
void p705(short s, int t) { (void)(s - t); }
void p706(int s) { g_i = s; }
void p707(int s) { int t = s; take_i(t); }
void p708(int s) { take_i(s); }
int p709(int s) { return s; }
void p710(int s, int c) { g_i = c ? s : g_i; }
void p711(int s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p712(int s) { g_i += s; }
void p713(int s) { g_i *= s; }
void p714(int s) { g_i -= s; }
void p715(int s) { g_i |= s; }
void p716(int s) { g_i <<= s; }
void p717(int s) { g_i /= s; }
void p718(int s, int t) { (void)(s < t); }
void p719(int s, int t) { (void)(s == t); }
void p720(int s, int t) { (void)(s + t); }
void p721(int s, int t) { (void)(s & t); }
void p722(int s, int t) { (void)(s - t); }
void p723(unsigned s) { g_i = s; }
void p724(unsigned s) { int t = s; take_i(t); }
void p725(unsigned s) { take_i(s); }
int p726(unsigned s) { return s; }
void p727(unsigned s, int c) { g_i = c ? s : g_i; }
void p728(unsigned s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p729(unsigned s) { g_i += s; }
void p730(unsigned s) { g_i *= s; }
void p731(unsigned s) { g_i -= s; }
void p732(unsigned s) { g_i |= s; }
void p733(unsigned s) { g_i <<= s; }
void p734(unsigned s) { g_i /= s; }
void p735(unsigned s, int t) { (void)(s < t); }
void p736(unsigned s, int t) { (void)(s == t); }
void p737(unsigned s, int t) { (void)(s + t); }
void p738(unsigned s, int t) { (void)(s & t); }
void p739(unsigned s, int t) { (void)(s - t); }
void p740(long s) { g_i = s; }
void p741(long s) { int t = s; take_i(t); }
void p742(long s) { take_i(s); }
int p743(long s) { return s; }
void p744(long s, int c) { g_i = c ? s : g_i; }
void p745(long s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p746(long s) { g_i += s; }
void p747(long s) { g_i *= s; }
void p748(long s) { g_i -= s; }
void p749(long s) { g_i |= s; }
void p750(long s) { g_i <<= s; }
void p751(long s) { g_i /= s; }
void p752(long s, int t) { (void)(s < t); }
void p753(long s, int t) { (void)(s == t); }
void p754(long s, int t) { (void)(s + t); }
void p755(long s, int t) { (void)(s & t); }
void p756(long s, int t) { (void)(s - t); }
void p757(unsigned long s) { g_i = s; }
void p758(unsigned long s) { int t = s; take_i(t); }
void p759(unsigned long s) { take_i(s); }
int p760(unsigned long s) { return s; }
void p761(unsigned long s, int c) { g_i = c ? s : g_i; }
void p762(unsigned long s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p763(unsigned long s) { g_i += s; }
void p764(unsigned long s) { g_i *= s; }
void p765(unsigned long s) { g_i -= s; }
void p766(unsigned long s) { g_i |= s; }
void p767(unsigned long s) { g_i <<= s; }
void p768(unsigned long s) { g_i /= s; }
void p769(unsigned long s, int t) { (void)(s < t); }
void p770(unsigned long s, int t) { (void)(s == t); }
void p771(unsigned long s, int t) { (void)(s + t); }
void p772(unsigned long s, int t) { (void)(s & t); }
void p773(unsigned long s, int t) { (void)(s - t); }
void p774(enum E s) { g_i = s; }
void p775(enum E s) { int t = s; take_i(t); }
void p776(enum E s) { take_i(s); }
int p777(enum E s) { return s; }
void p778(enum E s, int c) { g_i = c ? s : g_i; }
void p779(enum E s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p780(enum E s) { g_i += s; }
void p781(enum E s) { g_i *= s; }
void p782(enum E s) { g_i -= s; }
void p783(enum E s) { g_i |= s; }
void p784(enum E s) { g_i <<= s; }
void p785(enum E s) { g_i /= s; }
void p786(enum E s, int t) { (void)(s < t); }
void p787(enum E s, int t) { (void)(s == t); }
void p788(enum E s, int t) { (void)(s + t); }
void p789(enum E s, int t) { (void)(s & t); }
void p790(enum E s, int t) { (void)(s - t); }
void p791(float s) { g_i = s; }
void p792(float s) { int t = s; take_i(t); }
void p793(float s) { take_i(s); }
int p794(float s) { return s; }
void p795(float s, int c) { g_i = c ? s : g_i; }
void p796(float s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p797(float s) { g_i += s; }
void p798(float s) { g_i *= s; }
void p799(float s) { g_i -= s; }
void p800(float s) { g_i /= s; }
void p801(float s, int t) { (void)(s < t); }
void p802(float s, int t) { (void)(s == t); }
void p803(float s, int t) { (void)(s + t); }
void p804(float s, int t) { (void)(s - t); }
void p805(double s) { g_i = s; }
void p806(double s) { int t = s; take_i(t); }
void p807(double s) { take_i(s); }
int p808(double s) { return s; }
void p809(double s, int c) { g_i = c ? s : g_i; }
void p810(double s) { int a[2] = { s, 0 }; take_i(a[0]); }
void p811(double s) { g_i += s; }
void p812(double s) { g_i *= s; }
void p813(double s) { g_i -= s; }
void p814(double s) { g_i /= s; }
void p815(double s, int t) { (void)(s < t); }
void p816(double s, int t) { (void)(s == t); }
void p817(double s, int t) { (void)(s + t); }
void p818(double s, int t) { (void)(s - t); }
void p819(_Bool s) { g_u = s; }
void p820(_Bool s) { unsigned t = s; take_u(t); }
void p821(_Bool s) { take_u(s); }
unsigned p822(_Bool s) { return s; }
void p823(_Bool s, int c) { g_u = c ? s : g_u; }
void p824(_Bool s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p825(_Bool s, unsigned t) { (void)(s < t); }
void p826(_Bool s, unsigned t) { (void)(s == t); }
void p827(_Bool s, unsigned t) { (void)(s + t); }
void p828(_Bool s, unsigned t) { (void)(s & t); }
void p829(_Bool s, unsigned t) { (void)(s - t); }
void p830(char s) { g_u = s; }
void p831(char s) { unsigned t = s; take_u(t); }
void p832(char s) { take_u(s); }
unsigned p833(char s) { return s; }
void p834(char s, int c) { g_u = c ? s : g_u; }
void p835(char s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p836(char s) { g_u += s; }
void p837(char s) { g_u *= s; }
void p838(char s) { g_u -= s; }
void p839(char s) { g_u |= s; }
void p840(char s) { g_u <<= s; }
void p841(char s) { g_u /= s; }
void p842(char s, unsigned t) { (void)(s < t); }
void p843(char s, unsigned t) { (void)(s == t); }
void p844(char s, unsigned t) { (void)(s + t); }
void p845(char s, unsigned t) { (void)(s & t); }
void p846(char s, unsigned t) { (void)(s - t); }
void p847(unsigned char s) { g_u = s; }
void p848(unsigned char s) { unsigned t = s; take_u(t); }
void p849(unsigned char s) { take_u(s); }
unsigned p850(unsigned char s) { return s; }
void p851(unsigned char s, int c) { g_u = c ? s : g_u; }
void p852(unsigned char s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p853(unsigned char s) { g_u += s; }
void p854(unsigned char s) { g_u *= s; }
void p855(unsigned char s) { g_u -= s; }
void p856(unsigned char s) { g_u |= s; }
void p857(unsigned char s) { g_u <<= s; }
void p858(unsigned char s) { g_u /= s; }
void p859(unsigned char s, unsigned t) { (void)(s < t); }
void p860(unsigned char s, unsigned t) { (void)(s == t); }
void p861(unsigned char s, unsigned t) { (void)(s + t); }
void p862(unsigned char s, unsigned t) { (void)(s & t); }
void p863(unsigned char s, unsigned t) { (void)(s - t); }
void p864(short s) { g_u = s; }
void p865(short s) { unsigned t = s; take_u(t); }
void p866(short s) { take_u(s); }
unsigned p867(short s) { return s; }
void p868(short s, int c) { g_u = c ? s : g_u; }
void p869(short s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p870(short s) { g_u += s; }
void p871(short s) { g_u *= s; }
void p872(short s) { g_u -= s; }
void p873(short s) { g_u |= s; }
void p874(short s) { g_u <<= s; }
void p875(short s) { g_u /= s; }
void p876(short s, unsigned t) { (void)(s < t); }
void p877(short s, unsigned t) { (void)(s == t); }
void p878(short s, unsigned t) { (void)(s + t); }
void p879(short s, unsigned t) { (void)(s & t); }
void p880(short s, unsigned t) { (void)(s - t); }
void p881(int s) { g_u = s; }
void p882(int s) { unsigned t = s; take_u(t); }
void p883(int s) { take_u(s); }
unsigned p884(int s) { return s; }
void p885(int s, int c) { g_u = c ? s : g_u; }
void p886(int s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p887(int s) { g_u += s; }
void p888(int s) { g_u *= s; }
void p889(int s) { g_u -= s; }
void p890(int s) { g_u |= s; }
void p891(int s) { g_u <<= s; }
void p892(int s) { g_u /= s; }
void p893(int s, unsigned t) { (void)(s < t); }
void p894(int s, unsigned t) { (void)(s == t); }
void p895(int s, unsigned t) { (void)(s + t); }
void p896(int s, unsigned t) { (void)(s & t); }
void p897(int s, unsigned t) { (void)(s - t); }
void p898(unsigned s) { g_u = s; }
void p899(unsigned s) { unsigned t = s; take_u(t); }
void p900(unsigned s) { take_u(s); }
unsigned p901(unsigned s) { return s; }
void p902(unsigned s, int c) { g_u = c ? s : g_u; }
void p903(unsigned s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p904(unsigned s) { g_u += s; }
void p905(unsigned s) { g_u *= s; }
void p906(unsigned s) { g_u -= s; }
void p907(unsigned s) { g_u |= s; }
void p908(unsigned s) { g_u <<= s; }
void p909(unsigned s) { g_u /= s; }
void p910(unsigned s, unsigned t) { (void)(s < t); }
void p911(unsigned s, unsigned t) { (void)(s == t); }
void p912(unsigned s, unsigned t) { (void)(s + t); }
void p913(unsigned s, unsigned t) { (void)(s & t); }
void p914(unsigned s, unsigned t) { (void)(s - t); }
void p915(long s) { g_u = s; }
void p916(long s) { unsigned t = s; take_u(t); }
void p917(long s) { take_u(s); }
unsigned p918(long s) { return s; }
void p919(long s, int c) { g_u = c ? s : g_u; }
void p920(long s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p921(long s) { g_u += s; }
void p922(long s) { g_u *= s; }
void p923(long s) { g_u -= s; }
void p924(long s) { g_u |= s; }
void p925(long s) { g_u <<= s; }
void p926(long s) { g_u /= s; }
void p927(long s, unsigned t) { (void)(s < t); }
void p928(long s, unsigned t) { (void)(s == t); }
void p929(long s, unsigned t) { (void)(s + t); }
void p930(long s, unsigned t) { (void)(s & t); }
void p931(long s, unsigned t) { (void)(s - t); }
void p932(unsigned long s) { g_u = s; }
void p933(unsigned long s) { unsigned t = s; take_u(t); }
void p934(unsigned long s) { take_u(s); }
unsigned p935(unsigned long s) { return s; }
void p936(unsigned long s, int c) { g_u = c ? s : g_u; }
void p937(unsigned long s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p938(unsigned long s) { g_u += s; }
void p939(unsigned long s) { g_u *= s; }
void p940(unsigned long s) { g_u -= s; }
void p941(unsigned long s) { g_u |= s; }
void p942(unsigned long s) { g_u <<= s; }
void p943(unsigned long s) { g_u /= s; }
void p944(unsigned long s, unsigned t) { (void)(s < t); }
void p945(unsigned long s, unsigned t) { (void)(s == t); }
void p946(unsigned long s, unsigned t) { (void)(s + t); }
void p947(unsigned long s, unsigned t) { (void)(s & t); }
void p948(unsigned long s, unsigned t) { (void)(s - t); }
void p949(enum E s) { g_u = s; }
void p950(enum E s) { unsigned t = s; take_u(t); }
void p951(enum E s) { take_u(s); }
unsigned p952(enum E s) { return s; }
void p953(enum E s, int c) { g_u = c ? s : g_u; }
void p954(enum E s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p955(enum E s) { g_u += s; }
void p956(enum E s) { g_u *= s; }
void p957(enum E s) { g_u -= s; }
void p958(enum E s) { g_u |= s; }
void p959(enum E s) { g_u <<= s; }
void p960(enum E s) { g_u /= s; }
void p961(enum E s, unsigned t) { (void)(s < t); }
void p962(enum E s, unsigned t) { (void)(s == t); }
void p963(enum E s, unsigned t) { (void)(s + t); }
void p964(enum E s, unsigned t) { (void)(s & t); }
void p965(enum E s, unsigned t) { (void)(s - t); }
void p966(float s) { g_u = s; }
void p967(float s) { unsigned t = s; take_u(t); }
void p968(float s) { take_u(s); }
unsigned p969(float s) { return s; }
void p970(float s, int c) { g_u = c ? s : g_u; }
void p971(float s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p972(float s) { g_u += s; }
void p973(float s) { g_u *= s; }
void p974(float s) { g_u -= s; }
void p975(float s) { g_u /= s; }
void p976(float s, unsigned t) { (void)(s < t); }
void p977(float s, unsigned t) { (void)(s == t); }
void p978(float s, unsigned t) { (void)(s + t); }
void p979(float s, unsigned t) { (void)(s - t); }
void p980(double s) { g_u = s; }
void p981(double s) { unsigned t = s; take_u(t); }
void p982(double s) { take_u(s); }
unsigned p983(double s) { return s; }
void p984(double s, int c) { g_u = c ? s : g_u; }
void p985(double s) { unsigned a[2] = { s, 0 }; take_u(a[0]); }
void p986(double s) { g_u += s; }
void p987(double s) { g_u *= s; }
void p988(double s) { g_u -= s; }
void p989(double s) { g_u /= s; }
void p990(double s, unsigned t) { (void)(s < t); }
void p991(double s, unsigned t) { (void)(s == t); }
void p992(double s, unsigned t) { (void)(s + t); }
void p993(double s, unsigned t) { (void)(s - t); }
void p994(_Bool s) { g_l = s; }
void p995(_Bool s) { long t = s; take_l(t); }
void p996(_Bool s) { take_l(s); }
long p997(_Bool s) { return s; }
void p998(_Bool s, int c) { g_l = c ? s : g_l; }
void p999(_Bool s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1000(_Bool s, long t) { (void)(s < t); }
void p1001(_Bool s, long t) { (void)(s == t); }
void p1002(_Bool s, long t) { (void)(s + t); }
void p1003(_Bool s, long t) { (void)(s & t); }
void p1004(_Bool s, long t) { (void)(s - t); }
void p1005(char s) { g_l = s; }
void p1006(char s) { long t = s; take_l(t); }
void p1007(char s) { take_l(s); }
long p1008(char s) { return s; }
void p1009(char s, int c) { g_l = c ? s : g_l; }
void p1010(char s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1011(char s) { g_l += s; }
void p1012(char s) { g_l *= s; }
void p1013(char s) { g_l -= s; }
void p1014(char s) { g_l |= s; }
void p1015(char s) { g_l <<= s; }
void p1016(char s) { g_l /= s; }
void p1017(char s, long t) { (void)(s < t); }
void p1018(char s, long t) { (void)(s == t); }
void p1019(char s, long t) { (void)(s + t); }
void p1020(char s, long t) { (void)(s & t); }
void p1021(char s, long t) { (void)(s - t); }
void p1022(unsigned char s) { g_l = s; }
void p1023(unsigned char s) { long t = s; take_l(t); }
void p1024(unsigned char s) { take_l(s); }
long p1025(unsigned char s) { return s; }
void p1026(unsigned char s, int c) { g_l = c ? s : g_l; }
void p1027(unsigned char s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1028(unsigned char s) { g_l += s; }
void p1029(unsigned char s) { g_l *= s; }
void p1030(unsigned char s) { g_l -= s; }
void p1031(unsigned char s) { g_l |= s; }
void p1032(unsigned char s) { g_l <<= s; }
void p1033(unsigned char s) { g_l /= s; }
void p1034(unsigned char s, long t) { (void)(s < t); }
void p1035(unsigned char s, long t) { (void)(s == t); }
void p1036(unsigned char s, long t) { (void)(s + t); }
void p1037(unsigned char s, long t) { (void)(s & t); }
void p1038(unsigned char s, long t) { (void)(s - t); }
void p1039(short s) { g_l = s; }
void p1040(short s) { long t = s; take_l(t); }
void p1041(short s) { take_l(s); }
long p1042(short s) { return s; }
void p1043(short s, int c) { g_l = c ? s : g_l; }
void p1044(short s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1045(short s) { g_l += s; }
void p1046(short s) { g_l *= s; }
void p1047(short s) { g_l -= s; }
void p1048(short s) { g_l |= s; }
void p1049(short s) { g_l <<= s; }
void p1050(short s) { g_l /= s; }
void p1051(short s, long t) { (void)(s < t); }
void p1052(short s, long t) { (void)(s == t); }
void p1053(short s, long t) { (void)(s + t); }
void p1054(short s, long t) { (void)(s & t); }
void p1055(short s, long t) { (void)(s - t); }
void p1056(int s) { g_l = s; }
void p1057(int s) { long t = s; take_l(t); }
void p1058(int s) { take_l(s); }
long p1059(int s) { return s; }
void p1060(int s, int c) { g_l = c ? s : g_l; }
void p1061(int s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1062(int s) { g_l += s; }
void p1063(int s) { g_l *= s; }
void p1064(int s) { g_l -= s; }
void p1065(int s) { g_l |= s; }
void p1066(int s) { g_l <<= s; }
void p1067(int s) { g_l /= s; }
void p1068(int s, long t) { (void)(s < t); }
void p1069(int s, long t) { (void)(s == t); }
void p1070(int s, long t) { (void)(s + t); }
void p1071(int s, long t) { (void)(s & t); }
void p1072(int s, long t) { (void)(s - t); }
void p1073(unsigned s) { g_l = s; }
void p1074(unsigned s) { long t = s; take_l(t); }
void p1075(unsigned s) { take_l(s); }
long p1076(unsigned s) { return s; }
void p1077(unsigned s, int c) { g_l = c ? s : g_l; }
void p1078(unsigned s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1079(unsigned s) { g_l += s; }
void p1080(unsigned s) { g_l *= s; }
void p1081(unsigned s) { g_l -= s; }
void p1082(unsigned s) { g_l |= s; }
void p1083(unsigned s) { g_l <<= s; }
void p1084(unsigned s) { g_l /= s; }
void p1085(unsigned s, long t) { (void)(s < t); }
void p1086(unsigned s, long t) { (void)(s == t); }
void p1087(unsigned s, long t) { (void)(s + t); }
void p1088(unsigned s, long t) { (void)(s & t); }
void p1089(unsigned s, long t) { (void)(s - t); }
void p1090(long s) { g_l = s; }
void p1091(long s) { long t = s; take_l(t); }
void p1092(long s) { take_l(s); }
long p1093(long s) { return s; }
void p1094(long s, int c) { g_l = c ? s : g_l; }
void p1095(long s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1096(long s) { g_l += s; }
void p1097(long s) { g_l *= s; }
void p1098(long s) { g_l -= s; }
void p1099(long s) { g_l |= s; }
void p1100(long s) { g_l <<= s; }
void p1101(long s) { g_l /= s; }
void p1102(long s, long t) { (void)(s < t); }
void p1103(long s, long t) { (void)(s == t); }
void p1104(long s, long t) { (void)(s + t); }
void p1105(long s, long t) { (void)(s & t); }
void p1106(long s, long t) { (void)(s - t); }
void p1107(unsigned long s) { g_l = s; }
void p1108(unsigned long s) { long t = s; take_l(t); }
void p1109(unsigned long s) { take_l(s); }
long p1110(unsigned long s) { return s; }
void p1111(unsigned long s, int c) { g_l = c ? s : g_l; }
void p1112(unsigned long s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1113(unsigned long s) { g_l += s; }
void p1114(unsigned long s) { g_l *= s; }
void p1115(unsigned long s) { g_l -= s; }
void p1116(unsigned long s) { g_l |= s; }
void p1117(unsigned long s) { g_l <<= s; }
void p1118(unsigned long s) { g_l /= s; }
void p1119(unsigned long s, long t) { (void)(s < t); }
void p1120(unsigned long s, long t) { (void)(s == t); }
void p1121(unsigned long s, long t) { (void)(s + t); }
void p1122(unsigned long s, long t) { (void)(s & t); }
void p1123(unsigned long s, long t) { (void)(s - t); }
void p1124(enum E s) { g_l = s; }
void p1125(enum E s) { long t = s; take_l(t); }
void p1126(enum E s) { take_l(s); }
long p1127(enum E s) { return s; }
void p1128(enum E s, int c) { g_l = c ? s : g_l; }
void p1129(enum E s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1130(enum E s) { g_l += s; }
void p1131(enum E s) { g_l *= s; }
void p1132(enum E s) { g_l -= s; }
void p1133(enum E s) { g_l |= s; }
void p1134(enum E s) { g_l <<= s; }
void p1135(enum E s) { g_l /= s; }
void p1136(enum E s, long t) { (void)(s < t); }
void p1137(enum E s, long t) { (void)(s == t); }
void p1138(enum E s, long t) { (void)(s + t); }
void p1139(enum E s, long t) { (void)(s & t); }
void p1140(enum E s, long t) { (void)(s - t); }
void p1141(float s) { g_l = s; }
void p1142(float s) { long t = s; take_l(t); }
void p1143(float s) { take_l(s); }
long p1144(float s) { return s; }
void p1145(float s, int c) { g_l = c ? s : g_l; }
void p1146(float s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1147(float s) { g_l += s; }
void p1148(float s) { g_l *= s; }
void p1149(float s) { g_l -= s; }
void p1150(float s) { g_l /= s; }
void p1151(float s, long t) { (void)(s < t); }
void p1152(float s, long t) { (void)(s == t); }
void p1153(float s, long t) { (void)(s + t); }
void p1154(float s, long t) { (void)(s - t); }
void p1155(double s) { g_l = s; }
void p1156(double s) { long t = s; take_l(t); }
void p1157(double s) { take_l(s); }
long p1158(double s) { return s; }
void p1159(double s, int c) { g_l = c ? s : g_l; }
void p1160(double s) { long a[2] = { s, 0 }; take_l(a[0]); }
void p1161(double s) { g_l += s; }
void p1162(double s) { g_l *= s; }
void p1163(double s) { g_l -= s; }
void p1164(double s) { g_l /= s; }
void p1165(double s, long t) { (void)(s < t); }
void p1166(double s, long t) { (void)(s == t); }
void p1167(double s, long t) { (void)(s + t); }
void p1168(double s, long t) { (void)(s - t); }
void p1169(_Bool s) { g_ul = s; }
void p1170(_Bool s) { unsigned long t = s; take_ul(t); }
void p1171(_Bool s) { take_ul(s); }
unsigned long p1172(_Bool s) { return s; }
void p1173(_Bool s, int c) { g_ul = c ? s : g_ul; }
void p1174(_Bool s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1175(_Bool s, unsigned long t) { (void)(s < t); }
void p1176(_Bool s, unsigned long t) { (void)(s == t); }
void p1177(_Bool s, unsigned long t) { (void)(s + t); }
void p1178(_Bool s, unsigned long t) { (void)(s & t); }
void p1179(_Bool s, unsigned long t) { (void)(s - t); }
void p1180(char s) { g_ul = s; }
void p1181(char s) { unsigned long t = s; take_ul(t); }
void p1182(char s) { take_ul(s); }
unsigned long p1183(char s) { return s; }
void p1184(char s, int c) { g_ul = c ? s : g_ul; }
void p1185(char s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1186(char s) { g_ul += s; }
void p1187(char s) { g_ul *= s; }
void p1188(char s) { g_ul -= s; }
void p1189(char s) { g_ul |= s; }
void p1190(char s) { g_ul <<= s; }
void p1191(char s) { g_ul /= s; }
void p1192(char s, unsigned long t) { (void)(s < t); }
void p1193(char s, unsigned long t) { (void)(s == t); }
void p1194(char s, unsigned long t) { (void)(s + t); }
void p1195(char s, unsigned long t) { (void)(s & t); }
void p1196(char s, unsigned long t) { (void)(s - t); }
void p1197(unsigned char s) { g_ul = s; }
void p1198(unsigned char s) { unsigned long t = s; take_ul(t); }
void p1199(unsigned char s) { take_ul(s); }
unsigned long p1200(unsigned char s) { return s; }
void p1201(unsigned char s, int c) { g_ul = c ? s : g_ul; }
void p1202(unsigned char s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1203(unsigned char s) { g_ul += s; }
void p1204(unsigned char s) { g_ul *= s; }
void p1205(unsigned char s) { g_ul -= s; }
void p1206(unsigned char s) { g_ul |= s; }
void p1207(unsigned char s) { g_ul <<= s; }
void p1208(unsigned char s) { g_ul /= s; }
void p1209(unsigned char s, unsigned long t) { (void)(s < t); }
void p1210(unsigned char s, unsigned long t) { (void)(s == t); }
void p1211(unsigned char s, unsigned long t) { (void)(s + t); }
void p1212(unsigned char s, unsigned long t) { (void)(s & t); }
void p1213(unsigned char s, unsigned long t) { (void)(s - t); }
void p1214(short s) { g_ul = s; }
void p1215(short s) { unsigned long t = s; take_ul(t); }
void p1216(short s) { take_ul(s); }
unsigned long p1217(short s) { return s; }
void p1218(short s, int c) { g_ul = c ? s : g_ul; }
void p1219(short s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1220(short s) { g_ul += s; }
void p1221(short s) { g_ul *= s; }
void p1222(short s) { g_ul -= s; }
void p1223(short s) { g_ul |= s; }
void p1224(short s) { g_ul <<= s; }
void p1225(short s) { g_ul /= s; }
void p1226(short s, unsigned long t) { (void)(s < t); }
void p1227(short s, unsigned long t) { (void)(s == t); }
void p1228(short s, unsigned long t) { (void)(s + t); }
void p1229(short s, unsigned long t) { (void)(s & t); }
void p1230(short s, unsigned long t) { (void)(s - t); }
void p1231(int s) { g_ul = s; }
void p1232(int s) { unsigned long t = s; take_ul(t); }
void p1233(int s) { take_ul(s); }
unsigned long p1234(int s) { return s; }
void p1235(int s, int c) { g_ul = c ? s : g_ul; }
void p1236(int s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1237(int s) { g_ul += s; }
void p1238(int s) { g_ul *= s; }
void p1239(int s) { g_ul -= s; }
void p1240(int s) { g_ul |= s; }
void p1241(int s) { g_ul <<= s; }
void p1242(int s) { g_ul /= s; }
void p1243(int s, unsigned long t) { (void)(s < t); }
void p1244(int s, unsigned long t) { (void)(s == t); }
void p1245(int s, unsigned long t) { (void)(s + t); }
void p1246(int s, unsigned long t) { (void)(s & t); }
void p1247(int s, unsigned long t) { (void)(s - t); }
void p1248(unsigned s) { g_ul = s; }
void p1249(unsigned s) { unsigned long t = s; take_ul(t); }
void p1250(unsigned s) { take_ul(s); }
unsigned long p1251(unsigned s) { return s; }
void p1252(unsigned s, int c) { g_ul = c ? s : g_ul; }
void p1253(unsigned s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1254(unsigned s) { g_ul += s; }
void p1255(unsigned s) { g_ul *= s; }
void p1256(unsigned s) { g_ul -= s; }
void p1257(unsigned s) { g_ul |= s; }
void p1258(unsigned s) { g_ul <<= s; }
void p1259(unsigned s) { g_ul /= s; }
void p1260(unsigned s, unsigned long t) { (void)(s < t); }
void p1261(unsigned s, unsigned long t) { (void)(s == t); }
void p1262(unsigned s, unsigned long t) { (void)(s + t); }
void p1263(unsigned s, unsigned long t) { (void)(s & t); }
void p1264(unsigned s, unsigned long t) { (void)(s - t); }
void p1265(long s) { g_ul = s; }
void p1266(long s) { unsigned long t = s; take_ul(t); }
void p1267(long s) { take_ul(s); }
unsigned long p1268(long s) { return s; }
void p1269(long s, int c) { g_ul = c ? s : g_ul; }
void p1270(long s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1271(long s) { g_ul += s; }
void p1272(long s) { g_ul *= s; }
void p1273(long s) { g_ul -= s; }
void p1274(long s) { g_ul |= s; }
void p1275(long s) { g_ul <<= s; }
void p1276(long s) { g_ul /= s; }
void p1277(long s, unsigned long t) { (void)(s < t); }
void p1278(long s, unsigned long t) { (void)(s == t); }
void p1279(long s, unsigned long t) { (void)(s + t); }
void p1280(long s, unsigned long t) { (void)(s & t); }
void p1281(long s, unsigned long t) { (void)(s - t); }
void p1282(unsigned long s) { g_ul = s; }
void p1283(unsigned long s) { unsigned long t = s; take_ul(t); }
void p1284(unsigned long s) { take_ul(s); }
unsigned long p1285(unsigned long s) { return s; }
void p1286(unsigned long s, int c) { g_ul = c ? s : g_ul; }
void p1287(unsigned long s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1288(unsigned long s) { g_ul += s; }
void p1289(unsigned long s) { g_ul *= s; }
void p1290(unsigned long s) { g_ul -= s; }
void p1291(unsigned long s) { g_ul |= s; }
void p1292(unsigned long s) { g_ul <<= s; }
void p1293(unsigned long s) { g_ul /= s; }
void p1294(unsigned long s, unsigned long t) { (void)(s < t); }
void p1295(unsigned long s, unsigned long t) { (void)(s == t); }
void p1296(unsigned long s, unsigned long t) { (void)(s + t); }
void p1297(unsigned long s, unsigned long t) { (void)(s & t); }
void p1298(unsigned long s, unsigned long t) { (void)(s - t); }
void p1299(enum E s) { g_ul = s; }
void p1300(enum E s) { unsigned long t = s; take_ul(t); }
void p1301(enum E s) { take_ul(s); }
unsigned long p1302(enum E s) { return s; }
void p1303(enum E s, int c) { g_ul = c ? s : g_ul; }
void p1304(enum E s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1305(enum E s) { g_ul += s; }
void p1306(enum E s) { g_ul *= s; }
void p1307(enum E s) { g_ul -= s; }
void p1308(enum E s) { g_ul |= s; }
void p1309(enum E s) { g_ul <<= s; }
void p1310(enum E s) { g_ul /= s; }
void p1311(enum E s, unsigned long t) { (void)(s < t); }
void p1312(enum E s, unsigned long t) { (void)(s == t); }
void p1313(enum E s, unsigned long t) { (void)(s + t); }
void p1314(enum E s, unsigned long t) { (void)(s & t); }
void p1315(enum E s, unsigned long t) { (void)(s - t); }
void p1316(float s) { g_ul = s; }
void p1317(float s) { unsigned long t = s; take_ul(t); }
void p1318(float s) { take_ul(s); }
unsigned long p1319(float s) { return s; }
void p1320(float s, int c) { g_ul = c ? s : g_ul; }
void p1321(float s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1322(float s) { g_ul += s; }
void p1323(float s) { g_ul *= s; }
void p1324(float s) { g_ul -= s; }
void p1325(float s) { g_ul /= s; }
void p1326(float s, unsigned long t) { (void)(s < t); }
void p1327(float s, unsigned long t) { (void)(s == t); }
void p1328(float s, unsigned long t) { (void)(s + t); }
void p1329(float s, unsigned long t) { (void)(s - t); }
void p1330(double s) { g_ul = s; }
void p1331(double s) { unsigned long t = s; take_ul(t); }
void p1332(double s) { take_ul(s); }
unsigned long p1333(double s) { return s; }
void p1334(double s, int c) { g_ul = c ? s : g_ul; }
void p1335(double s) { unsigned long a[2] = { s, 0 }; take_ul(a[0]); }
void p1336(double s) { g_ul += s; }
void p1337(double s) { g_ul *= s; }
void p1338(double s) { g_ul -= s; }
void p1339(double s) { g_ul /= s; }
void p1340(double s, unsigned long t) { (void)(s < t); }
void p1341(double s, unsigned long t) { (void)(s == t); }
void p1342(double s, unsigned long t) { (void)(s + t); }
void p1343(double s, unsigned long t) { (void)(s - t); }
void p1344(_Bool s) { g_e = s; }
void p1345(_Bool s) { enum E t = s; take_e(t); }
void p1346(_Bool s) { take_e(s); }
enum E p1347(_Bool s) { return s; }
void p1348(_Bool s, int c) { g_e = c ? s : g_e; }
void p1349(_Bool s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1350(_Bool s, enum E t) { (void)(s < t); }
void p1351(_Bool s, enum E t) { (void)(s == t); }
void p1352(_Bool s, enum E t) { (void)(s + t); }
void p1353(_Bool s, enum E t) { (void)(s & t); }
void p1354(_Bool s, enum E t) { (void)(s - t); }
void p1355(char s) { g_e = s; }
void p1356(char s) { enum E t = s; take_e(t); }
void p1357(char s) { take_e(s); }
enum E p1358(char s) { return s; }
void p1359(char s, int c) { g_e = c ? s : g_e; }
void p1360(char s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1361(char s) { g_e += s; }
void p1362(char s) { g_e *= s; }
void p1363(char s) { g_e -= s; }
void p1364(char s) { g_e |= s; }
void p1365(char s) { g_e <<= s; }
void p1366(char s) { g_e /= s; }
void p1367(char s, enum E t) { (void)(s < t); }
void p1368(char s, enum E t) { (void)(s == t); }
void p1369(char s, enum E t) { (void)(s + t); }
void p1370(char s, enum E t) { (void)(s & t); }
void p1371(char s, enum E t) { (void)(s - t); }
void p1372(unsigned char s) { g_e = s; }
void p1373(unsigned char s) { enum E t = s; take_e(t); }
void p1374(unsigned char s) { take_e(s); }
enum E p1375(unsigned char s) { return s; }
void p1376(unsigned char s, int c) { g_e = c ? s : g_e; }
void p1377(unsigned char s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1378(unsigned char s) { g_e += s; }
void p1379(unsigned char s) { g_e *= s; }
void p1380(unsigned char s) { g_e -= s; }
void p1381(unsigned char s) { g_e |= s; }
void p1382(unsigned char s) { g_e <<= s; }
void p1383(unsigned char s) { g_e /= s; }
void p1384(unsigned char s, enum E t) { (void)(s < t); }
void p1385(unsigned char s, enum E t) { (void)(s == t); }
void p1386(unsigned char s, enum E t) { (void)(s + t); }
void p1387(unsigned char s, enum E t) { (void)(s & t); }
void p1388(unsigned char s, enum E t) { (void)(s - t); }
void p1389(short s) { g_e = s; }
void p1390(short s) { enum E t = s; take_e(t); }
void p1391(short s) { take_e(s); }
enum E p1392(short s) { return s; }
void p1393(short s, int c) { g_e = c ? s : g_e; }
void p1394(short s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1395(short s) { g_e += s; }
void p1396(short s) { g_e *= s; }
void p1397(short s) { g_e -= s; }
void p1398(short s) { g_e |= s; }
void p1399(short s) { g_e <<= s; }
void p1400(short s) { g_e /= s; }
void p1401(short s, enum E t) { (void)(s < t); }
void p1402(short s, enum E t) { (void)(s == t); }
void p1403(short s, enum E t) { (void)(s + t); }
void p1404(short s, enum E t) { (void)(s & t); }
void p1405(short s, enum E t) { (void)(s - t); }
void p1406(int s) { g_e = s; }
void p1407(int s) { enum E t = s; take_e(t); }
void p1408(int s) { take_e(s); }
enum E p1409(int s) { return s; }
void p1410(int s, int c) { g_e = c ? s : g_e; }
void p1411(int s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1412(int s) { g_e += s; }
void p1413(int s) { g_e *= s; }
void p1414(int s) { g_e -= s; }
void p1415(int s) { g_e |= s; }
void p1416(int s) { g_e <<= s; }
void p1417(int s) { g_e /= s; }
void p1418(int s, enum E t) { (void)(s < t); }
void p1419(int s, enum E t) { (void)(s == t); }
void p1420(int s, enum E t) { (void)(s + t); }
void p1421(int s, enum E t) { (void)(s & t); }
void p1422(int s, enum E t) { (void)(s - t); }
void p1423(unsigned s) { g_e = s; }
void p1424(unsigned s) { enum E t = s; take_e(t); }
void p1425(unsigned s) { take_e(s); }
enum E p1426(unsigned s) { return s; }
void p1427(unsigned s, int c) { g_e = c ? s : g_e; }
void p1428(unsigned s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1429(unsigned s) { g_e += s; }
void p1430(unsigned s) { g_e *= s; }
void p1431(unsigned s) { g_e -= s; }
void p1432(unsigned s) { g_e |= s; }
void p1433(unsigned s) { g_e <<= s; }
void p1434(unsigned s) { g_e /= s; }
void p1435(unsigned s, enum E t) { (void)(s < t); }
void p1436(unsigned s, enum E t) { (void)(s == t); }
void p1437(unsigned s, enum E t) { (void)(s + t); }
void p1438(unsigned s, enum E t) { (void)(s & t); }
void p1439(unsigned s, enum E t) { (void)(s - t); }
void p1440(long s) { g_e = s; }
void p1441(long s) { enum E t = s; take_e(t); }
void p1442(long s) { take_e(s); }
enum E p1443(long s) { return s; }
void p1444(long s, int c) { g_e = c ? s : g_e; }
void p1445(long s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1446(long s) { g_e += s; }
void p1447(long s) { g_e *= s; }
void p1448(long s) { g_e -= s; }
void p1449(long s) { g_e |= s; }
void p1450(long s) { g_e <<= s; }
void p1451(long s) { g_e /= s; }
void p1452(long s, enum E t) { (void)(s < t); }
void p1453(long s, enum E t) { (void)(s == t); }
void p1454(long s, enum E t) { (void)(s + t); }
void p1455(long s, enum E t) { (void)(s & t); }
void p1456(long s, enum E t) { (void)(s - t); }
void p1457(unsigned long s) { g_e = s; }
void p1458(unsigned long s) { enum E t = s; take_e(t); }
void p1459(unsigned long s) { take_e(s); }
enum E p1460(unsigned long s) { return s; }
void p1461(unsigned long s, int c) { g_e = c ? s : g_e; }
void p1462(unsigned long s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1463(unsigned long s) { g_e += s; }
void p1464(unsigned long s) { g_e *= s; }
void p1465(unsigned long s) { g_e -= s; }
void p1466(unsigned long s) { g_e |= s; }
void p1467(unsigned long s) { g_e <<= s; }
void p1468(unsigned long s) { g_e /= s; }
void p1469(unsigned long s, enum E t) { (void)(s < t); }
void p1470(unsigned long s, enum E t) { (void)(s == t); }
void p1471(unsigned long s, enum E t) { (void)(s + t); }
void p1472(unsigned long s, enum E t) { (void)(s & t); }
void p1473(unsigned long s, enum E t) { (void)(s - t); }
void p1474(enum E s) { g_e = s; }
void p1475(enum E s) { enum E t = s; take_e(t); }
void p1476(enum E s) { take_e(s); }
enum E p1477(enum E s) { return s; }
void p1478(enum E s, int c) { g_e = c ? s : g_e; }
void p1479(enum E s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1480(enum E s) { g_e += s; }
void p1481(enum E s) { g_e *= s; }
void p1482(enum E s) { g_e -= s; }
void p1483(enum E s) { g_e |= s; }
void p1484(enum E s) { g_e <<= s; }
void p1485(enum E s) { g_e /= s; }
void p1486(enum E s, enum E t) { (void)(s < t); }
void p1487(enum E s, enum E t) { (void)(s == t); }
void p1488(enum E s, enum E t) { (void)(s + t); }
void p1489(enum E s, enum E t) { (void)(s & t); }
void p1490(enum E s, enum E t) { (void)(s - t); }
void p1491(float s) { g_e = s; }
void p1492(float s) { enum E t = s; take_e(t); }
void p1493(float s) { take_e(s); }
enum E p1494(float s) { return s; }
void p1495(float s, int c) { g_e = c ? s : g_e; }
void p1496(float s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1497(float s) { g_e += s; }
void p1498(float s) { g_e *= s; }
void p1499(float s) { g_e -= s; }
void p1500(float s) { g_e /= s; }
void p1501(float s, enum E t) { (void)(s < t); }
void p1502(float s, enum E t) { (void)(s == t); }
void p1503(float s, enum E t) { (void)(s + t); }
void p1504(float s, enum E t) { (void)(s - t); }
void p1505(double s) { g_e = s; }
void p1506(double s) { enum E t = s; take_e(t); }
void p1507(double s) { take_e(s); }
enum E p1508(double s) { return s; }
void p1509(double s, int c) { g_e = c ? s : g_e; }
void p1510(double s) { enum E a[2] = { s, 0 }; take_e(a[0]); }
void p1511(double s) { g_e += s; }
void p1512(double s) { g_e *= s; }
void p1513(double s) { g_e -= s; }
void p1514(double s) { g_e /= s; }
void p1515(double s, enum E t) { (void)(s < t); }
void p1516(double s, enum E t) { (void)(s == t); }
void p1517(double s, enum E t) { (void)(s + t); }
void p1518(double s, enum E t) { (void)(s - t); }
void p1519(_Bool s) { g_f = s; }
void p1520(_Bool s) { float t = s; take_f(t); }
void p1521(_Bool s) { take_f(s); }
float p1522(_Bool s) { return s; }
void p1523(_Bool s, int c) { g_f = c ? s : g_f; }
void p1524(_Bool s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1525(_Bool s, float t) { (void)(s < t); }
void p1526(_Bool s, float t) { (void)(s == t); }
void p1527(_Bool s, float t) { (void)(s + t); }
void p1528(_Bool s, float t) { (void)(s - t); }
void p1529(char s) { g_f = s; }
void p1530(char s) { float t = s; take_f(t); }
void p1531(char s) { take_f(s); }
float p1532(char s) { return s; }
void p1533(char s, int c) { g_f = c ? s : g_f; }
void p1534(char s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1535(char s) { g_f += s; }
void p1536(char s) { g_f *= s; }
void p1537(char s) { g_f -= s; }
void p1538(char s) { g_f /= s; }
void p1539(char s, float t) { (void)(s < t); }
void p1540(char s, float t) { (void)(s == t); }
void p1541(char s, float t) { (void)(s + t); }
void p1542(char s, float t) { (void)(s - t); }
void p1543(unsigned char s) { g_f = s; }
void p1544(unsigned char s) { float t = s; take_f(t); }
void p1545(unsigned char s) { take_f(s); }
float p1546(unsigned char s) { return s; }
void p1547(unsigned char s, int c) { g_f = c ? s : g_f; }
void p1548(unsigned char s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1549(unsigned char s) { g_f += s; }
void p1550(unsigned char s) { g_f *= s; }
void p1551(unsigned char s) { g_f -= s; }
void p1552(unsigned char s) { g_f /= s; }
void p1553(unsigned char s, float t) { (void)(s < t); }
void p1554(unsigned char s, float t) { (void)(s == t); }
void p1555(unsigned char s, float t) { (void)(s + t); }
void p1556(unsigned char s, float t) { (void)(s - t); }
void p1557(short s) { g_f = s; }
void p1558(short s) { float t = s; take_f(t); }
void p1559(short s) { take_f(s); }
float p1560(short s) { return s; }
void p1561(short s, int c) { g_f = c ? s : g_f; }
void p1562(short s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1563(short s) { g_f += s; }
void p1564(short s) { g_f *= s; }
void p1565(short s) { g_f -= s; }
void p1566(short s) { g_f /= s; }
void p1567(short s, float t) { (void)(s < t); }
void p1568(short s, float t) { (void)(s == t); }
void p1569(short s, float t) { (void)(s + t); }
void p1570(short s, float t) { (void)(s - t); }
void p1571(int s) { g_f = s; }
void p1572(int s) { float t = s; take_f(t); }
void p1573(int s) { take_f(s); }
float p1574(int s) { return s; }
void p1575(int s, int c) { g_f = c ? s : g_f; }
void p1576(int s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1577(int s) { g_f += s; }
void p1578(int s) { g_f *= s; }
void p1579(int s) { g_f -= s; }
void p1580(int s) { g_f /= s; }
void p1581(int s, float t) { (void)(s < t); }
void p1582(int s, float t) { (void)(s == t); }
void p1583(int s, float t) { (void)(s + t); }
void p1584(int s, float t) { (void)(s - t); }
void p1585(unsigned s) { g_f = s; }
void p1586(unsigned s) { float t = s; take_f(t); }
void p1587(unsigned s) { take_f(s); }
float p1588(unsigned s) { return s; }
void p1589(unsigned s, int c) { g_f = c ? s : g_f; }
void p1590(unsigned s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1591(unsigned s) { g_f += s; }
void p1592(unsigned s) { g_f *= s; }
void p1593(unsigned s) { g_f -= s; }
void p1594(unsigned s) { g_f /= s; }
void p1595(unsigned s, float t) { (void)(s < t); }
void p1596(unsigned s, float t) { (void)(s == t); }
void p1597(unsigned s, float t) { (void)(s + t); }
void p1598(unsigned s, float t) { (void)(s - t); }
void p1599(long s) { g_f = s; }
void p1600(long s) { float t = s; take_f(t); }
void p1601(long s) { take_f(s); }
float p1602(long s) { return s; }
void p1603(long s, int c) { g_f = c ? s : g_f; }
void p1604(long s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1605(long s) { g_f += s; }
void p1606(long s) { g_f *= s; }
void p1607(long s) { g_f -= s; }
void p1608(long s) { g_f /= s; }
void p1609(long s, float t) { (void)(s < t); }
void p1610(long s, float t) { (void)(s == t); }
void p1611(long s, float t) { (void)(s + t); }
void p1612(long s, float t) { (void)(s - t); }
void p1613(unsigned long s) { g_f = s; }
void p1614(unsigned long s) { float t = s; take_f(t); }
void p1615(unsigned long s) { take_f(s); }
float p1616(unsigned long s) { return s; }
void p1617(unsigned long s, int c) { g_f = c ? s : g_f; }
void p1618(unsigned long s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1619(unsigned long s) { g_f += s; }
void p1620(unsigned long s) { g_f *= s; }
void p1621(unsigned long s) { g_f -= s; }
void p1622(unsigned long s) { g_f /= s; }
void p1623(unsigned long s, float t) { (void)(s < t); }
void p1624(unsigned long s, float t) { (void)(s == t); }
void p1625(unsigned long s, float t) { (void)(s + t); }
void p1626(unsigned long s, float t) { (void)(s - t); }
void p1627(enum E s) { g_f = s; }
void p1628(enum E s) { float t = s; take_f(t); }
void p1629(enum E s) { take_f(s); }
float p1630(enum E s) { return s; }
void p1631(enum E s, int c) { g_f = c ? s : g_f; }
void p1632(enum E s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1633(enum E s) { g_f += s; }
void p1634(enum E s) { g_f *= s; }
void p1635(enum E s) { g_f -= s; }
void p1636(enum E s) { g_f /= s; }
void p1637(enum E s, float t) { (void)(s < t); }
void p1638(enum E s, float t) { (void)(s == t); }
void p1639(enum E s, float t) { (void)(s + t); }
void p1640(enum E s, float t) { (void)(s - t); }
void p1641(float s) { g_f = s; }
void p1642(float s) { float t = s; take_f(t); }
void p1643(float s) { take_f(s); }
float p1644(float s) { return s; }
void p1645(float s, int c) { g_f = c ? s : g_f; }
void p1646(float s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1647(float s) { g_f += s; }
void p1648(float s) { g_f *= s; }
void p1649(float s) { g_f -= s; }
void p1650(float s) { g_f /= s; }
void p1651(float s, float t) { (void)(s < t); }
void p1652(float s, float t) { (void)(s == t); }
void p1653(float s, float t) { (void)(s + t); }
void p1654(float s, float t) { (void)(s - t); }
void p1655(double s) { g_f = s; }
void p1656(double s) { float t = s; take_f(t); }
void p1657(double s) { take_f(s); }
float p1658(double s) { return s; }
void p1659(double s, int c) { g_f = c ? s : g_f; }
void p1660(double s) { float a[2] = { s, 0 }; take_f(a[0]); }
void p1661(double s) { g_f += s; }
void p1662(double s) { g_f *= s; }
void p1663(double s) { g_f -= s; }
void p1664(double s) { g_f /= s; }
void p1665(double s, float t) { (void)(s < t); }
void p1666(double s, float t) { (void)(s == t); }
void p1667(double s, float t) { (void)(s + t); }
void p1668(double s, float t) { (void)(s - t); }
void p1669(_Bool s) { g_d = s; }
void p1670(_Bool s) { double t = s; take_d(t); }
void p1671(_Bool s) { take_d(s); }
double p1672(_Bool s) { return s; }
void p1673(_Bool s, int c) { g_d = c ? s : g_d; }
void p1674(_Bool s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1675(_Bool s, double t) { (void)(s < t); }
void p1676(_Bool s, double t) { (void)(s == t); }
void p1677(_Bool s, double t) { (void)(s + t); }
void p1678(_Bool s, double t) { (void)(s - t); }
void p1679(char s) { g_d = s; }
void p1680(char s) { double t = s; take_d(t); }
void p1681(char s) { take_d(s); }
double p1682(char s) { return s; }
void p1683(char s, int c) { g_d = c ? s : g_d; }
void p1684(char s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1685(char s) { g_d += s; }
void p1686(char s) { g_d *= s; }
void p1687(char s) { g_d -= s; }
void p1688(char s) { g_d /= s; }
void p1689(char s, double t) { (void)(s < t); }
void p1690(char s, double t) { (void)(s == t); }
void p1691(char s, double t) { (void)(s + t); }
void p1692(char s, double t) { (void)(s - t); }
void p1693(unsigned char s) { g_d = s; }
void p1694(unsigned char s) { double t = s; take_d(t); }
void p1695(unsigned char s) { take_d(s); }
double p1696(unsigned char s) { return s; }
void p1697(unsigned char s, int c) { g_d = c ? s : g_d; }
void p1698(unsigned char s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1699(unsigned char s) { g_d += s; }
void p1700(unsigned char s) { g_d *= s; }
void p1701(unsigned char s) { g_d -= s; }
void p1702(unsigned char s) { g_d /= s; }
void p1703(unsigned char s, double t) { (void)(s < t); }
void p1704(unsigned char s, double t) { (void)(s == t); }
void p1705(unsigned char s, double t) { (void)(s + t); }
void p1706(unsigned char s, double t) { (void)(s - t); }
void p1707(short s) { g_d = s; }
void p1708(short s) { double t = s; take_d(t); }
void p1709(short s) { take_d(s); }
double p1710(short s) { return s; }
void p1711(short s, int c) { g_d = c ? s : g_d; }
void p1712(short s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1713(short s) { g_d += s; }
void p1714(short s) { g_d *= s; }
void p1715(short s) { g_d -= s; }
void p1716(short s) { g_d /= s; }
void p1717(short s, double t) { (void)(s < t); }
void p1718(short s, double t) { (void)(s == t); }
void p1719(short s, double t) { (void)(s + t); }
void p1720(short s, double t) { (void)(s - t); }
void p1721(int s) { g_d = s; }
void p1722(int s) { double t = s; take_d(t); }
void p1723(int s) { take_d(s); }
double p1724(int s) { return s; }
void p1725(int s, int c) { g_d = c ? s : g_d; }
void p1726(int s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1727(int s) { g_d += s; }
void p1728(int s) { g_d *= s; }
void p1729(int s) { g_d -= s; }
void p1730(int s) { g_d /= s; }
void p1731(int s, double t) { (void)(s < t); }
void p1732(int s, double t) { (void)(s == t); }
void p1733(int s, double t) { (void)(s + t); }
void p1734(int s, double t) { (void)(s - t); }
void p1735(unsigned s) { g_d = s; }
void p1736(unsigned s) { double t = s; take_d(t); }
void p1737(unsigned s) { take_d(s); }
double p1738(unsigned s) { return s; }
void p1739(unsigned s, int c) { g_d = c ? s : g_d; }
void p1740(unsigned s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1741(unsigned s) { g_d += s; }
void p1742(unsigned s) { g_d *= s; }
void p1743(unsigned s) { g_d -= s; }
void p1744(unsigned s) { g_d /= s; }
void p1745(unsigned s, double t) { (void)(s < t); }
void p1746(unsigned s, double t) { (void)(s == t); }
void p1747(unsigned s, double t) { (void)(s + t); }
void p1748(unsigned s, double t) { (void)(s - t); }
void p1749(long s) { g_d = s; }
void p1750(long s) { double t = s; take_d(t); }
void p1751(long s) { take_d(s); }
double p1752(long s) { return s; }
void p1753(long s, int c) { g_d = c ? s : g_d; }
void p1754(long s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1755(long s) { g_d += s; }
void p1756(long s) { g_d *= s; }
void p1757(long s) { g_d -= s; }
void p1758(long s) { g_d /= s; }
void p1759(long s, double t) { (void)(s < t); }
void p1760(long s, double t) { (void)(s == t); }
void p1761(long s, double t) { (void)(s + t); }
void p1762(long s, double t) { (void)(s - t); }
void p1763(unsigned long s) { g_d = s; }
void p1764(unsigned long s) { double t = s; take_d(t); }
void p1765(unsigned long s) { take_d(s); }
double p1766(unsigned long s) { return s; }
void p1767(unsigned long s, int c) { g_d = c ? s : g_d; }
void p1768(unsigned long s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1769(unsigned long s) { g_d += s; }
void p1770(unsigned long s) { g_d *= s; }
void p1771(unsigned long s) { g_d -= s; }
void p1772(unsigned long s) { g_d /= s; }
void p1773(unsigned long s, double t) { (void)(s < t); }
void p1774(unsigned long s, double t) { (void)(s == t); }
void p1775(unsigned long s, double t) { (void)(s + t); }
void p1776(unsigned long s, double t) { (void)(s - t); }
void p1777(enum E s) { g_d = s; }
void p1778(enum E s) { double t = s; take_d(t); }
void p1779(enum E s) { take_d(s); }
double p1780(enum E s) { return s; }
void p1781(enum E s, int c) { g_d = c ? s : g_d; }
void p1782(enum E s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1783(enum E s) { g_d += s; }
void p1784(enum E s) { g_d *= s; }
void p1785(enum E s) { g_d -= s; }
void p1786(enum E s) { g_d /= s; }
void p1787(enum E s, double t) { (void)(s < t); }
void p1788(enum E s, double t) { (void)(s == t); }
void p1789(enum E s, double t) { (void)(s + t); }
void p1790(enum E s, double t) { (void)(s - t); }
void p1791(float s) { g_d = s; }
void p1792(float s) { double t = s; take_d(t); }
void p1793(float s) { take_d(s); }
double p1794(float s) { return s; }
void p1795(float s, int c) { g_d = c ? s : g_d; }
void p1796(float s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1797(float s) { g_d += s; }
void p1798(float s) { g_d *= s; }
void p1799(float s) { g_d -= s; }
void p1800(float s) { g_d /= s; }
void p1801(float s, double t) { (void)(s < t); }
void p1802(float s, double t) { (void)(s == t); }
void p1803(float s, double t) { (void)(s + t); }
void p1804(float s, double t) { (void)(s - t); }
void p1805(double s) { g_d = s; }
void p1806(double s) { double t = s; take_d(t); }
void p1807(double s) { take_d(s); }
double p1808(double s) { return s; }
void p1809(double s, int c) { g_d = c ? s : g_d; }
void p1810(double s) { double a[2] = { s, 0 }; take_d(a[0]); }
void p1811(double s) { g_d += s; }
void p1812(double s) { g_d *= s; }
void p1813(double s) { g_d -= s; }
void p1814(double s) { g_d /= s; }
void p1815(double s, double t) { (void)(s < t); }
void p1816(double s, double t) { (void)(s == t); }
void p1817(double s, double t) { (void)(s + t); }
void p1818(double s, double t) { (void)(s - t); }
