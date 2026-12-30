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
void p5371(_Bool s) { gbits.u3 = s; }
void p5372(_Bool s) { gbits.u3 = s & 7; }
void p5373(_Bool s) { gbits.s5 = s; }
void p5374(_Bool s) { gbits.s5 = s & 7; }
void p5375(_Bool s) { gbits.u31 = s; }
void p5376(_Bool s) { gbits.u31 = s & 7; }
void p5377(_Bool s) { gbits.b1 = s; }
void p5378(_Bool s) { gbits.b1 = s & 7; }
void p5379(_Bool s) { gbits.l40 = s; }
void p5380(_Bool s) { gbits.l40 = s & 7; }
int p5381(_Bool s) { return garr[s]; }
int p5382(int x, _Bool s) { return x << s; }
void p5383(_Bool s) { take_old(s); }
int p5384(_Bool s) { return s ? 1 : 0; }
int p5385(_Bool s) { return s && 1; }
void p5386(char s) { gbits.u3 = s; }
void p5387(char s) { gbits.u3 = s & 7; }
void p5388(char s) { gbits.s5 = s; }
void p5389(char s) { gbits.s5 = s & 7; }
void p5390(char s) { gbits.u31 = s; }
void p5391(char s) { gbits.u31 = s & 7; }
void p5392(char s) { gbits.b1 = s; }
void p5393(char s) { gbits.b1 = s & 7; }
void p5394(char s) { gbits.l40 = s; }
void p5395(char s) { gbits.l40 = s & 7; }
int p5396(char s) { return garr[s]; }
int p5397(int x, char s) { return x << s; }
void p5398(char s) { take_old(s); }
int p5399(char s) { return s ? 1 : 0; }
int p5400(char s) { return s && 1; }
void p5401(unsigned char s) { gbits.u3 = s; }
void p5402(unsigned char s) { gbits.u3 = s & 7; }
void p5403(unsigned char s) { gbits.s5 = s; }
void p5404(unsigned char s) { gbits.s5 = s & 7; }
void p5405(unsigned char s) { gbits.u31 = s; }
void p5406(unsigned char s) { gbits.u31 = s & 7; }
void p5407(unsigned char s) { gbits.b1 = s; }
void p5408(unsigned char s) { gbits.b1 = s & 7; }
void p5409(unsigned char s) { gbits.l40 = s; }
void p5410(unsigned char s) { gbits.l40 = s & 7; }
int p5411(unsigned char s) { return garr[s]; }
int p5412(int x, unsigned char s) { return x << s; }
void p5413(unsigned char s) { take_old(s); }
int p5414(unsigned char s) { return s ? 1 : 0; }
int p5415(unsigned char s) { return s && 1; }
void p5416(short s) { gbits.u3 = s; }
void p5417(short s) { gbits.u3 = s & 7; }
void p5418(short s) { gbits.s5 = s; }
void p5419(short s) { gbits.s5 = s & 7; }
void p5420(short s) { gbits.u31 = s; }
void p5421(short s) { gbits.u31 = s & 7; }
void p5422(short s) { gbits.b1 = s; }
void p5423(short s) { gbits.b1 = s & 7; }
void p5424(short s) { gbits.l40 = s; }
void p5425(short s) { gbits.l40 = s & 7; }
int p5426(short s) { return garr[s]; }
int p5427(int x, short s) { return x << s; }
void p5428(short s) { take_old(s); }
int p5429(short s) { return s ? 1 : 0; }
int p5430(short s) { return s && 1; }
void p5431(int s) { gbits.u3 = s; }
void p5432(int s) { gbits.u3 = s & 7; }
void p5433(int s) { gbits.s5 = s; }
void p5434(int s) { gbits.s5 = s & 7; }
void p5435(int s) { gbits.u31 = s; }
void p5436(int s) { gbits.u31 = s & 7; }
void p5437(int s) { gbits.b1 = s; }
void p5438(int s) { gbits.b1 = s & 7; }
void p5439(int s) { gbits.l40 = s; }
void p5440(int s) { gbits.l40 = s & 7; }
int p5441(int s) { return garr[s]; }
int p5442(int x, int s) { return x << s; }
void p5443(int s) { take_old(s); }
int p5444(int s) { return s ? 1 : 0; }
int p5445(int s) { return s && 1; }
void p5446(unsigned s) { gbits.u3 = s; }
void p5447(unsigned s) { gbits.u3 = s & 7; }
void p5448(unsigned s) { gbits.s5 = s; }
void p5449(unsigned s) { gbits.s5 = s & 7; }
void p5450(unsigned s) { gbits.u31 = s; }
void p5451(unsigned s) { gbits.u31 = s & 7; }
void p5452(unsigned s) { gbits.b1 = s; }
void p5453(unsigned s) { gbits.b1 = s & 7; }
void p5454(unsigned s) { gbits.l40 = s; }
void p5455(unsigned s) { gbits.l40 = s & 7; }
int p5456(unsigned s) { return garr[s]; }
int p5457(int x, unsigned s) { return x << s; }
void p5458(unsigned s) { take_old(s); }
int p5459(unsigned s) { return s ? 1 : 0; }
int p5460(unsigned s) { return s && 1; }
void p5461(long s) { gbits.u3 = s; }
void p5462(long s) { gbits.u3 = s & 7; }
void p5463(long s) { gbits.s5 = s; }
void p5464(long s) { gbits.s5 = s & 7; }
void p5465(long s) { gbits.u31 = s; }
void p5466(long s) { gbits.u31 = s & 7; }
void p5467(long s) { gbits.b1 = s; }
void p5468(long s) { gbits.b1 = s & 7; }
void p5469(long s) { gbits.l40 = s; }
void p5470(long s) { gbits.l40 = s & 7; }
int p5471(long s) { return garr[s]; }
int p5472(int x, long s) { return x << s; }
void p5473(long s) { take_old(s); }
int p5474(long s) { return s ? 1 : 0; }
int p5475(long s) { return s && 1; }
void p5476(unsigned long s) { gbits.u3 = s; }
void p5477(unsigned long s) { gbits.u3 = s & 7; }
void p5478(unsigned long s) { gbits.s5 = s; }
void p5479(unsigned long s) { gbits.s5 = s & 7; }
void p5480(unsigned long s) { gbits.u31 = s; }
void p5481(unsigned long s) { gbits.u31 = s & 7; }
void p5482(unsigned long s) { gbits.b1 = s; }
void p5483(unsigned long s) { gbits.b1 = s & 7; }
void p5484(unsigned long s) { gbits.l40 = s; }
void p5485(unsigned long s) { gbits.l40 = s & 7; }
int p5486(unsigned long s) { return garr[s]; }
int p5487(int x, unsigned long s) { return x << s; }
void p5488(unsigned long s) { take_old(s); }
int p5489(unsigned long s) { return s ? 1 : 0; }
int p5490(unsigned long s) { return s && 1; }
void p5491(enum E s) { gbits.u3 = s; }
void p5492(enum E s) { gbits.u3 = s & 7; }
void p5493(enum E s) { gbits.s5 = s; }
void p5494(enum E s) { gbits.s5 = s & 7; }
void p5495(enum E s) { gbits.u31 = s; }
void p5496(enum E s) { gbits.u31 = s & 7; }
void p5497(enum E s) { gbits.b1 = s; }
void p5498(enum E s) { gbits.b1 = s & 7; }
void p5499(enum E s) { gbits.l40 = s; }
void p5500(enum E s) { gbits.l40 = s & 7; }
int p5501(enum E s) { return garr[s]; }
int p5502(int x, enum E s) { return x << s; }
void p5503(enum E s) { take_old(s); }
int p5504(enum E s) { return s ? 1 : 0; }
int p5505(enum E s) { return s && 1; }
void p5506(float s) { gbits.u3 = s; }
void p5507(float s) { gbits.s5 = s; }
void p5508(float s) { gbits.u31 = s; }
void p5509(float s) { gbits.b1 = s; }
void p5510(float s) { gbits.l40 = s; }
void p5511(float s) { take_old(s); }
int p5512(float s) { return s ? 1 : 0; }
int p5513(float s) { return s && 1; }
void p5514(double s) { gbits.u3 = s; }
void p5515(double s) { gbits.s5 = s; }
void p5516(double s) { gbits.u31 = s; }
void p5517(double s) { gbits.b1 = s; }
void p5518(double s) { gbits.l40 = s; }
void p5519(double s) { take_old(s); }
int p5520(double s) { return s ? 1 : 0; }
int p5521(double s) { return s && 1; }
void p5522(void) { gbits.u3 = 0; }
void p5523(void) { gbits.u3 = 1; }
void p5524(void) { gbits.u3 = 7; }
void p5525(void) { gbits.u3 = 8; }
void p5526(void) { gbits.u3 = -1; }
void p5527(void) { gbits.u3 = 15; }
void p5528(void) { gbits.u3 = 16; }
void p5529(void) { gbits.u3 = -16; }
void p5530(void) { gbits.u3 = -17; }
void p5531(void) { gbits.u3 = 255; }
void p5532(void) { gbits.u3 = 1.5; }
void p5533(void) { gbits.u3 = 0; }
void p5534(void) { gbits.u3 = 1; }
void p5535(void) { gbits.u3 = 7; }
void p5536(void) { gbits.u3 = 8; }
void p5537(void) { gbits.u3 = -1; }
void p5538(void) { gbits.u3 = 15; }
void p5539(void) { gbits.u3 = 16; }
void p5540(void) { gbits.u3 = -16; }
void p5541(void) { gbits.u3 = -17; }
void p5542(void) { gbits.u3 = 255; }
void p5543(void) { gbits.u3 = 1.5; }
void p5544(void) { gbits.u3 = 0; }
void p5545(void) { gbits.u3 = 1; }
void p5546(void) { gbits.u3 = 7; }
void p5547(void) { gbits.u3 = 8; }
void p5548(void) { gbits.u3 = -1; }
void p5549(void) { gbits.u3 = 15; }
void p5550(void) { gbits.u3 = 16; }
void p5551(void) { gbits.u3 = -16; }
void p5552(void) { gbits.u3 = -17; }
void p5553(void) { gbits.u3 = 255; }
void p5554(void) { gbits.u3 = 1.5; }
void p5555(void) { gbits.u3 = 0; }
void p5556(void) { gbits.u3 = 1; }
void p5557(void) { gbits.u3 = 7; }
void p5558(void) { gbits.u3 = 8; }
void p5559(void) { gbits.u3 = -1; }
void p5560(void) { gbits.u3 = 15; }
void p5561(void) { gbits.u3 = 16; }
void p5562(void) { gbits.u3 = -16; }
void p5563(void) { gbits.u3 = -17; }
void p5564(void) { gbits.u3 = 255; }
void p5565(void) { gbits.u3 = 1.5; }
void p5566(void) { gbits.u3 = 0; }
void p5567(void) { gbits.u3 = 1; }
void p5568(void) { gbits.u3 = 7; }
void p5569(void) { gbits.u3 = 8; }
void p5570(void) { gbits.u3 = -1; }
void p5571(void) { gbits.u3 = 15; }
void p5572(void) { gbits.u3 = 16; }
void p5573(void) { gbits.u3 = -16; }
void p5574(void) { gbits.u3 = -17; }
void p5575(void) { gbits.u3 = 255; }
void p5576(void) { gbits.u3 = 1.5; }
void p5577(void) { gbits.u3 = 0; }
void p5578(void) { gbits.u3 = 1; }
void p5579(void) { gbits.u3 = 7; }
void p5580(void) { gbits.u3 = 8; }
void p5581(void) { gbits.u3 = -1; }
void p5582(void) { gbits.u3 = 15; }
void p5583(void) { gbits.u3 = 16; }
void p5584(void) { gbits.u3 = -16; }
void p5585(void) { gbits.u3 = -17; }
void p5586(void) { gbits.u3 = 255; }
void p5587(void) { gbits.u3 = 1.5; }
void p5588(void) { gbits.u3 = 0; }
void p5589(void) { gbits.u3 = 1; }
void p5590(void) { gbits.u3 = 7; }
void p5591(void) { gbits.u3 = 8; }
void p5592(void) { gbits.u3 = -1; }
void p5593(void) { gbits.u3 = 15; }
void p5594(void) { gbits.u3 = 16; }
void p5595(void) { gbits.u3 = -16; }
void p5596(void) { gbits.u3 = -17; }
void p5597(void) { gbits.u3 = 255; }
void p5598(void) { gbits.u3 = 1.5; }
void p5599(void) { gbits.u3 = 0; }
void p5600(void) { gbits.u3 = 1; }
void p5601(void) { gbits.u3 = 7; }
void p5602(void) { gbits.u3 = 8; }
void p5603(void) { gbits.u3 = -1; }
void p5604(void) { gbits.u3 = 15; }
void p5605(void) { gbits.u3 = 16; }
void p5606(void) { gbits.u3 = -16; }
void p5607(void) { gbits.u3 = -17; }
void p5608(void) { gbits.u3 = 255; }
void p5609(void) { gbits.u3 = 1.5; }
void p5610(void) { gbits.u3 = 0; }
void p5611(void) { gbits.u3 = 1; }
void p5612(void) { gbits.u3 = 7; }
void p5613(void) { gbits.u3 = 8; }
void p5614(void) { gbits.u3 = -1; }
void p5615(void) { gbits.u3 = 15; }
void p5616(void) { gbits.u3 = 16; }
void p5617(void) { gbits.u3 = -16; }
void p5618(void) { gbits.u3 = -17; }
void p5619(void) { gbits.u3 = 255; }
void p5620(void) { gbits.u3 = 1.5; }
void p5621(void) { gbits.u3 = 0; }
void p5622(void) { gbits.u3 = 1; }
void p5623(void) { gbits.u3 = 7; }
void p5624(void) { gbits.u3 = 8; }
void p5625(void) { gbits.u3 = -1; }
void p5626(void) { gbits.u3 = 15; }
void p5627(void) { gbits.u3 = 16; }
void p5628(void) { gbits.u3 = -16; }
void p5629(void) { gbits.u3 = -17; }
void p5630(void) { gbits.u3 = 255; }
void p5631(void) { gbits.u3 = 1.5; }
void p5632(void) { gbits.u3 = 0; }
void p5633(void) { gbits.u3 = 1; }
void p5634(void) { gbits.u3 = 7; }
void p5635(void) { gbits.u3 = 8; }
void p5636(void) { gbits.u3 = -1; }
void p5637(void) { gbits.u3 = 15; }
void p5638(void) { gbits.u3 = 16; }
void p5639(void) { gbits.u3 = -16; }
void p5640(void) { gbits.u3 = -17; }
void p5641(void) { gbits.u3 = 255; }
void p5642(void) { gbits.u3 = 1.5; }
void p5643(void) { gbits.u3 = 0; }
void p5644(void) { struct Bits b = { .u3 = 0 }; gbits = b; }
void p5645(void) { gbits.s5 = 0; }
void p5646(void) { struct Bits b = { .s5 = 0 }; gbits = b; }
void p5647(void) { gbits.u31 = 0; }
void p5648(void) { struct Bits b = { .u31 = 0 }; gbits = b; }
void p5649(void) { gbits.b1 = 0; }
void p5650(void) { struct Bits b = { .b1 = 0 }; gbits = b; }
void p5651(void) { gbits.l40 = 0; }
void p5652(void) { struct Bits b = { .l40 = 0 }; gbits = b; }
void p5653(void) { gbits.u3 = 1; }
void p5654(void) { struct Bits b = { .u3 = 1 }; gbits = b; }
void p5655(void) { gbits.s5 = 1; }
void p5656(void) { struct Bits b = { .s5 = 1 }; gbits = b; }
void p5657(void) { gbits.u31 = 1; }
void p5658(void) { struct Bits b = { .u31 = 1 }; gbits = b; }
void p5659(void) { gbits.b1 = 1; }
void p5660(void) { struct Bits b = { .b1 = 1 }; gbits = b; }
void p5661(void) { gbits.l40 = 1; }
void p5662(void) { struct Bits b = { .l40 = 1 }; gbits = b; }
void p5663(void) { gbits.u3 = 7; }
void p5664(void) { struct Bits b = { .u3 = 7 }; gbits = b; }
void p5665(void) { gbits.s5 = 7; }
void p5666(void) { struct Bits b = { .s5 = 7 }; gbits = b; }
void p5667(void) { gbits.u31 = 7; }
void p5668(void) { struct Bits b = { .u31 = 7 }; gbits = b; }
void p5669(void) { gbits.b1 = 7; }
void p5670(void) { struct Bits b = { .b1 = 7 }; gbits = b; }
void p5671(void) { gbits.l40 = 7; }
void p5672(void) { struct Bits b = { .l40 = 7 }; gbits = b; }
void p5673(void) { gbits.u3 = 8; }
void p5674(void) { struct Bits b = { .u3 = 8 }; gbits = b; }
void p5675(void) { gbits.s5 = 8; }
void p5676(void) { struct Bits b = { .s5 = 8 }; gbits = b; }
void p5677(void) { gbits.u31 = 8; }
void p5678(void) { struct Bits b = { .u31 = 8 }; gbits = b; }
void p5679(void) { gbits.b1 = 8; }
void p5680(void) { struct Bits b = { .b1 = 8 }; gbits = b; }
void p5681(void) { gbits.l40 = 8; }
void p5682(void) { struct Bits b = { .l40 = 8 }; gbits = b; }
void p5683(void) { gbits.u3 = -1; }
void p5684(void) { struct Bits b = { .u3 = -1 }; gbits = b; }
void p5685(void) { gbits.s5 = -1; }
void p5686(void) { struct Bits b = { .s5 = -1 }; gbits = b; }
void p5687(void) { gbits.u31 = -1; }
void p5688(void) { struct Bits b = { .u31 = -1 }; gbits = b; }
void p5689(void) { gbits.b1 = -1; }
void p5690(void) { struct Bits b = { .b1 = -1 }; gbits = b; }
void p5691(void) { gbits.l40 = -1; }
void p5692(void) { struct Bits b = { .l40 = -1 }; gbits = b; }
void p5693(void) { gbits.u3 = 15; }
void p5694(void) { struct Bits b = { .u3 = 15 }; gbits = b; }
void p5695(void) { gbits.s5 = 15; }
void p5696(void) { struct Bits b = { .s5 = 15 }; gbits = b; }
void p5697(void) { gbits.u31 = 15; }
void p5698(void) { struct Bits b = { .u31 = 15 }; gbits = b; }
void p5699(void) { gbits.b1 = 15; }
void p5700(void) { struct Bits b = { .b1 = 15 }; gbits = b; }
void p5701(void) { gbits.l40 = 15; }
void p5702(void) { struct Bits b = { .l40 = 15 }; gbits = b; }
void p5703(void) { gbits.u3 = 16; }
void p5704(void) { struct Bits b = { .u3 = 16 }; gbits = b; }
void p5705(void) { gbits.s5 = 16; }
void p5706(void) { struct Bits b = { .s5 = 16 }; gbits = b; }
void p5707(void) { gbits.u31 = 16; }
void p5708(void) { struct Bits b = { .u31 = 16 }; gbits = b; }
void p5709(void) { gbits.b1 = 16; }
void p5710(void) { struct Bits b = { .b1 = 16 }; gbits = b; }
void p5711(void) { gbits.l40 = 16; }
void p5712(void) { struct Bits b = { .l40 = 16 }; gbits = b; }
void p5713(void) { gbits.u3 = -16; }
void p5714(void) { struct Bits b = { .u3 = -16 }; gbits = b; }
void p5715(void) { gbits.s5 = -16; }
void p5716(void) { struct Bits b = { .s5 = -16 }; gbits = b; }
void p5717(void) { gbits.u31 = -16; }
void p5718(void) { struct Bits b = { .u31 = -16 }; gbits = b; }
void p5719(void) { gbits.b1 = -16; }
void p5720(void) { struct Bits b = { .b1 = -16 }; gbits = b; }
void p5721(void) { gbits.l40 = -16; }
void p5722(void) { struct Bits b = { .l40 = -16 }; gbits = b; }
void p5723(void) { gbits.u3 = -17; }
void p5724(void) { struct Bits b = { .u3 = -17 }; gbits = b; }
void p5725(void) { gbits.s5 = -17; }
void p5726(void) { struct Bits b = { .s5 = -17 }; gbits = b; }
void p5727(void) { gbits.u31 = -17; }
void p5728(void) { struct Bits b = { .u31 = -17 }; gbits = b; }
void p5729(void) { gbits.b1 = -17; }
void p5730(void) { struct Bits b = { .b1 = -17 }; gbits = b; }
void p5731(void) { gbits.l40 = -17; }
void p5732(void) { struct Bits b = { .l40 = -17 }; gbits = b; }
void p5733(void) { gbits.u3 = 255; }
void p5734(void) { struct Bits b = { .u3 = 255 }; gbits = b; }
void p5735(void) { gbits.s5 = 255; }
void p5736(void) { struct Bits b = { .s5 = 255 }; gbits = b; }
void p5737(void) { gbits.u31 = 255; }
void p5738(void) { struct Bits b = { .u31 = 255 }; gbits = b; }
void p5739(void) { gbits.b1 = 255; }
void p5740(void) { struct Bits b = { .b1 = 255 }; gbits = b; }
void p5741(void) { gbits.l40 = 255; }
void p5742(void) { struct Bits b = { .l40 = 255 }; gbits = b; }
void p5743(void) { gbits.u3 = 1.5; }
void p5744(void) { struct Bits b = { .u3 = 1.5 }; gbits = b; }
void p5745(void) { gbits.s5 = 1.5; }
void p5746(void) { struct Bits b = { .s5 = 1.5 }; gbits = b; }
void p5747(void) { gbits.u31 = 1.5; }
void p5748(void) { struct Bits b = { .u31 = 1.5 }; gbits = b; }
void p5749(void) { gbits.b1 = 1.5; }
void p5750(void) { struct Bits b = { .b1 = 1.5 }; gbits = b; }
void p5751(void) { gbits.l40 = 1.5; }
void p5752(void) { struct Bits b = { .l40 = 1.5 }; gbits = b; }
void p5753(void) { gbits.u3 = 2; }
void p5754(void) { struct Bits b = { .u3 = 2 }; gbits = b; }
void p5755(void) { gbits.s5 = 2; }
void p5756(void) { struct Bits b = { .s5 = 2 }; gbits = b; }
void p5757(void) { gbits.u31 = 2; }
void p5758(void) { struct Bits b = { .u31 = 2 }; gbits = b; }
void p5759(void) { gbits.b1 = 2; }
void p5760(void) { struct Bits b = { .b1 = 2 }; gbits = b; }
void p5761(void) { gbits.l40 = 2; }
void p5762(void) { struct Bits b = { .l40 = 2 }; gbits = b; }
void p5763(void) { gbits.u3 = -2; }
void p5764(void) { struct Bits b = { .u3 = -2 }; gbits = b; }
void p5765(void) { gbits.s5 = -2; }
void p5766(void) { struct Bits b = { .s5 = -2 }; gbits = b; }
void p5767(void) { gbits.u31 = -2; }
void p5768(void) { struct Bits b = { .u31 = -2 }; gbits = b; }
void p5769(void) { gbits.b1 = -2; }
void p5770(void) { struct Bits b = { .b1 = -2 }; gbits = b; }
void p5771(void) { gbits.l40 = -2; }
void p5772(void) { struct Bits b = { .l40 = -2 }; gbits = b; }
int p5773(void) { return "x" ? 1 : 0; }
_Bool p5774(void) { return "x"; }
int p5775(int x) { return x && "y"; }
void p5776(void) { g_b = "x"; }
void p5777(enum G g) { g_e = g; }
void p5778(void) { g_e = G1; }
void p5779(int x) { g_b = x * 2; }
void p5780(int x) { g_b = x << 1; }
int p5781(int x) { if (x * 2) return 1; return 0; }
int p5782(int x, int y) { return x ? y : 2; }
