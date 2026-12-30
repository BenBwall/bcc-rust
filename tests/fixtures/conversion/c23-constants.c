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
void p4294(void) { g_b = 0; }
void p4295(void) { _Bool t = 0; take_b(t); }
void p4296(void) { take_b(0); }
_Bool p4297(void) { return 0; }
int p4298(_Bool t) { return t == 0; }
void p4299(void) { g_b = 1; }
void p4300(void) { _Bool t = 1; take_b(t); }
void p4301(void) { take_b(1); }
_Bool p4302(void) { return 1; }
int p4303(_Bool t) { return t == 1; }
void p4304(void) { g_b = -1; }
void p4305(void) { _Bool t = -1; take_b(t); }
void p4306(void) { take_b(-1); }
_Bool p4307(void) { return -1; }
int p4308(_Bool t) { return t == -1; }
void p4309(void) { g_b = 255; }
void p4310(void) { _Bool t = 255; take_b(t); }
void p4311(void) { take_b(255); }
_Bool p4312(void) { return 255; }
int p4313(_Bool t) { return t == 255; }
void p4314(void) { g_b = 256; }
void p4315(void) { _Bool t = 256; take_b(t); }
void p4316(void) { take_b(256); }
_Bool p4317(void) { return 256; }
int p4318(_Bool t) { return t == 256; }
void p4319(void) { g_b = -129; }
void p4320(void) { _Bool t = -129; take_b(t); }
void p4321(void) { take_b(-129); }
_Bool p4322(void) { return -129; }
int p4323(_Bool t) { return t == -129; }
void p4324(void) { g_b = 65535; }
void p4325(void) { _Bool t = 65535; take_b(t); }
void p4326(void) { take_b(65535); }
_Bool p4327(void) { return 65535; }
int p4328(_Bool t) { return t == 65535; }
void p4329(void) { g_b = 65536; }
void p4330(void) { _Bool t = 65536; take_b(t); }
void p4331(void) { take_b(65536); }
_Bool p4332(void) { return 65536; }
int p4333(_Bool t) { return t == 65536; }
void p4334(void) { g_b = 0x7fffffff; }
void p4335(void) { _Bool t = 0x7fffffff; take_b(t); }
void p4336(void) { take_b(0x7fffffff); }
_Bool p4337(void) { return 0x7fffffff; }
int p4338(_Bool t) { return t == 0x7fffffff; }
void p4339(void) { g_b = 2147483647; }
void p4340(void) { _Bool t = 2147483647; take_b(t); }
void p4341(void) { take_b(2147483647); }
_Bool p4342(void) { return 2147483647; }
int p4343(_Bool t) { return t == 2147483647; }
void p4344(void) { g_b = 2147483648; }
void p4345(void) { _Bool t = 2147483648; take_b(t); }
void p4346(void) { take_b(2147483648); }
_Bool p4347(void) { return 2147483648; }
int p4348(_Bool t) { return t == 2147483648; }
void p4349(void) { g_b = 4294967295u; }
void p4350(void) { _Bool t = 4294967295u; take_b(t); }
void p4351(void) { take_b(4294967295u); }
_Bool p4352(void) { return 4294967295u; }
int p4353(_Bool t) { return t == 4294967295u; }
void p4354(void) { g_b = 0xffffffffu; }
void p4355(void) { _Bool t = 0xffffffffu; take_b(t); }
void p4356(void) { take_b(0xffffffffu); }
_Bool p4357(void) { return 0xffffffffu; }
int p4358(_Bool t) { return t == 0xffffffffu; }
void p4359(void) { g_b = -2147483648; }
void p4360(void) { _Bool t = -2147483648; take_b(t); }
void p4361(void) { take_b(-2147483648); }
_Bool p4362(void) { return -2147483648; }
int p4363(_Bool t) { return t == -2147483648; }
void p4364(void) { g_b = 0x100000000; }
void p4365(void) { _Bool t = 0x100000000; take_b(t); }
void p4366(void) { take_b(0x100000000); }
_Bool p4367(void) { return 0x100000000; }
int p4368(_Bool t) { return t == 0x100000000; }
void p4369(void) { g_b = 1e10; }
void p4370(void) { _Bool t = 1e10; take_b(t); }
void p4371(void) { take_b(1e10); }
_Bool p4372(void) { return 1e10; }
int p4373(_Bool t) { return t == 1e10; }
void p4374(void) { g_b = 1.5; }
void p4375(void) { _Bool t = 1.5; take_b(t); }
void p4376(void) { take_b(1.5); }
_Bool p4377(void) { return 1.5; }
int p4378(_Bool t) { return t == 1.5; }
void p4379(void) { g_b = 0.5f; }
void p4380(void) { _Bool t = 0.5f; take_b(t); }
void p4381(void) { take_b(0.5f); }
_Bool p4382(void) { return 0.5f; }
int p4383(_Bool t) { return t == 0.5f; }
void p4384(void) { g_b = 16777217; }
void p4385(void) { _Bool t = 16777217; take_b(t); }
void p4386(void) { take_b(16777217); }
_Bool p4387(void) { return 16777217; }
int p4388(_Bool t) { return t == 16777217; }
void p4389(void) { g_b = 1.0; }
void p4390(void) { _Bool t = 1.0; take_b(t); }
void p4391(void) { take_b(1.0); }
_Bool p4392(void) { return 1.0; }
int p4393(_Bool t) { return t == 1.0; }
void p4394(void) { g_b = -0.0; }
void p4395(void) { _Bool t = -0.0; take_b(t); }
void p4396(void) { take_b(-0.0); }
_Bool p4397(void) { return -0.0; }
int p4398(_Bool t) { return t == -0.0; }
void p4399(void) { g_b = 'a'; }
void p4400(void) { _Bool t = 'a'; take_b(t); }
void p4401(void) { take_b('a'); }
_Bool p4402(void) { return 'a'; }
int p4403(_Bool t) { return t == 'a'; }
void p4404(void) { g_b = (2 + 3); }
void p4405(void) { _Bool t = (2 + 3); take_b(t); }
void p4406(void) { take_b((2 + 3)); }
_Bool p4407(void) { return (2 + 3); }
int p4408(_Bool t) { return t == (2 + 3); }
void p4409(void) { g_b = (1 << 31); }
void p4410(void) { _Bool t = (1 << 31); take_b(t); }
void p4411(void) { take_b((1 << 31)); }
_Bool p4412(void) { return (1 << 31); }
int p4413(_Bool t) { return t == (1 << 31); }
void p4414(void) { g_b = (255 + 1); }
void p4415(void) { _Bool t = (255 + 1); take_b(t); }
void p4416(void) { take_b((255 + 1)); }
_Bool p4417(void) { return (255 + 1); }
int p4418(_Bool t) { return t == (255 + 1); }
void p4419(void) { g_b = E2; }
void p4420(void) { _Bool t = E2; take_b(t); }
void p4421(void) { take_b(E2); }
_Bool p4422(void) { return E2; }
int p4423(_Bool t) { return t == E2; }
void p4424(void) { g_b = G1; }
void p4425(void) { _Bool t = G1; take_b(t); }
void p4426(void) { take_b(G1); }
_Bool p4427(void) { return G1; }
int p4428(_Bool t) { return t == G1; }
void p4429(void) { g_c = 0; }
void p4430(void) { char t = 0; take_c(t); }
void p4431(void) { take_c(0); }
char p4432(void) { return 0; }
void p4433(void) { g_c += 0; }
int p4434(char t) { return t == 0; }
void p4435(void) { g_c = 1; }
void p4436(void) { char t = 1; take_c(t); }
void p4437(void) { take_c(1); }
char p4438(void) { return 1; }
void p4439(void) { g_c += 1; }
int p4440(char t) { return t == 1; }
void p4441(void) { g_c = -1; }
void p4442(void) { char t = -1; take_c(t); }
void p4443(void) { take_c(-1); }
char p4444(void) { return -1; }
void p4445(void) { g_c += -1; }
int p4446(char t) { return t == -1; }
void p4447(void) { g_c = 255; }
void p4448(void) { char t = 255; take_c(t); }
void p4449(void) { take_c(255); }
char p4450(void) { return 255; }
void p4451(void) { g_c += 255; }
int p4452(char t) { return t == 255; }
void p4453(void) { g_c = 256; }
void p4454(void) { char t = 256; take_c(t); }
void p4455(void) { take_c(256); }
char p4456(void) { return 256; }
void p4457(void) { g_c += 256; }
int p4458(char t) { return t == 256; }
void p4459(void) { g_c = -129; }
void p4460(void) { char t = -129; take_c(t); }
void p4461(void) { take_c(-129); }
char p4462(void) { return -129; }
void p4463(void) { g_c += -129; }
int p4464(char t) { return t == -129; }
void p4465(void) { g_c = 65535; }
void p4466(void) { char t = 65535; take_c(t); }
void p4467(void) { take_c(65535); }
char p4468(void) { return 65535; }
void p4469(void) { g_c += 65535; }
int p4470(char t) { return t == 65535; }
void p4471(void) { g_c = 65536; }
void p4472(void) { char t = 65536; take_c(t); }
void p4473(void) { take_c(65536); }
char p4474(void) { return 65536; }
void p4475(void) { g_c += 65536; }
int p4476(char t) { return t == 65536; }
void p4477(void) { g_c = 0x7fffffff; }
void p4478(void) { char t = 0x7fffffff; take_c(t); }
void p4479(void) { take_c(0x7fffffff); }
char p4480(void) { return 0x7fffffff; }
void p4481(void) { g_c += 0x7fffffff; }
int p4482(char t) { return t == 0x7fffffff; }
void p4483(void) { g_c = 2147483647; }
void p4484(void) { char t = 2147483647; take_c(t); }
void p4485(void) { take_c(2147483647); }
char p4486(void) { return 2147483647; }
void p4487(void) { g_c += 2147483647; }
int p4488(char t) { return t == 2147483647; }
void p4489(void) { g_c = 2147483648; }
void p4490(void) { char t = 2147483648; take_c(t); }
void p4491(void) { take_c(2147483648); }
char p4492(void) { return 2147483648; }
void p4493(void) { g_c += 2147483648; }
int p4494(char t) { return t == 2147483648; }
void p4495(void) { g_c = 4294967295u; }
void p4496(void) { char t = 4294967295u; take_c(t); }
void p4497(void) { take_c(4294967295u); }
char p4498(void) { return 4294967295u; }
void p4499(void) { g_c += 4294967295u; }
int p4500(char t) { return t == 4294967295u; }
void p4501(void) { g_c = 0xffffffffu; }
void p4502(void) { char t = 0xffffffffu; take_c(t); }
void p4503(void) { take_c(0xffffffffu); }
char p4504(void) { return 0xffffffffu; }
void p4505(void) { g_c += 0xffffffffu; }
int p4506(char t) { return t == 0xffffffffu; }
void p4507(void) { g_c = -2147483648; }
void p4508(void) { char t = -2147483648; take_c(t); }
void p4509(void) { take_c(-2147483648); }
char p4510(void) { return -2147483648; }
void p4511(void) { g_c += -2147483648; }
int p4512(char t) { return t == -2147483648; }
void p4513(void) { g_c = 0x100000000; }
void p4514(void) { char t = 0x100000000; take_c(t); }
void p4515(void) { take_c(0x100000000); }
char p4516(void) { return 0x100000000; }
void p4517(void) { g_c += 0x100000000; }
int p4518(char t) { return t == 0x100000000; }
void p4519(void) { g_c = 1e10; }
void p4520(void) { char t = 1e10; take_c(t); }
void p4521(void) { take_c(1e10); }
char p4522(void) { return 1e10; }
void p4523(void) { g_c += 1e10; }
int p4524(char t) { return t == 1e10; }
void p4525(void) { g_c = 1.5; }
void p4526(void) { char t = 1.5; take_c(t); }
void p4527(void) { take_c(1.5); }
char p4528(void) { return 1.5; }
void p4529(void) { g_c += 1.5; }
int p4530(char t) { return t == 1.5; }
void p4531(void) { g_c = 0.5f; }
void p4532(void) { char t = 0.5f; take_c(t); }
void p4533(void) { take_c(0.5f); }
char p4534(void) { return 0.5f; }
void p4535(void) { g_c += 0.5f; }
int p4536(char t) { return t == 0.5f; }
void p4537(void) { g_c = 16777217; }
void p4538(void) { char t = 16777217; take_c(t); }
void p4539(void) { take_c(16777217); }
char p4540(void) { return 16777217; }
void p4541(void) { g_c += 16777217; }
int p4542(char t) { return t == 16777217; }
void p4543(void) { g_c = 1.0; }
void p4544(void) { char t = 1.0; take_c(t); }
void p4545(void) { take_c(1.0); }
char p4546(void) { return 1.0; }
void p4547(void) { g_c += 1.0; }
int p4548(char t) { return t == 1.0; }
void p4549(void) { g_c = -0.0; }
void p4550(void) { char t = -0.0; take_c(t); }
void p4551(void) { take_c(-0.0); }
char p4552(void) { return -0.0; }
void p4553(void) { g_c += -0.0; }
int p4554(char t) { return t == -0.0; }
void p4555(void) { g_c = 'a'; }
void p4556(void) { char t = 'a'; take_c(t); }
void p4557(void) { take_c('a'); }
char p4558(void) { return 'a'; }
void p4559(void) { g_c += 'a'; }
int p4560(char t) { return t == 'a'; }
void p4561(void) { g_c = (2 + 3); }
void p4562(void) { char t = (2 + 3); take_c(t); }
void p4563(void) { take_c((2 + 3)); }
char p4564(void) { return (2 + 3); }
void p4565(void) { g_c += (2 + 3); }
int p4566(char t) { return t == (2 + 3); }
void p4567(void) { g_c = (1 << 31); }
void p4568(void) { char t = (1 << 31); take_c(t); }
void p4569(void) { take_c((1 << 31)); }
char p4570(void) { return (1 << 31); }
void p4571(void) { g_c += (1 << 31); }
int p4572(char t) { return t == (1 << 31); }
void p4573(void) { g_c = (255 + 1); }
void p4574(void) { char t = (255 + 1); take_c(t); }
void p4575(void) { take_c((255 + 1)); }
char p4576(void) { return (255 + 1); }
void p4577(void) { g_c += (255 + 1); }
int p4578(char t) { return t == (255 + 1); }
void p4579(void) { g_c = E2; }
void p4580(void) { char t = E2; take_c(t); }
void p4581(void) { take_c(E2); }
char p4582(void) { return E2; }
void p4583(void) { g_c += E2; }
int p4584(char t) { return t == E2; }
void p4585(void) { g_c = G1; }
void p4586(void) { char t = G1; take_c(t); }
void p4587(void) { take_c(G1); }
char p4588(void) { return G1; }
void p4589(void) { g_c += G1; }
int p4590(char t) { return t == G1; }
void p4591(void) { g_uc = 0; }
void p4592(void) { unsigned char t = 0; take_uc(t); }
void p4593(void) { take_uc(0); }
unsigned char p4594(void) { return 0; }
void p4595(void) { g_uc += 0; }
int p4596(unsigned char t) { return t == 0; }
void p4597(void) { g_uc = 1; }
void p4598(void) { unsigned char t = 1; take_uc(t); }
void p4599(void) { take_uc(1); }
unsigned char p4600(void) { return 1; }
void p4601(void) { g_uc += 1; }
int p4602(unsigned char t) { return t == 1; }
void p4603(void) { g_uc = -1; }
void p4604(void) { unsigned char t = -1; take_uc(t); }
void p4605(void) { take_uc(-1); }
unsigned char p4606(void) { return -1; }
void p4607(void) { g_uc += -1; }
int p4608(unsigned char t) { return t == -1; }
void p4609(void) { g_uc = 255; }
void p4610(void) { unsigned char t = 255; take_uc(t); }
void p4611(void) { take_uc(255); }
unsigned char p4612(void) { return 255; }
void p4613(void) { g_uc += 255; }
int p4614(unsigned char t) { return t == 255; }
void p4615(void) { g_uc = 256; }
void p4616(void) { unsigned char t = 256; take_uc(t); }
void p4617(void) { take_uc(256); }
unsigned char p4618(void) { return 256; }
void p4619(void) { g_uc += 256; }
int p4620(unsigned char t) { return t == 256; }
void p4621(void) { g_uc = -129; }
void p4622(void) { unsigned char t = -129; take_uc(t); }
void p4623(void) { take_uc(-129); }
unsigned char p4624(void) { return -129; }
void p4625(void) { g_uc += -129; }
int p4626(unsigned char t) { return t == -129; }
void p4627(void) { g_uc = 65535; }
void p4628(void) { unsigned char t = 65535; take_uc(t); }
void p4629(void) { take_uc(65535); }
unsigned char p4630(void) { return 65535; }
void p4631(void) { g_uc += 65535; }
int p4632(unsigned char t) { return t == 65535; }
void p4633(void) { g_uc = 65536; }
void p4634(void) { unsigned char t = 65536; take_uc(t); }
void p4635(void) { take_uc(65536); }
unsigned char p4636(void) { return 65536; }
void p4637(void) { g_uc += 65536; }
int p4638(unsigned char t) { return t == 65536; }
void p4639(void) { g_uc = 0x7fffffff; }
void p4640(void) { unsigned char t = 0x7fffffff; take_uc(t); }
void p4641(void) { take_uc(0x7fffffff); }
unsigned char p4642(void) { return 0x7fffffff; }
void p4643(void) { g_uc += 0x7fffffff; }
int p4644(unsigned char t) { return t == 0x7fffffff; }
void p4645(void) { g_uc = 2147483647; }
void p4646(void) { unsigned char t = 2147483647; take_uc(t); }
void p4647(void) { take_uc(2147483647); }
unsigned char p4648(void) { return 2147483647; }
void p4649(void) { g_uc += 2147483647; }
int p4650(unsigned char t) { return t == 2147483647; }
void p4651(void) { g_uc = 2147483648; }
void p4652(void) { unsigned char t = 2147483648; take_uc(t); }
void p4653(void) { take_uc(2147483648); }
unsigned char p4654(void) { return 2147483648; }
void p4655(void) { g_uc += 2147483648; }
int p4656(unsigned char t) { return t == 2147483648; }
void p4657(void) { g_uc = 4294967295u; }
void p4658(void) { unsigned char t = 4294967295u; take_uc(t); }
void p4659(void) { take_uc(4294967295u); }
unsigned char p4660(void) { return 4294967295u; }
void p4661(void) { g_uc += 4294967295u; }
int p4662(unsigned char t) { return t == 4294967295u; }
void p4663(void) { g_uc = 0xffffffffu; }
void p4664(void) { unsigned char t = 0xffffffffu; take_uc(t); }
void p4665(void) { take_uc(0xffffffffu); }
unsigned char p4666(void) { return 0xffffffffu; }
void p4667(void) { g_uc += 0xffffffffu; }
int p4668(unsigned char t) { return t == 0xffffffffu; }
void p4669(void) { g_uc = -2147483648; }
void p4670(void) { unsigned char t = -2147483648; take_uc(t); }
void p4671(void) { take_uc(-2147483648); }
unsigned char p4672(void) { return -2147483648; }
void p4673(void) { g_uc += -2147483648; }
int p4674(unsigned char t) { return t == -2147483648; }
void p4675(void) { g_uc = 0x100000000; }
void p4676(void) { unsigned char t = 0x100000000; take_uc(t); }
void p4677(void) { take_uc(0x100000000); }
unsigned char p4678(void) { return 0x100000000; }
void p4679(void) { g_uc += 0x100000000; }
int p4680(unsigned char t) { return t == 0x100000000; }
void p4681(void) { g_uc = 1e10; }
void p4682(void) { unsigned char t = 1e10; take_uc(t); }
void p4683(void) { take_uc(1e10); }
unsigned char p4684(void) { return 1e10; }
void p4685(void) { g_uc += 1e10; }
int p4686(unsigned char t) { return t == 1e10; }
void p4687(void) { g_uc = 1.5; }
void p4688(void) { unsigned char t = 1.5; take_uc(t); }
void p4689(void) { take_uc(1.5); }
unsigned char p4690(void) { return 1.5; }
void p4691(void) { g_uc += 1.5; }
int p4692(unsigned char t) { return t == 1.5; }
void p4693(void) { g_uc = 0.5f; }
void p4694(void) { unsigned char t = 0.5f; take_uc(t); }
void p4695(void) { take_uc(0.5f); }
unsigned char p4696(void) { return 0.5f; }
void p4697(void) { g_uc += 0.5f; }
int p4698(unsigned char t) { return t == 0.5f; }
void p4699(void) { g_uc = 16777217; }
void p4700(void) { unsigned char t = 16777217; take_uc(t); }
void p4701(void) { take_uc(16777217); }
unsigned char p4702(void) { return 16777217; }
void p4703(void) { g_uc += 16777217; }
int p4704(unsigned char t) { return t == 16777217; }
void p4705(void) { g_uc = 1.0; }
void p4706(void) { unsigned char t = 1.0; take_uc(t); }
void p4707(void) { take_uc(1.0); }
unsigned char p4708(void) { return 1.0; }
void p4709(void) { g_uc += 1.0; }
int p4710(unsigned char t) { return t == 1.0; }
void p4711(void) { g_uc = -0.0; }
void p4712(void) { unsigned char t = -0.0; take_uc(t); }
void p4713(void) { take_uc(-0.0); }
unsigned char p4714(void) { return -0.0; }
void p4715(void) { g_uc += -0.0; }
int p4716(unsigned char t) { return t == -0.0; }
void p4717(void) { g_uc = 'a'; }
void p4718(void) { unsigned char t = 'a'; take_uc(t); }
void p4719(void) { take_uc('a'); }
unsigned char p4720(void) { return 'a'; }
void p4721(void) { g_uc += 'a'; }
int p4722(unsigned char t) { return t == 'a'; }
void p4723(void) { g_uc = (2 + 3); }
void p4724(void) { unsigned char t = (2 + 3); take_uc(t); }
void p4725(void) { take_uc((2 + 3)); }
unsigned char p4726(void) { return (2 + 3); }
void p4727(void) { g_uc += (2 + 3); }
int p4728(unsigned char t) { return t == (2 + 3); }
void p4729(void) { g_uc = (1 << 31); }
void p4730(void) { unsigned char t = (1 << 31); take_uc(t); }
void p4731(void) { take_uc((1 << 31)); }
unsigned char p4732(void) { return (1 << 31); }
void p4733(void) { g_uc += (1 << 31); }
int p4734(unsigned char t) { return t == (1 << 31); }
void p4735(void) { g_uc = (255 + 1); }
void p4736(void) { unsigned char t = (255 + 1); take_uc(t); }
void p4737(void) { take_uc((255 + 1)); }
unsigned char p4738(void) { return (255 + 1); }
void p4739(void) { g_uc += (255 + 1); }
int p4740(unsigned char t) { return t == (255 + 1); }
void p4741(void) { g_uc = E2; }
void p4742(void) { unsigned char t = E2; take_uc(t); }
void p4743(void) { take_uc(E2); }
unsigned char p4744(void) { return E2; }
void p4745(void) { g_uc += E2; }
int p4746(unsigned char t) { return t == E2; }
void p4747(void) { g_uc = G1; }
void p4748(void) { unsigned char t = G1; take_uc(t); }
void p4749(void) { take_uc(G1); }
unsigned char p4750(void) { return G1; }
void p4751(void) { g_uc += G1; }
int p4752(unsigned char t) { return t == G1; }
void p4753(void) { g_s = 0; }
void p4754(void) { short t = 0; take_s(t); }
void p4755(void) { take_s(0); }
short p4756(void) { return 0; }
void p4757(void) { g_s += 0; }
int p4758(short t) { return t == 0; }
void p4759(void) { g_s = 1; }
void p4760(void) { short t = 1; take_s(t); }
void p4761(void) { take_s(1); }
short p4762(void) { return 1; }
void p4763(void) { g_s += 1; }
int p4764(short t) { return t == 1; }
void p4765(void) { g_s = -1; }
void p4766(void) { short t = -1; take_s(t); }
void p4767(void) { take_s(-1); }
short p4768(void) { return -1; }
void p4769(void) { g_s += -1; }
int p4770(short t) { return t == -1; }
void p4771(void) { g_s = 255; }
void p4772(void) { short t = 255; take_s(t); }
void p4773(void) { take_s(255); }
short p4774(void) { return 255; }
void p4775(void) { g_s += 255; }
int p4776(short t) { return t == 255; }
void p4777(void) { g_s = 256; }
void p4778(void) { short t = 256; take_s(t); }
void p4779(void) { take_s(256); }
short p4780(void) { return 256; }
void p4781(void) { g_s += 256; }
int p4782(short t) { return t == 256; }
void p4783(void) { g_s = -129; }
void p4784(void) { short t = -129; take_s(t); }
void p4785(void) { take_s(-129); }
short p4786(void) { return -129; }
void p4787(void) { g_s += -129; }
int p4788(short t) { return t == -129; }
void p4789(void) { g_s = 65535; }
void p4790(void) { short t = 65535; take_s(t); }
void p4791(void) { take_s(65535); }
short p4792(void) { return 65535; }
void p4793(void) { g_s += 65535; }
int p4794(short t) { return t == 65535; }
void p4795(void) { g_s = 65536; }
void p4796(void) { short t = 65536; take_s(t); }
void p4797(void) { take_s(65536); }
short p4798(void) { return 65536; }
void p4799(void) { g_s += 65536; }
int p4800(short t) { return t == 65536; }
void p4801(void) { g_s = 0x7fffffff; }
void p4802(void) { short t = 0x7fffffff; take_s(t); }
void p4803(void) { take_s(0x7fffffff); }
short p4804(void) { return 0x7fffffff; }
void p4805(void) { g_s += 0x7fffffff; }
int p4806(short t) { return t == 0x7fffffff; }
void p4807(void) { g_s = 2147483647; }
void p4808(void) { short t = 2147483647; take_s(t); }
void p4809(void) { take_s(2147483647); }
short p4810(void) { return 2147483647; }
void p4811(void) { g_s += 2147483647; }
int p4812(short t) { return t == 2147483647; }
void p4813(void) { g_s = 2147483648; }
void p4814(void) { short t = 2147483648; take_s(t); }
void p4815(void) { take_s(2147483648); }
short p4816(void) { return 2147483648; }
void p4817(void) { g_s += 2147483648; }
int p4818(short t) { return t == 2147483648; }
void p4819(void) { g_s = 4294967295u; }
void p4820(void) { short t = 4294967295u; take_s(t); }
void p4821(void) { take_s(4294967295u); }
short p4822(void) { return 4294967295u; }
void p4823(void) { g_s += 4294967295u; }
int p4824(short t) { return t == 4294967295u; }
void p4825(void) { g_s = 0xffffffffu; }
void p4826(void) { short t = 0xffffffffu; take_s(t); }
void p4827(void) { take_s(0xffffffffu); }
short p4828(void) { return 0xffffffffu; }
void p4829(void) { g_s += 0xffffffffu; }
int p4830(short t) { return t == 0xffffffffu; }
void p4831(void) { g_s = -2147483648; }
void p4832(void) { short t = -2147483648; take_s(t); }
void p4833(void) { take_s(-2147483648); }
short p4834(void) { return -2147483648; }
void p4835(void) { g_s += -2147483648; }
int p4836(short t) { return t == -2147483648; }
void p4837(void) { g_s = 0x100000000; }
void p4838(void) { short t = 0x100000000; take_s(t); }
void p4839(void) { take_s(0x100000000); }
short p4840(void) { return 0x100000000; }
void p4841(void) { g_s += 0x100000000; }
int p4842(short t) { return t == 0x100000000; }
void p4843(void) { g_s = 1e10; }
void p4844(void) { short t = 1e10; take_s(t); }
void p4845(void) { take_s(1e10); }
short p4846(void) { return 1e10; }
void p4847(void) { g_s += 1e10; }
int p4848(short t) { return t == 1e10; }
void p4849(void) { g_s = 1.5; }
void p4850(void) { short t = 1.5; take_s(t); }
void p4851(void) { take_s(1.5); }
short p4852(void) { return 1.5; }
void p4853(void) { g_s += 1.5; }
int p4854(short t) { return t == 1.5; }
void p4855(void) { g_s = 0.5f; }
void p4856(void) { short t = 0.5f; take_s(t); }
void p4857(void) { take_s(0.5f); }
short p4858(void) { return 0.5f; }
void p4859(void) { g_s += 0.5f; }
int p4860(short t) { return t == 0.5f; }
void p4861(void) { g_s = 16777217; }
void p4862(void) { short t = 16777217; take_s(t); }
void p4863(void) { take_s(16777217); }
short p4864(void) { return 16777217; }
void p4865(void) { g_s += 16777217; }
int p4866(short t) { return t == 16777217; }
void p4867(void) { g_s = 1.0; }
void p4868(void) { short t = 1.0; take_s(t); }
void p4869(void) { take_s(1.0); }
short p4870(void) { return 1.0; }
void p4871(void) { g_s += 1.0; }
int p4872(short t) { return t == 1.0; }
void p4873(void) { g_s = -0.0; }
void p4874(void) { short t = -0.0; take_s(t); }
void p4875(void) { take_s(-0.0); }
short p4876(void) { return -0.0; }
void p4877(void) { g_s += -0.0; }
int p4878(short t) { return t == -0.0; }
void p4879(void) { g_s = 'a'; }
void p4880(void) { short t = 'a'; take_s(t); }
void p4881(void) { take_s('a'); }
short p4882(void) { return 'a'; }
void p4883(void) { g_s += 'a'; }
int p4884(short t) { return t == 'a'; }
void p4885(void) { g_s = (2 + 3); }
void p4886(void) { short t = (2 + 3); take_s(t); }
void p4887(void) { take_s((2 + 3)); }
short p4888(void) { return (2 + 3); }
void p4889(void) { g_s += (2 + 3); }
int p4890(short t) { return t == (2 + 3); }
void p4891(void) { g_s = (1 << 31); }
void p4892(void) { short t = (1 << 31); take_s(t); }
void p4893(void) { take_s((1 << 31)); }
short p4894(void) { return (1 << 31); }
void p4895(void) { g_s += (1 << 31); }
int p4896(short t) { return t == (1 << 31); }
void p4897(void) { g_s = (255 + 1); }
void p4898(void) { short t = (255 + 1); take_s(t); }
void p4899(void) { take_s((255 + 1)); }
short p4900(void) { return (255 + 1); }
void p4901(void) { g_s += (255 + 1); }
int p4902(short t) { return t == (255 + 1); }
void p4903(void) { g_s = E2; }
void p4904(void) { short t = E2; take_s(t); }
void p4905(void) { take_s(E2); }
short p4906(void) { return E2; }
void p4907(void) { g_s += E2; }
int p4908(short t) { return t == E2; }
void p4909(void) { g_s = G1; }
void p4910(void) { short t = G1; take_s(t); }
void p4911(void) { take_s(G1); }
short p4912(void) { return G1; }
void p4913(void) { g_s += G1; }
int p4914(short t) { return t == G1; }
void p4915(void) { g_i = 0; }
void p4916(void) { int t = 0; take_i(t); }
void p4917(void) { take_i(0); }
int p4918(void) { return 0; }
void p4919(void) { g_i += 0; }
int p4920(int t) { return t == 0; }
void p4921(void) { g_i = 1; }
void p4922(void) { int t = 1; take_i(t); }
void p4923(void) { take_i(1); }
int p4924(void) { return 1; }
void p4925(void) { g_i += 1; }
int p4926(int t) { return t == 1; }
void p4927(void) { g_i = -1; }
void p4928(void) { int t = -1; take_i(t); }
void p4929(void) { take_i(-1); }
int p4930(void) { return -1; }
void p4931(void) { g_i += -1; }
int p4932(int t) { return t == -1; }
void p4933(void) { g_i = 255; }
void p4934(void) { int t = 255; take_i(t); }
void p4935(void) { take_i(255); }
int p4936(void) { return 255; }
void p4937(void) { g_i += 255; }
int p4938(int t) { return t == 255; }
void p4939(void) { g_i = 256; }
void p4940(void) { int t = 256; take_i(t); }
void p4941(void) { take_i(256); }
int p4942(void) { return 256; }
void p4943(void) { g_i += 256; }
int p4944(int t) { return t == 256; }
void p4945(void) { g_i = -129; }
void p4946(void) { int t = -129; take_i(t); }
void p4947(void) { take_i(-129); }
int p4948(void) { return -129; }
void p4949(void) { g_i += -129; }
int p4950(int t) { return t == -129; }
void p4951(void) { g_i = 65535; }
void p4952(void) { int t = 65535; take_i(t); }
void p4953(void) { take_i(65535); }
int p4954(void) { return 65535; }
void p4955(void) { g_i += 65535; }
int p4956(int t) { return t == 65535; }
void p4957(void) { g_i = 65536; }
void p4958(void) { int t = 65536; take_i(t); }
void p4959(void) { take_i(65536); }
int p4960(void) { return 65536; }
void p4961(void) { g_i += 65536; }
int p4962(int t) { return t == 65536; }
void p4963(void) { g_i = 0x7fffffff; }
void p4964(void) { int t = 0x7fffffff; take_i(t); }
void p4965(void) { take_i(0x7fffffff); }
int p4966(void) { return 0x7fffffff; }
void p4967(void) { g_i += 0x7fffffff; }
int p4968(int t) { return t == 0x7fffffff; }
void p4969(void) { g_i = 2147483647; }
void p4970(void) { int t = 2147483647; take_i(t); }
void p4971(void) { take_i(2147483647); }
int p4972(void) { return 2147483647; }
void p4973(void) { g_i += 2147483647; }
int p4974(int t) { return t == 2147483647; }
void p4975(void) { g_i = 2147483648; }
void p4976(void) { int t = 2147483648; take_i(t); }
void p4977(void) { take_i(2147483648); }
int p4978(void) { return 2147483648; }
void p4979(void) { g_i += 2147483648; }
int p4980(int t) { return t == 2147483648; }
void p4981(void) { g_i = 4294967295u; }
void p4982(void) { int t = 4294967295u; take_i(t); }
void p4983(void) { take_i(4294967295u); }
int p4984(void) { return 4294967295u; }
void p4985(void) { g_i += 4294967295u; }
int p4986(int t) { return t == 4294967295u; }
void p4987(void) { g_i = 0xffffffffu; }
void p4988(void) { int t = 0xffffffffu; take_i(t); }
void p4989(void) { take_i(0xffffffffu); }
int p4990(void) { return 0xffffffffu; }
void p4991(void) { g_i += 0xffffffffu; }
int p4992(int t) { return t == 0xffffffffu; }
void p4993(void) { g_i = -2147483648; }
void p4994(void) { int t = -2147483648; take_i(t); }
void p4995(void) { take_i(-2147483648); }
int p4996(void) { return -2147483648; }
void p4997(void) { g_i += -2147483648; }
int p4998(int t) { return t == -2147483648; }
void p4999(void) { g_i = 0x100000000; }
void p5000(void) { int t = 0x100000000; take_i(t); }
void p5001(void) { take_i(0x100000000); }
int p5002(void) { return 0x100000000; }
void p5003(void) { g_i += 0x100000000; }
int p5004(int t) { return t == 0x100000000; }
void p5005(void) { g_i = 1e10; }
void p5006(void) { int t = 1e10; take_i(t); }
void p5007(void) { take_i(1e10); }
int p5008(void) { return 1e10; }
void p5009(void) { g_i += 1e10; }
int p5010(int t) { return t == 1e10; }
void p5011(void) { g_i = 1.5; }
void p5012(void) { int t = 1.5; take_i(t); }
void p5013(void) { take_i(1.5); }
int p5014(void) { return 1.5; }
void p5015(void) { g_i += 1.5; }
int p5016(int t) { return t == 1.5; }
void p5017(void) { g_i = 0.5f; }
void p5018(void) { int t = 0.5f; take_i(t); }
void p5019(void) { take_i(0.5f); }
int p5020(void) { return 0.5f; }
void p5021(void) { g_i += 0.5f; }
int p5022(int t) { return t == 0.5f; }
void p5023(void) { g_i = 16777217; }
void p5024(void) { int t = 16777217; take_i(t); }
void p5025(void) { take_i(16777217); }
int p5026(void) { return 16777217; }
void p5027(void) { g_i += 16777217; }
int p5028(int t) { return t == 16777217; }
void p5029(void) { g_i = 1.0; }
void p5030(void) { int t = 1.0; take_i(t); }
void p5031(void) { take_i(1.0); }
int p5032(void) { return 1.0; }
void p5033(void) { g_i += 1.0; }
int p5034(int t) { return t == 1.0; }
void p5035(void) { g_i = -0.0; }
void p5036(void) { int t = -0.0; take_i(t); }
void p5037(void) { take_i(-0.0); }
int p5038(void) { return -0.0; }
void p5039(void) { g_i += -0.0; }
int p5040(int t) { return t == -0.0; }
void p5041(void) { g_i = 'a'; }
void p5042(void) { int t = 'a'; take_i(t); }
void p5043(void) { take_i('a'); }
int p5044(void) { return 'a'; }
void p5045(void) { g_i += 'a'; }
int p5046(int t) { return t == 'a'; }
void p5047(void) { g_i = (2 + 3); }
void p5048(void) { int t = (2 + 3); take_i(t); }
void p5049(void) { take_i((2 + 3)); }
int p5050(void) { return (2 + 3); }
void p5051(void) { g_i += (2 + 3); }
int p5052(int t) { return t == (2 + 3); }
void p5053(void) { g_i = (1 << 31); }
void p5054(void) { int t = (1 << 31); take_i(t); }
void p5055(void) { take_i((1 << 31)); }
int p5056(void) { return (1 << 31); }
void p5057(void) { g_i += (1 << 31); }
int p5058(int t) { return t == (1 << 31); }
void p5059(void) { g_i = (255 + 1); }
void p5060(void) { int t = (255 + 1); take_i(t); }
void p5061(void) { take_i((255 + 1)); }
int p5062(void) { return (255 + 1); }
void p5063(void) { g_i += (255 + 1); }
int p5064(int t) { return t == (255 + 1); }
void p5065(void) { g_i = E2; }
void p5066(void) { int t = E2; take_i(t); }
void p5067(void) { take_i(E2); }
int p5068(void) { return E2; }
void p5069(void) { g_i += E2; }
int p5070(int t) { return t == E2; }
void p5071(void) { g_i = G1; }
void p5072(void) { int t = G1; take_i(t); }
void p5073(void) { take_i(G1); }
int p5074(void) { return G1; }
void p5075(void) { g_i += G1; }
int p5076(int t) { return t == G1; }
void p5077(void) { g_u = 0; }
void p5078(void) { unsigned t = 0; take_u(t); }
void p5079(void) { take_u(0); }
unsigned p5080(void) { return 0; }
void p5081(void) { g_u += 0; }
int p5082(unsigned t) { return t == 0; }
void p5083(void) { g_u = 1; }
void p5084(void) { unsigned t = 1; take_u(t); }
void p5085(void) { take_u(1); }
unsigned p5086(void) { return 1; }
void p5087(void) { g_u += 1; }
int p5088(unsigned t) { return t == 1; }
void p5089(void) { g_u = -1; }
void p5090(void) { unsigned t = -1; take_u(t); }
void p5091(void) { take_u(-1); }
unsigned p5092(void) { return -1; }
void p5093(void) { g_u += -1; }
int p5094(unsigned t) { return t == -1; }
void p5095(void) { g_u = 255; }
void p5096(void) { unsigned t = 255; take_u(t); }
void p5097(void) { take_u(255); }
unsigned p5098(void) { return 255; }
void p5099(void) { g_u += 255; }
int p5100(unsigned t) { return t == 255; }
void p5101(void) { g_u = 256; }
void p5102(void) { unsigned t = 256; take_u(t); }
void p5103(void) { take_u(256); }
unsigned p5104(void) { return 256; }
void p5105(void) { g_u += 256; }
int p5106(unsigned t) { return t == 256; }
void p5107(void) { g_u = -129; }
void p5108(void) { unsigned t = -129; take_u(t); }
void p5109(void) { take_u(-129); }
unsigned p5110(void) { return -129; }
void p5111(void) { g_u += -129; }
int p5112(unsigned t) { return t == -129; }
void p5113(void) { g_u = 65535; }
void p5114(void) { unsigned t = 65535; take_u(t); }
void p5115(void) { take_u(65535); }
unsigned p5116(void) { return 65535; }
void p5117(void) { g_u += 65535; }
int p5118(unsigned t) { return t == 65535; }
void p5119(void) { g_u = 65536; }
void p5120(void) { unsigned t = 65536; take_u(t); }
void p5121(void) { take_u(65536); }
unsigned p5122(void) { return 65536; }
void p5123(void) { g_u += 65536; }
int p5124(unsigned t) { return t == 65536; }
void p5125(void) { g_u = 0x7fffffff; }
void p5126(void) { unsigned t = 0x7fffffff; take_u(t); }
void p5127(void) { take_u(0x7fffffff); }
unsigned p5128(void) { return 0x7fffffff; }
void p5129(void) { g_u += 0x7fffffff; }
int p5130(unsigned t) { return t == 0x7fffffff; }
void p5131(void) { g_u = 2147483647; }
void p5132(void) { unsigned t = 2147483647; take_u(t); }
void p5133(void) { take_u(2147483647); }
unsigned p5134(void) { return 2147483647; }
void p5135(void) { g_u += 2147483647; }
int p5136(unsigned t) { return t == 2147483647; }
void p5137(void) { g_u = 2147483648; }
void p5138(void) { unsigned t = 2147483648; take_u(t); }
void p5139(void) { take_u(2147483648); }
unsigned p5140(void) { return 2147483648; }
void p5141(void) { g_u += 2147483648; }
int p5142(unsigned t) { return t == 2147483648; }
void p5143(void) { g_u = 4294967295u; }
void p5144(void) { unsigned t = 4294967295u; take_u(t); }
void p5145(void) { take_u(4294967295u); }
unsigned p5146(void) { return 4294967295u; }
void p5147(void) { g_u += 4294967295u; }
int p5148(unsigned t) { return t == 4294967295u; }
void p5149(void) { g_u = 0xffffffffu; }
void p5150(void) { unsigned t = 0xffffffffu; take_u(t); }
void p5151(void) { take_u(0xffffffffu); }
unsigned p5152(void) { return 0xffffffffu; }
void p5153(void) { g_u += 0xffffffffu; }
int p5154(unsigned t) { return t == 0xffffffffu; }
void p5155(void) { g_u = -2147483648; }
void p5156(void) { unsigned t = -2147483648; take_u(t); }
void p5157(void) { take_u(-2147483648); }
unsigned p5158(void) { return -2147483648; }
void p5159(void) { g_u += -2147483648; }
int p5160(unsigned t) { return t == -2147483648; }
void p5161(void) { g_u = 0x100000000; }
void p5162(void) { unsigned t = 0x100000000; take_u(t); }
void p5163(void) { take_u(0x100000000); }
unsigned p5164(void) { return 0x100000000; }
void p5165(void) { g_u += 0x100000000; }
int p5166(unsigned t) { return t == 0x100000000; }
void p5167(void) { g_u = 1e10; }
void p5168(void) { unsigned t = 1e10; take_u(t); }
void p5169(void) { take_u(1e10); }
unsigned p5170(void) { return 1e10; }
void p5171(void) { g_u += 1e10; }
int p5172(unsigned t) { return t == 1e10; }
void p5173(void) { g_u = 1.5; }
void p5174(void) { unsigned t = 1.5; take_u(t); }
void p5175(void) { take_u(1.5); }
unsigned p5176(void) { return 1.5; }
void p5177(void) { g_u += 1.5; }
int p5178(unsigned t) { return t == 1.5; }
void p5179(void) { g_u = 0.5f; }
void p5180(void) { unsigned t = 0.5f; take_u(t); }
void p5181(void) { take_u(0.5f); }
unsigned p5182(void) { return 0.5f; }
void p5183(void) { g_u += 0.5f; }
int p5184(unsigned t) { return t == 0.5f; }
void p5185(void) { g_u = 16777217; }
void p5186(void) { unsigned t = 16777217; take_u(t); }
void p5187(void) { take_u(16777217); }
unsigned p5188(void) { return 16777217; }
void p5189(void) { g_u += 16777217; }
int p5190(unsigned t) { return t == 16777217; }
void p5191(void) { g_u = 1.0; }
void p5192(void) { unsigned t = 1.0; take_u(t); }
void p5193(void) { take_u(1.0); }
unsigned p5194(void) { return 1.0; }
void p5195(void) { g_u += 1.0; }
int p5196(unsigned t) { return t == 1.0; }
void p5197(void) { g_u = -0.0; }
void p5198(void) { unsigned t = -0.0; take_u(t); }
void p5199(void) { take_u(-0.0); }
unsigned p5200(void) { return -0.0; }
void p5201(void) { g_u += -0.0; }
int p5202(unsigned t) { return t == -0.0; }
void p5203(void) { g_u = 'a'; }
void p5204(void) { unsigned t = 'a'; take_u(t); }
void p5205(void) { take_u('a'); }
unsigned p5206(void) { return 'a'; }
void p5207(void) { g_u += 'a'; }
int p5208(unsigned t) { return t == 'a'; }
void p5209(void) { g_u = (2 + 3); }
void p5210(void) { unsigned t = (2 + 3); take_u(t); }
void p5211(void) { take_u((2 + 3)); }
unsigned p5212(void) { return (2 + 3); }
void p5213(void) { g_u += (2 + 3); }
int p5214(unsigned t) { return t == (2 + 3); }
void p5215(void) { g_u = (1 << 31); }
void p5216(void) { unsigned t = (1 << 31); take_u(t); }
void p5217(void) { take_u((1 << 31)); }
unsigned p5218(void) { return (1 << 31); }
void p5219(void) { g_u += (1 << 31); }
int p5220(unsigned t) { return t == (1 << 31); }
void p5221(void) { g_u = (255 + 1); }
void p5222(void) { unsigned t = (255 + 1); take_u(t); }
void p5223(void) { take_u((255 + 1)); }
unsigned p5224(void) { return (255 + 1); }
void p5225(void) { g_u += (255 + 1); }
int p5226(unsigned t) { return t == (255 + 1); }
void p5227(void) { g_u = E2; }
void p5228(void) { unsigned t = E2; take_u(t); }
void p5229(void) { take_u(E2); }
unsigned p5230(void) { return E2; }
void p5231(void) { g_u += E2; }
int p5232(unsigned t) { return t == E2; }
void p5233(void) { g_u = G1; }
void p5234(void) { unsigned t = G1; take_u(t); }
void p5235(void) { take_u(G1); }
unsigned p5236(void) { return G1; }
void p5237(void) { g_u += G1; }
int p5238(unsigned t) { return t == G1; }
void p5239(void) { g_l = 0; }
void p5240(void) { long t = 0; take_l(t); }
void p5241(void) { take_l(0); }
long p5242(void) { return 0; }
void p5243(void) { g_l += 0; }
int p5244(long t) { return t == 0; }
void p5245(void) { g_l = 1; }
void p5246(void) { long t = 1; take_l(t); }
void p5247(void) { take_l(1); }
long p5248(void) { return 1; }
void p5249(void) { g_l += 1; }
int p5250(long t) { return t == 1; }
void p5251(void) { g_l = -1; }
void p5252(void) { long t = -1; take_l(t); }
void p5253(void) { take_l(-1); }
long p5254(void) { return -1; }
void p5255(void) { g_l += -1; }
int p5256(long t) { return t == -1; }
void p5257(void) { g_l = 255; }
void p5258(void) { long t = 255; take_l(t); }
void p5259(void) { take_l(255); }
long p5260(void) { return 255; }
void p5261(void) { g_l += 255; }
int p5262(long t) { return t == 255; }
void p5263(void) { g_l = 256; }
void p5264(void) { long t = 256; take_l(t); }
void p5265(void) { take_l(256); }
long p5266(void) { return 256; }
void p5267(void) { g_l += 256; }
int p5268(long t) { return t == 256; }
void p5269(void) { g_l = -129; }
void p5270(void) { long t = -129; take_l(t); }
void p5271(void) { take_l(-129); }
long p5272(void) { return -129; }
void p5273(void) { g_l += -129; }
int p5274(long t) { return t == -129; }
void p5275(void) { g_l = 65535; }
void p5276(void) { long t = 65535; take_l(t); }
void p5277(void) { take_l(65535); }
long p5278(void) { return 65535; }
void p5279(void) { g_l += 65535; }
int p5280(long t) { return t == 65535; }
void p5281(void) { g_l = 65536; }
void p5282(void) { long t = 65536; take_l(t); }
void p5283(void) { take_l(65536); }
long p5284(void) { return 65536; }
void p5285(void) { g_l += 65536; }
int p5286(long t) { return t == 65536; }
void p5287(void) { g_l = 0x7fffffff; }
void p5288(void) { long t = 0x7fffffff; take_l(t); }
void p5289(void) { take_l(0x7fffffff); }
long p5290(void) { return 0x7fffffff; }
void p5291(void) { g_l += 0x7fffffff; }
int p5292(long t) { return t == 0x7fffffff; }
void p5293(void) { g_l = 2147483647; }
void p5294(void) { long t = 2147483647; take_l(t); }
void p5295(void) { take_l(2147483647); }
long p5296(void) { return 2147483647; }
void p5297(void) { g_l += 2147483647; }
int p5298(long t) { return t == 2147483647; }
void p5299(void) { g_l = 2147483648; }
void p5300(void) { long t = 2147483648; take_l(t); }
void p5301(void) { take_l(2147483648); }
long p5302(void) { return 2147483648; }
void p5303(void) { g_l += 2147483648; }
int p5304(long t) { return t == 2147483648; }
void p5305(void) { g_l = 4294967295u; }
void p5306(void) { long t = 4294967295u; take_l(t); }
void p5307(void) { take_l(4294967295u); }
long p5308(void) { return 4294967295u; }
void p5309(void) { g_l += 4294967295u; }
int p5310(long t) { return t == 4294967295u; }
void p5311(void) { g_l = 0xffffffffu; }
void p5312(void) { long t = 0xffffffffu; take_l(t); }
void p5313(void) { take_l(0xffffffffu); }
long p5314(void) { return 0xffffffffu; }
void p5315(void) { g_l += 0xffffffffu; }
int p5316(long t) { return t == 0xffffffffu; }
void p5317(void) { g_l = -2147483648; }
void p5318(void) { long t = -2147483648; take_l(t); }
void p5319(void) { take_l(-2147483648); }
long p5320(void) { return -2147483648; }
void p5321(void) { g_l += -2147483648; }
int p5322(long t) { return t == -2147483648; }
void p5323(void) { g_l = 0x100000000; }
void p5324(void) { long t = 0x100000000; take_l(t); }
void p5325(void) { take_l(0x100000000); }
long p5326(void) { return 0x100000000; }
void p5327(void) { g_l += 0x100000000; }
int p5328(long t) { return t == 0x100000000; }
void p5329(void) { g_l = 1e10; }
void p5330(void) { long t = 1e10; take_l(t); }
void p5331(void) { take_l(1e10); }
long p5332(void) { return 1e10; }
void p5333(void) { g_l += 1e10; }
int p5334(long t) { return t == 1e10; }
void p5335(void) { g_l = 1.5; }
void p5336(void) { long t = 1.5; take_l(t); }
void p5337(void) { take_l(1.5); }
long p5338(void) { return 1.5; }
void p5339(void) { g_l += 1.5; }
int p5340(long t) { return t == 1.5; }
void p5341(void) { g_l = 0.5f; }
void p5342(void) { long t = 0.5f; take_l(t); }
void p5343(void) { take_l(0.5f); }
long p5344(void) { return 0.5f; }
void p5345(void) { g_l += 0.5f; }
int p5346(long t) { return t == 0.5f; }
void p5347(void) { g_l = 16777217; }
void p5348(void) { long t = 16777217; take_l(t); }
void p5349(void) { take_l(16777217); }
long p5350(void) { return 16777217; }
void p5351(void) { g_l += 16777217; }
int p5352(long t) { return t == 16777217; }
void p5353(void) { g_l = 1.0; }
void p5354(void) { long t = 1.0; take_l(t); }
void p5355(void) { take_l(1.0); }
long p5356(void) { return 1.0; }
void p5357(void) { g_l += 1.0; }
int p5358(long t) { return t == 1.0; }
void p5359(void) { g_l = -0.0; }
void p5360(void) { long t = -0.0; take_l(t); }
void p5361(void) { take_l(-0.0); }
long p5362(void) { return -0.0; }
void p5363(void) { g_l += -0.0; }
int p5364(long t) { return t == -0.0; }
void p5365(void) { g_l = 'a'; }
void p5366(void) { long t = 'a'; take_l(t); }
void p5367(void) { take_l('a'); }
long p5368(void) { return 'a'; }
void p5369(void) { g_l += 'a'; }
int p5370(long t) { return t == 'a'; }
void p5371(void) { g_l = (2 + 3); }
void p5372(void) { long t = (2 + 3); take_l(t); }
void p5373(void) { take_l((2 + 3)); }
long p5374(void) { return (2 + 3); }
void p5375(void) { g_l += (2 + 3); }
int p5376(long t) { return t == (2 + 3); }
void p5377(void) { g_l = (1 << 31); }
void p5378(void) { long t = (1 << 31); take_l(t); }
void p5379(void) { take_l((1 << 31)); }
long p5380(void) { return (1 << 31); }
void p5381(void) { g_l += (1 << 31); }
int p5382(long t) { return t == (1 << 31); }
void p5383(void) { g_l = (255 + 1); }
void p5384(void) { long t = (255 + 1); take_l(t); }
void p5385(void) { take_l((255 + 1)); }
long p5386(void) { return (255 + 1); }
void p5387(void) { g_l += (255 + 1); }
int p5388(long t) { return t == (255 + 1); }
void p5389(void) { g_l = E2; }
void p5390(void) { long t = E2; take_l(t); }
void p5391(void) { take_l(E2); }
long p5392(void) { return E2; }
void p5393(void) { g_l += E2; }
int p5394(long t) { return t == E2; }
void p5395(void) { g_l = G1; }
void p5396(void) { long t = G1; take_l(t); }
void p5397(void) { take_l(G1); }
long p5398(void) { return G1; }
void p5399(void) { g_l += G1; }
int p5400(long t) { return t == G1; }
void p5401(void) { g_ul = 0; }
void p5402(void) { unsigned long t = 0; take_ul(t); }
void p5403(void) { take_ul(0); }
unsigned long p5404(void) { return 0; }
void p5405(void) { g_ul += 0; }
int p5406(unsigned long t) { return t == 0; }
void p5407(void) { g_ul = 1; }
void p5408(void) { unsigned long t = 1; take_ul(t); }
void p5409(void) { take_ul(1); }
unsigned long p5410(void) { return 1; }
void p5411(void) { g_ul += 1; }
int p5412(unsigned long t) { return t == 1; }
void p5413(void) { g_ul = -1; }
void p5414(void) { unsigned long t = -1; take_ul(t); }
void p5415(void) { take_ul(-1); }
unsigned long p5416(void) { return -1; }
void p5417(void) { g_ul += -1; }
int p5418(unsigned long t) { return t == -1; }
void p5419(void) { g_ul = 255; }
void p5420(void) { unsigned long t = 255; take_ul(t); }
void p5421(void) { take_ul(255); }
unsigned long p5422(void) { return 255; }
void p5423(void) { g_ul += 255; }
int p5424(unsigned long t) { return t == 255; }
void p5425(void) { g_ul = 256; }
void p5426(void) { unsigned long t = 256; take_ul(t); }
void p5427(void) { take_ul(256); }
unsigned long p5428(void) { return 256; }
void p5429(void) { g_ul += 256; }
int p5430(unsigned long t) { return t == 256; }
void p5431(void) { g_ul = -129; }
void p5432(void) { unsigned long t = -129; take_ul(t); }
void p5433(void) { take_ul(-129); }
unsigned long p5434(void) { return -129; }
void p5435(void) { g_ul += -129; }
int p5436(unsigned long t) { return t == -129; }
void p5437(void) { g_ul = 65535; }
void p5438(void) { unsigned long t = 65535; take_ul(t); }
void p5439(void) { take_ul(65535); }
unsigned long p5440(void) { return 65535; }
void p5441(void) { g_ul += 65535; }
int p5442(unsigned long t) { return t == 65535; }
void p5443(void) { g_ul = 65536; }
void p5444(void) { unsigned long t = 65536; take_ul(t); }
void p5445(void) { take_ul(65536); }
unsigned long p5446(void) { return 65536; }
void p5447(void) { g_ul += 65536; }
int p5448(unsigned long t) { return t == 65536; }
void p5449(void) { g_ul = 0x7fffffff; }
void p5450(void) { unsigned long t = 0x7fffffff; take_ul(t); }
void p5451(void) { take_ul(0x7fffffff); }
unsigned long p5452(void) { return 0x7fffffff; }
void p5453(void) { g_ul += 0x7fffffff; }
int p5454(unsigned long t) { return t == 0x7fffffff; }
void p5455(void) { g_ul = 2147483647; }
void p5456(void) { unsigned long t = 2147483647; take_ul(t); }
void p5457(void) { take_ul(2147483647); }
unsigned long p5458(void) { return 2147483647; }
void p5459(void) { g_ul += 2147483647; }
int p5460(unsigned long t) { return t == 2147483647; }
void p5461(void) { g_ul = 2147483648; }
void p5462(void) { unsigned long t = 2147483648; take_ul(t); }
void p5463(void) { take_ul(2147483648); }
unsigned long p5464(void) { return 2147483648; }
void p5465(void) { g_ul += 2147483648; }
int p5466(unsigned long t) { return t == 2147483648; }
void p5467(void) { g_ul = 4294967295u; }
void p5468(void) { unsigned long t = 4294967295u; take_ul(t); }
void p5469(void) { take_ul(4294967295u); }
unsigned long p5470(void) { return 4294967295u; }
void p5471(void) { g_ul += 4294967295u; }
int p5472(unsigned long t) { return t == 4294967295u; }
void p5473(void) { g_ul = 0xffffffffu; }
void p5474(void) { unsigned long t = 0xffffffffu; take_ul(t); }
void p5475(void) { take_ul(0xffffffffu); }
unsigned long p5476(void) { return 0xffffffffu; }
void p5477(void) { g_ul += 0xffffffffu; }
int p5478(unsigned long t) { return t == 0xffffffffu; }
void p5479(void) { g_ul = -2147483648; }
void p5480(void) { unsigned long t = -2147483648; take_ul(t); }
void p5481(void) { take_ul(-2147483648); }
unsigned long p5482(void) { return -2147483648; }
void p5483(void) { g_ul += -2147483648; }
int p5484(unsigned long t) { return t == -2147483648; }
void p5485(void) { g_ul = 0x100000000; }
void p5486(void) { unsigned long t = 0x100000000; take_ul(t); }
void p5487(void) { take_ul(0x100000000); }
unsigned long p5488(void) { return 0x100000000; }
void p5489(void) { g_ul += 0x100000000; }
int p5490(unsigned long t) { return t == 0x100000000; }
void p5491(void) { g_ul = 1e10; }
void p5492(void) { unsigned long t = 1e10; take_ul(t); }
void p5493(void) { take_ul(1e10); }
unsigned long p5494(void) { return 1e10; }
void p5495(void) { g_ul += 1e10; }
int p5496(unsigned long t) { return t == 1e10; }
void p5497(void) { g_ul = 1.5; }
void p5498(void) { unsigned long t = 1.5; take_ul(t); }
void p5499(void) { take_ul(1.5); }
unsigned long p5500(void) { return 1.5; }
void p5501(void) { g_ul += 1.5; }
int p5502(unsigned long t) { return t == 1.5; }
void p5503(void) { g_ul = 0.5f; }
void p5504(void) { unsigned long t = 0.5f; take_ul(t); }
void p5505(void) { take_ul(0.5f); }
unsigned long p5506(void) { return 0.5f; }
void p5507(void) { g_ul += 0.5f; }
int p5508(unsigned long t) { return t == 0.5f; }
void p5509(void) { g_ul = 16777217; }
void p5510(void) { unsigned long t = 16777217; take_ul(t); }
void p5511(void) { take_ul(16777217); }
unsigned long p5512(void) { return 16777217; }
void p5513(void) { g_ul += 16777217; }
int p5514(unsigned long t) { return t == 16777217; }
void p5515(void) { g_ul = 1.0; }
void p5516(void) { unsigned long t = 1.0; take_ul(t); }
void p5517(void) { take_ul(1.0); }
unsigned long p5518(void) { return 1.0; }
void p5519(void) { g_ul += 1.0; }
int p5520(unsigned long t) { return t == 1.0; }
void p5521(void) { g_ul = -0.0; }
void p5522(void) { unsigned long t = -0.0; take_ul(t); }
void p5523(void) { take_ul(-0.0); }
unsigned long p5524(void) { return -0.0; }
void p5525(void) { g_ul += -0.0; }
int p5526(unsigned long t) { return t == -0.0; }
void p5527(void) { g_ul = 'a'; }
void p5528(void) { unsigned long t = 'a'; take_ul(t); }
void p5529(void) { take_ul('a'); }
unsigned long p5530(void) { return 'a'; }
void p5531(void) { g_ul += 'a'; }
int p5532(unsigned long t) { return t == 'a'; }
void p5533(void) { g_ul = (2 + 3); }
void p5534(void) { unsigned long t = (2 + 3); take_ul(t); }
void p5535(void) { take_ul((2 + 3)); }
unsigned long p5536(void) { return (2 + 3); }
void p5537(void) { g_ul += (2 + 3); }
int p5538(unsigned long t) { return t == (2 + 3); }
void p5539(void) { g_ul = (1 << 31); }
void p5540(void) { unsigned long t = (1 << 31); take_ul(t); }
void p5541(void) { take_ul((1 << 31)); }
unsigned long p5542(void) { return (1 << 31); }
void p5543(void) { g_ul += (1 << 31); }
int p5544(unsigned long t) { return t == (1 << 31); }
void p5545(void) { g_ul = (255 + 1); }
void p5546(void) { unsigned long t = (255 + 1); take_ul(t); }
void p5547(void) { take_ul((255 + 1)); }
unsigned long p5548(void) { return (255 + 1); }
void p5549(void) { g_ul += (255 + 1); }
int p5550(unsigned long t) { return t == (255 + 1); }
void p5551(void) { g_ul = E2; }
void p5552(void) { unsigned long t = E2; take_ul(t); }
void p5553(void) { take_ul(E2); }
unsigned long p5554(void) { return E2; }
void p5555(void) { g_ul += E2; }
int p5556(unsigned long t) { return t == E2; }
void p5557(void) { g_ul = G1; }
void p5558(void) { unsigned long t = G1; take_ul(t); }
void p5559(void) { take_ul(G1); }
unsigned long p5560(void) { return G1; }
void p5561(void) { g_ul += G1; }
int p5562(unsigned long t) { return t == G1; }
void p5563(void) { g_e = 0; }
void p5564(void) { enum E t = 0; take_e(t); }
void p5565(void) { take_e(0); }
enum E p5566(void) { return 0; }
void p5567(void) { g_e += 0; }
int p5568(enum E t) { return t == 0; }
void p5569(void) { g_e = 1; }
void p5570(void) { enum E t = 1; take_e(t); }
void p5571(void) { take_e(1); }
enum E p5572(void) { return 1; }
void p5573(void) { g_e += 1; }
int p5574(enum E t) { return t == 1; }
void p5575(void) { g_e = -1; }
void p5576(void) { enum E t = -1; take_e(t); }
void p5577(void) { take_e(-1); }
enum E p5578(void) { return -1; }
void p5579(void) { g_e += -1; }
int p5580(enum E t) { return t == -1; }
void p5581(void) { g_e = 255; }
void p5582(void) { enum E t = 255; take_e(t); }
void p5583(void) { take_e(255); }
enum E p5584(void) { return 255; }
void p5585(void) { g_e += 255; }
int p5586(enum E t) { return t == 255; }
void p5587(void) { g_e = 256; }
void p5588(void) { enum E t = 256; take_e(t); }
void p5589(void) { take_e(256); }
enum E p5590(void) { return 256; }
void p5591(void) { g_e += 256; }
int p5592(enum E t) { return t == 256; }
void p5593(void) { g_e = -129; }
void p5594(void) { enum E t = -129; take_e(t); }
void p5595(void) { take_e(-129); }
enum E p5596(void) { return -129; }
void p5597(void) { g_e += -129; }
int p5598(enum E t) { return t == -129; }
void p5599(void) { g_e = 65535; }
void p5600(void) { enum E t = 65535; take_e(t); }
void p5601(void) { take_e(65535); }
enum E p5602(void) { return 65535; }
void p5603(void) { g_e += 65535; }
int p5604(enum E t) { return t == 65535; }
void p5605(void) { g_e = 65536; }
void p5606(void) { enum E t = 65536; take_e(t); }
void p5607(void) { take_e(65536); }
enum E p5608(void) { return 65536; }
void p5609(void) { g_e += 65536; }
int p5610(enum E t) { return t == 65536; }
void p5611(void) { g_e = 0x7fffffff; }
void p5612(void) { enum E t = 0x7fffffff; take_e(t); }
void p5613(void) { take_e(0x7fffffff); }
enum E p5614(void) { return 0x7fffffff; }
void p5615(void) { g_e += 0x7fffffff; }
int p5616(enum E t) { return t == 0x7fffffff; }
void p5617(void) { g_e = 2147483647; }
void p5618(void) { enum E t = 2147483647; take_e(t); }
void p5619(void) { take_e(2147483647); }
enum E p5620(void) { return 2147483647; }
void p5621(void) { g_e += 2147483647; }
int p5622(enum E t) { return t == 2147483647; }
void p5623(void) { g_e = 2147483648; }
void p5624(void) { enum E t = 2147483648; take_e(t); }
void p5625(void) { take_e(2147483648); }
enum E p5626(void) { return 2147483648; }
void p5627(void) { g_e += 2147483648; }
int p5628(enum E t) { return t == 2147483648; }
void p5629(void) { g_e = 4294967295u; }
void p5630(void) { enum E t = 4294967295u; take_e(t); }
void p5631(void) { take_e(4294967295u); }
enum E p5632(void) { return 4294967295u; }
void p5633(void) { g_e += 4294967295u; }
int p5634(enum E t) { return t == 4294967295u; }
void p5635(void) { g_e = 0xffffffffu; }
void p5636(void) { enum E t = 0xffffffffu; take_e(t); }
void p5637(void) { take_e(0xffffffffu); }
enum E p5638(void) { return 0xffffffffu; }
void p5639(void) { g_e += 0xffffffffu; }
int p5640(enum E t) { return t == 0xffffffffu; }
void p5641(void) { g_e = -2147483648; }
void p5642(void) { enum E t = -2147483648; take_e(t); }
void p5643(void) { take_e(-2147483648); }
enum E p5644(void) { return -2147483648; }
void p5645(void) { g_e += -2147483648; }
int p5646(enum E t) { return t == -2147483648; }
void p5647(void) { g_e = 0x100000000; }
void p5648(void) { enum E t = 0x100000000; take_e(t); }
void p5649(void) { take_e(0x100000000); }
enum E p5650(void) { return 0x100000000; }
void p5651(void) { g_e += 0x100000000; }
int p5652(enum E t) { return t == 0x100000000; }
void p5653(void) { g_e = 1e10; }
void p5654(void) { enum E t = 1e10; take_e(t); }
void p5655(void) { take_e(1e10); }
enum E p5656(void) { return 1e10; }
void p5657(void) { g_e += 1e10; }
int p5658(enum E t) { return t == 1e10; }
void p5659(void) { g_e = 1.5; }
void p5660(void) { enum E t = 1.5; take_e(t); }
void p5661(void) { take_e(1.5); }
enum E p5662(void) { return 1.5; }
void p5663(void) { g_e += 1.5; }
int p5664(enum E t) { return t == 1.5; }
void p5665(void) { g_e = 0.5f; }
void p5666(void) { enum E t = 0.5f; take_e(t); }
void p5667(void) { take_e(0.5f); }
enum E p5668(void) { return 0.5f; }
void p5669(void) { g_e += 0.5f; }
int p5670(enum E t) { return t == 0.5f; }
void p5671(void) { g_e = 16777217; }
void p5672(void) { enum E t = 16777217; take_e(t); }
void p5673(void) { take_e(16777217); }
enum E p5674(void) { return 16777217; }
void p5675(void) { g_e += 16777217; }
int p5676(enum E t) { return t == 16777217; }
void p5677(void) { g_e = 1.0; }
void p5678(void) { enum E t = 1.0; take_e(t); }
void p5679(void) { take_e(1.0); }
enum E p5680(void) { return 1.0; }
void p5681(void) { g_e += 1.0; }
int p5682(enum E t) { return t == 1.0; }
void p5683(void) { g_e = -0.0; }
void p5684(void) { enum E t = -0.0; take_e(t); }
void p5685(void) { take_e(-0.0); }
enum E p5686(void) { return -0.0; }
void p5687(void) { g_e += -0.0; }
int p5688(enum E t) { return t == -0.0; }
void p5689(void) { g_e = 'a'; }
void p5690(void) { enum E t = 'a'; take_e(t); }
void p5691(void) { take_e('a'); }
enum E p5692(void) { return 'a'; }
void p5693(void) { g_e += 'a'; }
int p5694(enum E t) { return t == 'a'; }
void p5695(void) { g_e = (2 + 3); }
void p5696(void) { enum E t = (2 + 3); take_e(t); }
void p5697(void) { take_e((2 + 3)); }
enum E p5698(void) { return (2 + 3); }
void p5699(void) { g_e += (2 + 3); }
int p5700(enum E t) { return t == (2 + 3); }
void p5701(void) { g_e = (1 << 31); }
void p5702(void) { enum E t = (1 << 31); take_e(t); }
void p5703(void) { take_e((1 << 31)); }
enum E p5704(void) { return (1 << 31); }
void p5705(void) { g_e += (1 << 31); }
int p5706(enum E t) { return t == (1 << 31); }
void p5707(void) { g_e = (255 + 1); }
void p5708(void) { enum E t = (255 + 1); take_e(t); }
void p5709(void) { take_e((255 + 1)); }
enum E p5710(void) { return (255 + 1); }
void p5711(void) { g_e += (255 + 1); }
int p5712(enum E t) { return t == (255 + 1); }
void p5713(void) { g_e = E2; }
void p5714(void) { enum E t = E2; take_e(t); }
void p5715(void) { take_e(E2); }
enum E p5716(void) { return E2; }
void p5717(void) { g_e += E2; }
int p5718(enum E t) { return t == E2; }
void p5719(void) { g_e = G1; }
void p5720(void) { enum E t = G1; take_e(t); }
void p5721(void) { take_e(G1); }
enum E p5722(void) { return G1; }
void p5723(void) { g_e += G1; }
int p5724(enum E t) { return t == G1; }
void p5725(void) { g_f = 0; }
void p5726(void) { float t = 0; take_f(t); }
void p5727(void) { take_f(0); }
float p5728(void) { return 0; }
void p5729(void) { g_f += 0; }
int p5730(float t) { return t == 0; }
void p5731(void) { g_f = 1; }
void p5732(void) { float t = 1; take_f(t); }
void p5733(void) { take_f(1); }
float p5734(void) { return 1; }
void p5735(void) { g_f += 1; }
int p5736(float t) { return t == 1; }
void p5737(void) { g_f = -1; }
void p5738(void) { float t = -1; take_f(t); }
void p5739(void) { take_f(-1); }
float p5740(void) { return -1; }
void p5741(void) { g_f += -1; }
int p5742(float t) { return t == -1; }
void p5743(void) { g_f = 255; }
void p5744(void) { float t = 255; take_f(t); }
void p5745(void) { take_f(255); }
float p5746(void) { return 255; }
void p5747(void) { g_f += 255; }
int p5748(float t) { return t == 255; }
void p5749(void) { g_f = 256; }
void p5750(void) { float t = 256; take_f(t); }
void p5751(void) { take_f(256); }
float p5752(void) { return 256; }
void p5753(void) { g_f += 256; }
int p5754(float t) { return t == 256; }
void p5755(void) { g_f = -129; }
void p5756(void) { float t = -129; take_f(t); }
void p5757(void) { take_f(-129); }
float p5758(void) { return -129; }
void p5759(void) { g_f += -129; }
int p5760(float t) { return t == -129; }
void p5761(void) { g_f = 65535; }
void p5762(void) { float t = 65535; take_f(t); }
void p5763(void) { take_f(65535); }
float p5764(void) { return 65535; }
void p5765(void) { g_f += 65535; }
int p5766(float t) { return t == 65535; }
void p5767(void) { g_f = 65536; }
void p5768(void) { float t = 65536; take_f(t); }
void p5769(void) { take_f(65536); }
float p5770(void) { return 65536; }
void p5771(void) { g_f += 65536; }
int p5772(float t) { return t == 65536; }
void p5773(void) { g_f = 0x7fffffff; }
void p5774(void) { float t = 0x7fffffff; take_f(t); }
void p5775(void) { take_f(0x7fffffff); }
float p5776(void) { return 0x7fffffff; }
void p5777(void) { g_f += 0x7fffffff; }
int p5778(float t) { return t == 0x7fffffff; }
void p5779(void) { g_f = 2147483647; }
void p5780(void) { float t = 2147483647; take_f(t); }
void p5781(void) { take_f(2147483647); }
float p5782(void) { return 2147483647; }
void p5783(void) { g_f += 2147483647; }
int p5784(float t) { return t == 2147483647; }
void p5785(void) { g_f = 2147483648; }
void p5786(void) { float t = 2147483648; take_f(t); }
void p5787(void) { take_f(2147483648); }
float p5788(void) { return 2147483648; }
void p5789(void) { g_f += 2147483648; }
int p5790(float t) { return t == 2147483648; }
void p5791(void) { g_f = 4294967295u; }
void p5792(void) { float t = 4294967295u; take_f(t); }
void p5793(void) { take_f(4294967295u); }
float p5794(void) { return 4294967295u; }
void p5795(void) { g_f += 4294967295u; }
int p5796(float t) { return t == 4294967295u; }
void p5797(void) { g_f = 0xffffffffu; }
void p5798(void) { float t = 0xffffffffu; take_f(t); }
void p5799(void) { take_f(0xffffffffu); }
float p5800(void) { return 0xffffffffu; }
void p5801(void) { g_f += 0xffffffffu; }
int p5802(float t) { return t == 0xffffffffu; }
void p5803(void) { g_f = -2147483648; }
void p5804(void) { float t = -2147483648; take_f(t); }
void p5805(void) { take_f(-2147483648); }
float p5806(void) { return -2147483648; }
void p5807(void) { g_f += -2147483648; }
int p5808(float t) { return t == -2147483648; }
void p5809(void) { g_f = 0x100000000; }
void p5810(void) { float t = 0x100000000; take_f(t); }
void p5811(void) { take_f(0x100000000); }
float p5812(void) { return 0x100000000; }
void p5813(void) { g_f += 0x100000000; }
int p5814(float t) { return t == 0x100000000; }
void p5815(void) { g_f = 1e10; }
void p5816(void) { float t = 1e10; take_f(t); }
void p5817(void) { take_f(1e10); }
float p5818(void) { return 1e10; }
void p5819(void) { g_f += 1e10; }
int p5820(float t) { return t == 1e10; }
void p5821(void) { g_f = 1.5; }
void p5822(void) { float t = 1.5; take_f(t); }
void p5823(void) { take_f(1.5); }
float p5824(void) { return 1.5; }
void p5825(void) { g_f += 1.5; }
int p5826(float t) { return t == 1.5; }
void p5827(void) { g_f = 0.5f; }
void p5828(void) { float t = 0.5f; take_f(t); }
void p5829(void) { take_f(0.5f); }
float p5830(void) { return 0.5f; }
void p5831(void) { g_f += 0.5f; }
int p5832(float t) { return t == 0.5f; }
void p5833(void) { g_f = 16777217; }
void p5834(void) { float t = 16777217; take_f(t); }
void p5835(void) { take_f(16777217); }
float p5836(void) { return 16777217; }
void p5837(void) { g_f += 16777217; }
int p5838(float t) { return t == 16777217; }
void p5839(void) { g_f = 1.0; }
void p5840(void) { float t = 1.0; take_f(t); }
void p5841(void) { take_f(1.0); }
float p5842(void) { return 1.0; }
void p5843(void) { g_f += 1.0; }
int p5844(float t) { return t == 1.0; }
void p5845(void) { g_f = -0.0; }
void p5846(void) { float t = -0.0; take_f(t); }
void p5847(void) { take_f(-0.0); }
float p5848(void) { return -0.0; }
void p5849(void) { g_f += -0.0; }
int p5850(float t) { return t == -0.0; }
void p5851(void) { g_f = 'a'; }
void p5852(void) { float t = 'a'; take_f(t); }
void p5853(void) { take_f('a'); }
float p5854(void) { return 'a'; }
void p5855(void) { g_f += 'a'; }
int p5856(float t) { return t == 'a'; }
void p5857(void) { g_f = (2 + 3); }
void p5858(void) { float t = (2 + 3); take_f(t); }
void p5859(void) { take_f((2 + 3)); }
float p5860(void) { return (2 + 3); }
void p5861(void) { g_f += (2 + 3); }
int p5862(float t) { return t == (2 + 3); }
void p5863(void) { g_f = (1 << 31); }
void p5864(void) { float t = (1 << 31); take_f(t); }
void p5865(void) { take_f((1 << 31)); }
float p5866(void) { return (1 << 31); }
void p5867(void) { g_f += (1 << 31); }
int p5868(float t) { return t == (1 << 31); }
void p5869(void) { g_f = (255 + 1); }
void p5870(void) { float t = (255 + 1); take_f(t); }
void p5871(void) { take_f((255 + 1)); }
float p5872(void) { return (255 + 1); }
void p5873(void) { g_f += (255 + 1); }
int p5874(float t) { return t == (255 + 1); }
void p5875(void) { g_f = E2; }
void p5876(void) { float t = E2; take_f(t); }
void p5877(void) { take_f(E2); }
float p5878(void) { return E2; }
void p5879(void) { g_f += E2; }
int p5880(float t) { return t == E2; }
void p5881(void) { g_f = G1; }
void p5882(void) { float t = G1; take_f(t); }
void p5883(void) { take_f(G1); }
float p5884(void) { return G1; }
void p5885(void) { g_f += G1; }
int p5886(float t) { return t == G1; }
void p5887(void) { g_d = 0; }
void p5888(void) { double t = 0; take_d(t); }
void p5889(void) { take_d(0); }
double p5890(void) { return 0; }
void p5891(void) { g_d += 0; }
int p5892(double t) { return t == 0; }
void p5893(void) { g_d = 1; }
void p5894(void) { double t = 1; take_d(t); }
void p5895(void) { take_d(1); }
double p5896(void) { return 1; }
void p5897(void) { g_d += 1; }
int p5898(double t) { return t == 1; }
void p5899(void) { g_d = -1; }
void p5900(void) { double t = -1; take_d(t); }
void p5901(void) { take_d(-1); }
double p5902(void) { return -1; }
void p5903(void) { g_d += -1; }
int p5904(double t) { return t == -1; }
void p5905(void) { g_d = 255; }
void p5906(void) { double t = 255; take_d(t); }
void p5907(void) { take_d(255); }
double p5908(void) { return 255; }
void p5909(void) { g_d += 255; }
int p5910(double t) { return t == 255; }
void p5911(void) { g_d = 256; }
void p5912(void) { double t = 256; take_d(t); }
void p5913(void) { take_d(256); }
double p5914(void) { return 256; }
void p5915(void) { g_d += 256; }
int p5916(double t) { return t == 256; }
void p5917(void) { g_d = -129; }
void p5918(void) { double t = -129; take_d(t); }
void p5919(void) { take_d(-129); }
double p5920(void) { return -129; }
void p5921(void) { g_d += -129; }
int p5922(double t) { return t == -129; }
void p5923(void) { g_d = 65535; }
void p5924(void) { double t = 65535; take_d(t); }
void p5925(void) { take_d(65535); }
double p5926(void) { return 65535; }
void p5927(void) { g_d += 65535; }
int p5928(double t) { return t == 65535; }
void p5929(void) { g_d = 65536; }
void p5930(void) { double t = 65536; take_d(t); }
void p5931(void) { take_d(65536); }
double p5932(void) { return 65536; }
void p5933(void) { g_d += 65536; }
int p5934(double t) { return t == 65536; }
void p5935(void) { g_d = 0x7fffffff; }
void p5936(void) { double t = 0x7fffffff; take_d(t); }
void p5937(void) { take_d(0x7fffffff); }
double p5938(void) { return 0x7fffffff; }
void p5939(void) { g_d += 0x7fffffff; }
int p5940(double t) { return t == 0x7fffffff; }
void p5941(void) { g_d = 2147483647; }
void p5942(void) { double t = 2147483647; take_d(t); }
void p5943(void) { take_d(2147483647); }
double p5944(void) { return 2147483647; }
void p5945(void) { g_d += 2147483647; }
int p5946(double t) { return t == 2147483647; }
void p5947(void) { g_d = 2147483648; }
void p5948(void) { double t = 2147483648; take_d(t); }
void p5949(void) { take_d(2147483648); }
double p5950(void) { return 2147483648; }
void p5951(void) { g_d += 2147483648; }
int p5952(double t) { return t == 2147483648; }
void p5953(void) { g_d = 4294967295u; }
void p5954(void) { double t = 4294967295u; take_d(t); }
void p5955(void) { take_d(4294967295u); }
double p5956(void) { return 4294967295u; }
void p5957(void) { g_d += 4294967295u; }
int p5958(double t) { return t == 4294967295u; }
void p5959(void) { g_d = 0xffffffffu; }
void p5960(void) { double t = 0xffffffffu; take_d(t); }
void p5961(void) { take_d(0xffffffffu); }
double p5962(void) { return 0xffffffffu; }
void p5963(void) { g_d += 0xffffffffu; }
int p5964(double t) { return t == 0xffffffffu; }
void p5965(void) { g_d = -2147483648; }
void p5966(void) { double t = -2147483648; take_d(t); }
void p5967(void) { take_d(-2147483648); }
double p5968(void) { return -2147483648; }
void p5969(void) { g_d += -2147483648; }
int p5970(double t) { return t == -2147483648; }
void p5971(void) { g_d = 0x100000000; }
void p5972(void) { double t = 0x100000000; take_d(t); }
void p5973(void) { take_d(0x100000000); }
double p5974(void) { return 0x100000000; }
void p5975(void) { g_d += 0x100000000; }
int p5976(double t) { return t == 0x100000000; }
void p5977(void) { g_d = 1e10; }
void p5978(void) { double t = 1e10; take_d(t); }
void p5979(void) { take_d(1e10); }
double p5980(void) { return 1e10; }
void p5981(void) { g_d += 1e10; }
int p5982(double t) { return t == 1e10; }
void p5983(void) { g_d = 1.5; }
void p5984(void) { double t = 1.5; take_d(t); }
void p5985(void) { take_d(1.5); }
double p5986(void) { return 1.5; }
void p5987(void) { g_d += 1.5; }
int p5988(double t) { return t == 1.5; }
void p5989(void) { g_d = 0.5f; }
void p5990(void) { double t = 0.5f; take_d(t); }
void p5991(void) { take_d(0.5f); }
double p5992(void) { return 0.5f; }
void p5993(void) { g_d += 0.5f; }
int p5994(double t) { return t == 0.5f; }
void p5995(void) { g_d = 16777217; }
void p5996(void) { double t = 16777217; take_d(t); }
void p5997(void) { take_d(16777217); }
double p5998(void) { return 16777217; }
void p5999(void) { g_d += 16777217; }
int p6000(double t) { return t == 16777217; }
void p6001(void) { g_d = 1.0; }
void p6002(void) { double t = 1.0; take_d(t); }
void p6003(void) { take_d(1.0); }
double p6004(void) { return 1.0; }
void p6005(void) { g_d += 1.0; }
int p6006(double t) { return t == 1.0; }
void p6007(void) { g_d = -0.0; }
void p6008(void) { double t = -0.0; take_d(t); }
void p6009(void) { take_d(-0.0); }
double p6010(void) { return -0.0; }
void p6011(void) { g_d += -0.0; }
int p6012(double t) { return t == -0.0; }
void p6013(void) { g_d = 'a'; }
void p6014(void) { double t = 'a'; take_d(t); }
void p6015(void) { take_d('a'); }
double p6016(void) { return 'a'; }
void p6017(void) { g_d += 'a'; }
int p6018(double t) { return t == 'a'; }
void p6019(void) { g_d = (2 + 3); }
void p6020(void) { double t = (2 + 3); take_d(t); }
void p6021(void) { take_d((2 + 3)); }
double p6022(void) { return (2 + 3); }
void p6023(void) { g_d += (2 + 3); }
int p6024(double t) { return t == (2 + 3); }
void p6025(void) { g_d = (1 << 31); }
void p6026(void) { double t = (1 << 31); take_d(t); }
void p6027(void) { take_d((1 << 31)); }
double p6028(void) { return (1 << 31); }
void p6029(void) { g_d += (1 << 31); }
int p6030(double t) { return t == (1 << 31); }
void p6031(void) { g_d = (255 + 1); }
void p6032(void) { double t = (255 + 1); take_d(t); }
void p6033(void) { take_d((255 + 1)); }
double p6034(void) { return (255 + 1); }
void p6035(void) { g_d += (255 + 1); }
int p6036(double t) { return t == (255 + 1); }
void p6037(void) { g_d = E2; }
void p6038(void) { double t = E2; take_d(t); }
void p6039(void) { take_d(E2); }
double p6040(void) { return E2; }
void p6041(void) { g_d += E2; }
int p6042(double t) { return t == E2; }
void p6043(void) { g_d = G1; }
void p6044(void) { double t = G1; take_d(t); }
void p6045(void) { take_d(G1); }
double p6046(void) { return G1; }
void p6047(void) { g_d += G1; }
int p6048(double t) { return t == G1; }
void p6049(void) { g_bi17 = 0; }
void p6050(void) { _BitInt(17) t = 0; take_bi17(t); }
void p6051(void) { take_bi17(0); }
_BitInt(17) p6052(void) { return 0; }
void p6053(void) { g_bi17 += 0; }
int p6054(_BitInt(17) t) { return t == 0; }
void p6055(void) { g_bi17 = 1; }
void p6056(void) { _BitInt(17) t = 1; take_bi17(t); }
void p6057(void) { take_bi17(1); }
_BitInt(17) p6058(void) { return 1; }
void p6059(void) { g_bi17 += 1; }
int p6060(_BitInt(17) t) { return t == 1; }
void p6061(void) { g_bi17 = -1; }
void p6062(void) { _BitInt(17) t = -1; take_bi17(t); }
void p6063(void) { take_bi17(-1); }
_BitInt(17) p6064(void) { return -1; }
void p6065(void) { g_bi17 += -1; }
int p6066(_BitInt(17) t) { return t == -1; }
void p6067(void) { g_bi17 = 255; }
void p6068(void) { _BitInt(17) t = 255; take_bi17(t); }
void p6069(void) { take_bi17(255); }
_BitInt(17) p6070(void) { return 255; }
void p6071(void) { g_bi17 += 255; }
int p6072(_BitInt(17) t) { return t == 255; }
void p6073(void) { g_bi17 = 256; }
void p6074(void) { _BitInt(17) t = 256; take_bi17(t); }
void p6075(void) { take_bi17(256); }
_BitInt(17) p6076(void) { return 256; }
void p6077(void) { g_bi17 += 256; }
int p6078(_BitInt(17) t) { return t == 256; }
void p6079(void) { g_bi17 = -129; }
void p6080(void) { _BitInt(17) t = -129; take_bi17(t); }
void p6081(void) { take_bi17(-129); }
_BitInt(17) p6082(void) { return -129; }
void p6083(void) { g_bi17 += -129; }
int p6084(_BitInt(17) t) { return t == -129; }
void p6085(void) { g_bi17 = 65535; }
void p6086(void) { _BitInt(17) t = 65535; take_bi17(t); }
void p6087(void) { take_bi17(65535); }
_BitInt(17) p6088(void) { return 65535; }
void p6089(void) { g_bi17 += 65535; }
int p6090(_BitInt(17) t) { return t == 65535; }
void p6091(void) { g_bi17 = 65536; }
void p6092(void) { _BitInt(17) t = 65536; take_bi17(t); }
void p6093(void) { take_bi17(65536); }
_BitInt(17) p6094(void) { return 65536; }
void p6095(void) { g_bi17 += 65536; }
int p6096(_BitInt(17) t) { return t == 65536; }
void p6097(void) { g_bi17 = 0x7fffffff; }
void p6098(void) { _BitInt(17) t = 0x7fffffff; take_bi17(t); }
void p6099(void) { take_bi17(0x7fffffff); }
_BitInt(17) p6100(void) { return 0x7fffffff; }
void p6101(void) { g_bi17 += 0x7fffffff; }
int p6102(_BitInt(17) t) { return t == 0x7fffffff; }
void p6103(void) { g_bi17 = 2147483647; }
void p6104(void) { _BitInt(17) t = 2147483647; take_bi17(t); }
void p6105(void) { take_bi17(2147483647); }
_BitInt(17) p6106(void) { return 2147483647; }
void p6107(void) { g_bi17 += 2147483647; }
int p6108(_BitInt(17) t) { return t == 2147483647; }
void p6109(void) { g_bi17 = 2147483648; }
void p6110(void) { _BitInt(17) t = 2147483648; take_bi17(t); }
void p6111(void) { take_bi17(2147483648); }
_BitInt(17) p6112(void) { return 2147483648; }
void p6113(void) { g_bi17 += 2147483648; }
int p6114(_BitInt(17) t) { return t == 2147483648; }
void p6115(void) { g_bi17 = 4294967295u; }
void p6116(void) { _BitInt(17) t = 4294967295u; take_bi17(t); }
void p6117(void) { take_bi17(4294967295u); }
_BitInt(17) p6118(void) { return 4294967295u; }
void p6119(void) { g_bi17 += 4294967295u; }
int p6120(_BitInt(17) t) { return t == 4294967295u; }
void p6121(void) { g_bi17 = 0xffffffffu; }
void p6122(void) { _BitInt(17) t = 0xffffffffu; take_bi17(t); }
void p6123(void) { take_bi17(0xffffffffu); }
_BitInt(17) p6124(void) { return 0xffffffffu; }
void p6125(void) { g_bi17 += 0xffffffffu; }
int p6126(_BitInt(17) t) { return t == 0xffffffffu; }
void p6127(void) { g_bi17 = -2147483648; }
void p6128(void) { _BitInt(17) t = -2147483648; take_bi17(t); }
void p6129(void) { take_bi17(-2147483648); }
_BitInt(17) p6130(void) { return -2147483648; }
void p6131(void) { g_bi17 += -2147483648; }
int p6132(_BitInt(17) t) { return t == -2147483648; }
void p6133(void) { g_bi17 = 0x100000000; }
void p6134(void) { _BitInt(17) t = 0x100000000; take_bi17(t); }
void p6135(void) { take_bi17(0x100000000); }
_BitInt(17) p6136(void) { return 0x100000000; }
void p6137(void) { g_bi17 += 0x100000000; }
int p6138(_BitInt(17) t) { return t == 0x100000000; }
void p6139(void) { g_bi17 = 1e10; }
void p6140(void) { _BitInt(17) t = 1e10; take_bi17(t); }
void p6141(void) { take_bi17(1e10); }
_BitInt(17) p6142(void) { return 1e10; }
void p6143(void) { g_bi17 += 1e10; }
int p6144(_BitInt(17) t) { return t == 1e10; }
void p6145(void) { g_bi17 = 1.5; }
void p6146(void) { _BitInt(17) t = 1.5; take_bi17(t); }
void p6147(void) { take_bi17(1.5); }
_BitInt(17) p6148(void) { return 1.5; }
void p6149(void) { g_bi17 += 1.5; }
int p6150(_BitInt(17) t) { return t == 1.5; }
void p6151(void) { g_bi17 = 0.5f; }
void p6152(void) { _BitInt(17) t = 0.5f; take_bi17(t); }
void p6153(void) { take_bi17(0.5f); }
_BitInt(17) p6154(void) { return 0.5f; }
void p6155(void) { g_bi17 += 0.5f; }
int p6156(_BitInt(17) t) { return t == 0.5f; }
void p6157(void) { g_bi17 = 16777217; }
void p6158(void) { _BitInt(17) t = 16777217; take_bi17(t); }
void p6159(void) { take_bi17(16777217); }
_BitInt(17) p6160(void) { return 16777217; }
void p6161(void) { g_bi17 += 16777217; }
int p6162(_BitInt(17) t) { return t == 16777217; }
void p6163(void) { g_bi17 = 1.0; }
void p6164(void) { _BitInt(17) t = 1.0; take_bi17(t); }
void p6165(void) { take_bi17(1.0); }
_BitInt(17) p6166(void) { return 1.0; }
void p6167(void) { g_bi17 += 1.0; }
int p6168(_BitInt(17) t) { return t == 1.0; }
void p6169(void) { g_bi17 = -0.0; }
void p6170(void) { _BitInt(17) t = -0.0; take_bi17(t); }
void p6171(void) { take_bi17(-0.0); }
_BitInt(17) p6172(void) { return -0.0; }
void p6173(void) { g_bi17 += -0.0; }
int p6174(_BitInt(17) t) { return t == -0.0; }
void p6175(void) { g_bi17 = 'a'; }
void p6176(void) { _BitInt(17) t = 'a'; take_bi17(t); }
void p6177(void) { take_bi17('a'); }
_BitInt(17) p6178(void) { return 'a'; }
void p6179(void) { g_bi17 += 'a'; }
int p6180(_BitInt(17) t) { return t == 'a'; }
void p6181(void) { g_bi17 = (2 + 3); }
void p6182(void) { _BitInt(17) t = (2 + 3); take_bi17(t); }
void p6183(void) { take_bi17((2 + 3)); }
_BitInt(17) p6184(void) { return (2 + 3); }
void p6185(void) { g_bi17 += (2 + 3); }
int p6186(_BitInt(17) t) { return t == (2 + 3); }
void p6187(void) { g_bi17 = (1 << 31); }
void p6188(void) { _BitInt(17) t = (1 << 31); take_bi17(t); }
void p6189(void) { take_bi17((1 << 31)); }
_BitInt(17) p6190(void) { return (1 << 31); }
void p6191(void) { g_bi17 += (1 << 31); }
int p6192(_BitInt(17) t) { return t == (1 << 31); }
void p6193(void) { g_bi17 = (255 + 1); }
void p6194(void) { _BitInt(17) t = (255 + 1); take_bi17(t); }
void p6195(void) { take_bi17((255 + 1)); }
_BitInt(17) p6196(void) { return (255 + 1); }
void p6197(void) { g_bi17 += (255 + 1); }
int p6198(_BitInt(17) t) { return t == (255 + 1); }
void p6199(void) { g_bi17 = E2; }
void p6200(void) { _BitInt(17) t = E2; take_bi17(t); }
void p6201(void) { take_bi17(E2); }
_BitInt(17) p6202(void) { return E2; }
void p6203(void) { g_bi17 += E2; }
int p6204(_BitInt(17) t) { return t == E2; }
void p6205(void) { g_bi17 = G1; }
void p6206(void) { _BitInt(17) t = G1; take_bi17(t); }
void p6207(void) { take_bi17(G1); }
_BitInt(17) p6208(void) { return G1; }
void p6209(void) { g_bi17 += G1; }
int p6210(_BitInt(17) t) { return t == G1; }
void p6211(int x) { switch (x) { case 0: break; } }
void p6212(unsigned char x) { switch (x) { case 0: break; } }
void p6213(int x) { switch (x) { case 1: break; } }
void p6214(unsigned char x) { switch (x) { case 1: break; } }
void p6215(int x) { switch (x) { case -1: break; } }
void p6216(unsigned char x) { switch (x) { case -1: break; } }
void p6217(int x) { switch (x) { case 255: break; } }
void p6218(unsigned char x) { switch (x) { case 255: break; } }
void p6219(int x) { switch (x) { case 256: break; } }
void p6220(unsigned char x) { switch (x) { case 256: break; } }
void p6221(int x) { switch (x) { case -129: break; } }
void p6222(unsigned char x) { switch (x) { case -129: break; } }
void p6223(int x) { switch (x) { case 65535: break; } }
void p6224(unsigned char x) { switch (x) { case 65535: break; } }
void p6225(int x) { switch (x) { case 65536: break; } }
void p6226(unsigned char x) { switch (x) { case 65536: break; } }
void p6227(int x) { switch (x) { case 0x7fffffff: break; } }
void p6228(unsigned char x) { switch (x) { case 0x7fffffff: break; } }
void p6229(int x) { switch (x) { case 2147483647: break; } }
void p6230(unsigned char x) { switch (x) { case 2147483647: break; } }
void p6231(int x) { switch (x) { case 2147483648: break; } }
void p6232(unsigned char x) { switch (x) { case 2147483648: break; } }
void p6233(int x) { switch (x) { case 4294967295u: break; } }
void p6234(unsigned char x) { switch (x) { case 4294967295u: break; } }
void p6235(int x) { switch (x) { case 0xffffffffu: break; } }
void p6236(unsigned char x) { switch (x) { case 0xffffffffu: break; } }
void p6237(int x) { switch (x) { case -2147483648: break; } }
void p6238(unsigned char x) { switch (x) { case -2147483648: break; } }
void p6239(int x) { switch (x) { case 0x100000000: break; } }
void p6240(unsigned char x) { switch (x) { case 0x100000000: break; } }
void p6241(int x) { switch (x) { case 16777217: break; } }
void p6242(unsigned char x) { switch (x) { case 16777217: break; } }
void p6243(int x) { switch (x) { case 'a': break; } }
void p6244(unsigned char x) { switch (x) { case 'a': break; } }
void p6245(int x) { switch (x) { case (2 + 3): break; } }
void p6246(unsigned char x) { switch (x) { case (2 + 3): break; } }
void p6247(int x) { switch (x) { case (1 << 31): break; } }
void p6248(unsigned char x) { switch (x) { case (1 << 31): break; } }
void p6249(int x) { switch (x) { case (255 + 1): break; } }
void p6250(unsigned char x) { switch (x) { case (255 + 1): break; } }
void p6251(int x) { switch (x) { case E2: break; } }
void p6252(unsigned char x) { switch (x) { case E2: break; } }
void p6253(int x) { switch (x) { case G1: break; } }
void p6254(unsigned char x) { switch (x) { case G1: break; } }
