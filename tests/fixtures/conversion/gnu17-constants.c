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
void p3572(void) { g_b = 0; }
void p3573(void) { _Bool t = 0; take_b(t); }
void p3574(void) { take_b(0); }
_Bool p3575(void) { return 0; }
int p3576(_Bool t) { return t == 0; }
void p3577(void) { g_b = 1; }
void p3578(void) { _Bool t = 1; take_b(t); }
void p3579(void) { take_b(1); }
_Bool p3580(void) { return 1; }
int p3581(_Bool t) { return t == 1; }
void p3582(void) { g_b = -1; }
void p3583(void) { _Bool t = -1; take_b(t); }
void p3584(void) { take_b(-1); }
_Bool p3585(void) { return -1; }
int p3586(_Bool t) { return t == -1; }
void p3587(void) { g_b = 255; }
void p3588(void) { _Bool t = 255; take_b(t); }
void p3589(void) { take_b(255); }
_Bool p3590(void) { return 255; }
int p3591(_Bool t) { return t == 255; }
void p3592(void) { g_b = 256; }
void p3593(void) { _Bool t = 256; take_b(t); }
void p3594(void) { take_b(256); }
_Bool p3595(void) { return 256; }
int p3596(_Bool t) { return t == 256; }
void p3597(void) { g_b = -129; }
void p3598(void) { _Bool t = -129; take_b(t); }
void p3599(void) { take_b(-129); }
_Bool p3600(void) { return -129; }
int p3601(_Bool t) { return t == -129; }
void p3602(void) { g_b = 65535; }
void p3603(void) { _Bool t = 65535; take_b(t); }
void p3604(void) { take_b(65535); }
_Bool p3605(void) { return 65535; }
int p3606(_Bool t) { return t == 65535; }
void p3607(void) { g_b = 65536; }
void p3608(void) { _Bool t = 65536; take_b(t); }
void p3609(void) { take_b(65536); }
_Bool p3610(void) { return 65536; }
int p3611(_Bool t) { return t == 65536; }
void p3612(void) { g_b = 0x7fffffff; }
void p3613(void) { _Bool t = 0x7fffffff; take_b(t); }
void p3614(void) { take_b(0x7fffffff); }
_Bool p3615(void) { return 0x7fffffff; }
int p3616(_Bool t) { return t == 0x7fffffff; }
void p3617(void) { g_b = 2147483647; }
void p3618(void) { _Bool t = 2147483647; take_b(t); }
void p3619(void) { take_b(2147483647); }
_Bool p3620(void) { return 2147483647; }
int p3621(_Bool t) { return t == 2147483647; }
void p3622(void) { g_b = 2147483648; }
void p3623(void) { _Bool t = 2147483648; take_b(t); }
void p3624(void) { take_b(2147483648); }
_Bool p3625(void) { return 2147483648; }
int p3626(_Bool t) { return t == 2147483648; }
void p3627(void) { g_b = 4294967295u; }
void p3628(void) { _Bool t = 4294967295u; take_b(t); }
void p3629(void) { take_b(4294967295u); }
_Bool p3630(void) { return 4294967295u; }
int p3631(_Bool t) { return t == 4294967295u; }
void p3632(void) { g_b = 0xffffffffu; }
void p3633(void) { _Bool t = 0xffffffffu; take_b(t); }
void p3634(void) { take_b(0xffffffffu); }
_Bool p3635(void) { return 0xffffffffu; }
int p3636(_Bool t) { return t == 0xffffffffu; }
void p3637(void) { g_b = -2147483648; }
void p3638(void) { _Bool t = -2147483648; take_b(t); }
void p3639(void) { take_b(-2147483648); }
_Bool p3640(void) { return -2147483648; }
int p3641(_Bool t) { return t == -2147483648; }
void p3642(void) { g_b = 0x100000000; }
void p3643(void) { _Bool t = 0x100000000; take_b(t); }
void p3644(void) { take_b(0x100000000); }
_Bool p3645(void) { return 0x100000000; }
int p3646(_Bool t) { return t == 0x100000000; }
void p3647(void) { g_b = 1e10; }
void p3648(void) { _Bool t = 1e10; take_b(t); }
void p3649(void) { take_b(1e10); }
_Bool p3650(void) { return 1e10; }
int p3651(_Bool t) { return t == 1e10; }
void p3652(void) { g_b = 1.5; }
void p3653(void) { _Bool t = 1.5; take_b(t); }
void p3654(void) { take_b(1.5); }
_Bool p3655(void) { return 1.5; }
int p3656(_Bool t) { return t == 1.5; }
void p3657(void) { g_b = 0.5f; }
void p3658(void) { _Bool t = 0.5f; take_b(t); }
void p3659(void) { take_b(0.5f); }
_Bool p3660(void) { return 0.5f; }
int p3661(_Bool t) { return t == 0.5f; }
void p3662(void) { g_b = 16777217; }
void p3663(void) { _Bool t = 16777217; take_b(t); }
void p3664(void) { take_b(16777217); }
_Bool p3665(void) { return 16777217; }
int p3666(_Bool t) { return t == 16777217; }
void p3667(void) { g_b = 1.0; }
void p3668(void) { _Bool t = 1.0; take_b(t); }
void p3669(void) { take_b(1.0); }
_Bool p3670(void) { return 1.0; }
int p3671(_Bool t) { return t == 1.0; }
void p3672(void) { g_b = -0.0; }
void p3673(void) { _Bool t = -0.0; take_b(t); }
void p3674(void) { take_b(-0.0); }
_Bool p3675(void) { return -0.0; }
int p3676(_Bool t) { return t == -0.0; }
void p3677(void) { g_b = 'a'; }
void p3678(void) { _Bool t = 'a'; take_b(t); }
void p3679(void) { take_b('a'); }
_Bool p3680(void) { return 'a'; }
int p3681(_Bool t) { return t == 'a'; }
void p3682(void) { g_b = (2 + 3); }
void p3683(void) { _Bool t = (2 + 3); take_b(t); }
void p3684(void) { take_b((2 + 3)); }
_Bool p3685(void) { return (2 + 3); }
int p3686(_Bool t) { return t == (2 + 3); }
void p3687(void) { g_b = (1 << 31); }
void p3688(void) { _Bool t = (1 << 31); take_b(t); }
void p3689(void) { take_b((1 << 31)); }
_Bool p3690(void) { return (1 << 31); }
int p3691(_Bool t) { return t == (1 << 31); }
void p3692(void) { g_b = (255 + 1); }
void p3693(void) { _Bool t = (255 + 1); take_b(t); }
void p3694(void) { take_b((255 + 1)); }
_Bool p3695(void) { return (255 + 1); }
int p3696(_Bool t) { return t == (255 + 1); }
void p3697(void) { g_b = E2; }
void p3698(void) { _Bool t = E2; take_b(t); }
void p3699(void) { take_b(E2); }
_Bool p3700(void) { return E2; }
int p3701(_Bool t) { return t == E2; }
void p3702(void) { g_b = G1; }
void p3703(void) { _Bool t = G1; take_b(t); }
void p3704(void) { take_b(G1); }
_Bool p3705(void) { return G1; }
int p3706(_Bool t) { return t == G1; }
void p3707(void) { g_c = 0; }
void p3708(void) { char t = 0; take_c(t); }
void p3709(void) { take_c(0); }
char p3710(void) { return 0; }
void p3711(void) { g_c += 0; }
int p3712(char t) { return t == 0; }
void p3713(void) { g_c = 1; }
void p3714(void) { char t = 1; take_c(t); }
void p3715(void) { take_c(1); }
char p3716(void) { return 1; }
void p3717(void) { g_c += 1; }
int p3718(char t) { return t == 1; }
void p3719(void) { g_c = -1; }
void p3720(void) { char t = -1; take_c(t); }
void p3721(void) { take_c(-1); }
char p3722(void) { return -1; }
void p3723(void) { g_c += -1; }
int p3724(char t) { return t == -1; }
void p3725(void) { g_c = 255; }
void p3726(void) { char t = 255; take_c(t); }
void p3727(void) { take_c(255); }
char p3728(void) { return 255; }
void p3729(void) { g_c += 255; }
int p3730(char t) { return t == 255; }
void p3731(void) { g_c = 256; }
void p3732(void) { char t = 256; take_c(t); }
void p3733(void) { take_c(256); }
char p3734(void) { return 256; }
void p3735(void) { g_c += 256; }
int p3736(char t) { return t == 256; }
void p3737(void) { g_c = -129; }
void p3738(void) { char t = -129; take_c(t); }
void p3739(void) { take_c(-129); }
char p3740(void) { return -129; }
void p3741(void) { g_c += -129; }
int p3742(char t) { return t == -129; }
void p3743(void) { g_c = 65535; }
void p3744(void) { char t = 65535; take_c(t); }
void p3745(void) { take_c(65535); }
char p3746(void) { return 65535; }
void p3747(void) { g_c += 65535; }
int p3748(char t) { return t == 65535; }
void p3749(void) { g_c = 65536; }
void p3750(void) { char t = 65536; take_c(t); }
void p3751(void) { take_c(65536); }
char p3752(void) { return 65536; }
void p3753(void) { g_c += 65536; }
int p3754(char t) { return t == 65536; }
void p3755(void) { g_c = 0x7fffffff; }
void p3756(void) { char t = 0x7fffffff; take_c(t); }
void p3757(void) { take_c(0x7fffffff); }
char p3758(void) { return 0x7fffffff; }
void p3759(void) { g_c += 0x7fffffff; }
int p3760(char t) { return t == 0x7fffffff; }
void p3761(void) { g_c = 2147483647; }
void p3762(void) { char t = 2147483647; take_c(t); }
void p3763(void) { take_c(2147483647); }
char p3764(void) { return 2147483647; }
void p3765(void) { g_c += 2147483647; }
int p3766(char t) { return t == 2147483647; }
void p3767(void) { g_c = 2147483648; }
void p3768(void) { char t = 2147483648; take_c(t); }
void p3769(void) { take_c(2147483648); }
char p3770(void) { return 2147483648; }
void p3771(void) { g_c += 2147483648; }
int p3772(char t) { return t == 2147483648; }
void p3773(void) { g_c = 4294967295u; }
void p3774(void) { char t = 4294967295u; take_c(t); }
void p3775(void) { take_c(4294967295u); }
char p3776(void) { return 4294967295u; }
void p3777(void) { g_c += 4294967295u; }
int p3778(char t) { return t == 4294967295u; }
void p3779(void) { g_c = 0xffffffffu; }
void p3780(void) { char t = 0xffffffffu; take_c(t); }
void p3781(void) { take_c(0xffffffffu); }
char p3782(void) { return 0xffffffffu; }
void p3783(void) { g_c += 0xffffffffu; }
int p3784(char t) { return t == 0xffffffffu; }
void p3785(void) { g_c = -2147483648; }
void p3786(void) { char t = -2147483648; take_c(t); }
void p3787(void) { take_c(-2147483648); }
char p3788(void) { return -2147483648; }
void p3789(void) { g_c += -2147483648; }
int p3790(char t) { return t == -2147483648; }
void p3791(void) { g_c = 0x100000000; }
void p3792(void) { char t = 0x100000000; take_c(t); }
void p3793(void) { take_c(0x100000000); }
char p3794(void) { return 0x100000000; }
void p3795(void) { g_c += 0x100000000; }
int p3796(char t) { return t == 0x100000000; }
void p3797(void) { g_c = 1e10; }
void p3798(void) { char t = 1e10; take_c(t); }
void p3799(void) { take_c(1e10); }
char p3800(void) { return 1e10; }
void p3801(void) { g_c += 1e10; }
int p3802(char t) { return t == 1e10; }
void p3803(void) { g_c = 1.5; }
void p3804(void) { char t = 1.5; take_c(t); }
void p3805(void) { take_c(1.5); }
char p3806(void) { return 1.5; }
void p3807(void) { g_c += 1.5; }
int p3808(char t) { return t == 1.5; }
void p3809(void) { g_c = 0.5f; }
void p3810(void) { char t = 0.5f; take_c(t); }
void p3811(void) { take_c(0.5f); }
char p3812(void) { return 0.5f; }
void p3813(void) { g_c += 0.5f; }
int p3814(char t) { return t == 0.5f; }
void p3815(void) { g_c = 16777217; }
void p3816(void) { char t = 16777217; take_c(t); }
void p3817(void) { take_c(16777217); }
char p3818(void) { return 16777217; }
void p3819(void) { g_c += 16777217; }
int p3820(char t) { return t == 16777217; }
void p3821(void) { g_c = 1.0; }
void p3822(void) { char t = 1.0; take_c(t); }
void p3823(void) { take_c(1.0); }
char p3824(void) { return 1.0; }
void p3825(void) { g_c += 1.0; }
int p3826(char t) { return t == 1.0; }
void p3827(void) { g_c = -0.0; }
void p3828(void) { char t = -0.0; take_c(t); }
void p3829(void) { take_c(-0.0); }
char p3830(void) { return -0.0; }
void p3831(void) { g_c += -0.0; }
int p3832(char t) { return t == -0.0; }
void p3833(void) { g_c = 'a'; }
void p3834(void) { char t = 'a'; take_c(t); }
void p3835(void) { take_c('a'); }
char p3836(void) { return 'a'; }
void p3837(void) { g_c += 'a'; }
int p3838(char t) { return t == 'a'; }
void p3839(void) { g_c = (2 + 3); }
void p3840(void) { char t = (2 + 3); take_c(t); }
void p3841(void) { take_c((2 + 3)); }
char p3842(void) { return (2 + 3); }
void p3843(void) { g_c += (2 + 3); }
int p3844(char t) { return t == (2 + 3); }
void p3845(void) { g_c = (1 << 31); }
void p3846(void) { char t = (1 << 31); take_c(t); }
void p3847(void) { take_c((1 << 31)); }
char p3848(void) { return (1 << 31); }
void p3849(void) { g_c += (1 << 31); }
int p3850(char t) { return t == (1 << 31); }
void p3851(void) { g_c = (255 + 1); }
void p3852(void) { char t = (255 + 1); take_c(t); }
void p3853(void) { take_c((255 + 1)); }
char p3854(void) { return (255 + 1); }
void p3855(void) { g_c += (255 + 1); }
int p3856(char t) { return t == (255 + 1); }
void p3857(void) { g_c = E2; }
void p3858(void) { char t = E2; take_c(t); }
void p3859(void) { take_c(E2); }
char p3860(void) { return E2; }
void p3861(void) { g_c += E2; }
int p3862(char t) { return t == E2; }
void p3863(void) { g_c = G1; }
void p3864(void) { char t = G1; take_c(t); }
void p3865(void) { take_c(G1); }
char p3866(void) { return G1; }
void p3867(void) { g_c += G1; }
int p3868(char t) { return t == G1; }
void p3869(void) { g_uc = 0; }
void p3870(void) { unsigned char t = 0; take_uc(t); }
void p3871(void) { take_uc(0); }
unsigned char p3872(void) { return 0; }
void p3873(void) { g_uc += 0; }
int p3874(unsigned char t) { return t == 0; }
void p3875(void) { g_uc = 1; }
void p3876(void) { unsigned char t = 1; take_uc(t); }
void p3877(void) { take_uc(1); }
unsigned char p3878(void) { return 1; }
void p3879(void) { g_uc += 1; }
int p3880(unsigned char t) { return t == 1; }
void p3881(void) { g_uc = -1; }
void p3882(void) { unsigned char t = -1; take_uc(t); }
void p3883(void) { take_uc(-1); }
unsigned char p3884(void) { return -1; }
void p3885(void) { g_uc += -1; }
int p3886(unsigned char t) { return t == -1; }
void p3887(void) { g_uc = 255; }
void p3888(void) { unsigned char t = 255; take_uc(t); }
void p3889(void) { take_uc(255); }
unsigned char p3890(void) { return 255; }
void p3891(void) { g_uc += 255; }
int p3892(unsigned char t) { return t == 255; }
void p3893(void) { g_uc = 256; }
void p3894(void) { unsigned char t = 256; take_uc(t); }
void p3895(void) { take_uc(256); }
unsigned char p3896(void) { return 256; }
void p3897(void) { g_uc += 256; }
int p3898(unsigned char t) { return t == 256; }
void p3899(void) { g_uc = -129; }
void p3900(void) { unsigned char t = -129; take_uc(t); }
void p3901(void) { take_uc(-129); }
unsigned char p3902(void) { return -129; }
void p3903(void) { g_uc += -129; }
int p3904(unsigned char t) { return t == -129; }
void p3905(void) { g_uc = 65535; }
void p3906(void) { unsigned char t = 65535; take_uc(t); }
void p3907(void) { take_uc(65535); }
unsigned char p3908(void) { return 65535; }
void p3909(void) { g_uc += 65535; }
int p3910(unsigned char t) { return t == 65535; }
void p3911(void) { g_uc = 65536; }
void p3912(void) { unsigned char t = 65536; take_uc(t); }
void p3913(void) { take_uc(65536); }
unsigned char p3914(void) { return 65536; }
void p3915(void) { g_uc += 65536; }
int p3916(unsigned char t) { return t == 65536; }
void p3917(void) { g_uc = 0x7fffffff; }
void p3918(void) { unsigned char t = 0x7fffffff; take_uc(t); }
void p3919(void) { take_uc(0x7fffffff); }
unsigned char p3920(void) { return 0x7fffffff; }
void p3921(void) { g_uc += 0x7fffffff; }
int p3922(unsigned char t) { return t == 0x7fffffff; }
void p3923(void) { g_uc = 2147483647; }
void p3924(void) { unsigned char t = 2147483647; take_uc(t); }
void p3925(void) { take_uc(2147483647); }
unsigned char p3926(void) { return 2147483647; }
void p3927(void) { g_uc += 2147483647; }
int p3928(unsigned char t) { return t == 2147483647; }
void p3929(void) { g_uc = 2147483648; }
void p3930(void) { unsigned char t = 2147483648; take_uc(t); }
void p3931(void) { take_uc(2147483648); }
unsigned char p3932(void) { return 2147483648; }
void p3933(void) { g_uc += 2147483648; }
int p3934(unsigned char t) { return t == 2147483648; }
void p3935(void) { g_uc = 4294967295u; }
void p3936(void) { unsigned char t = 4294967295u; take_uc(t); }
void p3937(void) { take_uc(4294967295u); }
unsigned char p3938(void) { return 4294967295u; }
void p3939(void) { g_uc += 4294967295u; }
int p3940(unsigned char t) { return t == 4294967295u; }
void p3941(void) { g_uc = 0xffffffffu; }
void p3942(void) { unsigned char t = 0xffffffffu; take_uc(t); }
void p3943(void) { take_uc(0xffffffffu); }
unsigned char p3944(void) { return 0xffffffffu; }
void p3945(void) { g_uc += 0xffffffffu; }
int p3946(unsigned char t) { return t == 0xffffffffu; }
void p3947(void) { g_uc = -2147483648; }
void p3948(void) { unsigned char t = -2147483648; take_uc(t); }
void p3949(void) { take_uc(-2147483648); }
unsigned char p3950(void) { return -2147483648; }
void p3951(void) { g_uc += -2147483648; }
int p3952(unsigned char t) { return t == -2147483648; }
void p3953(void) { g_uc = 0x100000000; }
void p3954(void) { unsigned char t = 0x100000000; take_uc(t); }
void p3955(void) { take_uc(0x100000000); }
unsigned char p3956(void) { return 0x100000000; }
void p3957(void) { g_uc += 0x100000000; }
int p3958(unsigned char t) { return t == 0x100000000; }
void p3959(void) { g_uc = 1e10; }
void p3960(void) { unsigned char t = 1e10; take_uc(t); }
void p3961(void) { take_uc(1e10); }
unsigned char p3962(void) { return 1e10; }
void p3963(void) { g_uc += 1e10; }
int p3964(unsigned char t) { return t == 1e10; }
void p3965(void) { g_uc = 1.5; }
void p3966(void) { unsigned char t = 1.5; take_uc(t); }
void p3967(void) { take_uc(1.5); }
unsigned char p3968(void) { return 1.5; }
void p3969(void) { g_uc += 1.5; }
int p3970(unsigned char t) { return t == 1.5; }
void p3971(void) { g_uc = 0.5f; }
void p3972(void) { unsigned char t = 0.5f; take_uc(t); }
void p3973(void) { take_uc(0.5f); }
unsigned char p3974(void) { return 0.5f; }
void p3975(void) { g_uc += 0.5f; }
int p3976(unsigned char t) { return t == 0.5f; }
void p3977(void) { g_uc = 16777217; }
void p3978(void) { unsigned char t = 16777217; take_uc(t); }
void p3979(void) { take_uc(16777217); }
unsigned char p3980(void) { return 16777217; }
void p3981(void) { g_uc += 16777217; }
int p3982(unsigned char t) { return t == 16777217; }
void p3983(void) { g_uc = 1.0; }
void p3984(void) { unsigned char t = 1.0; take_uc(t); }
void p3985(void) { take_uc(1.0); }
unsigned char p3986(void) { return 1.0; }
void p3987(void) { g_uc += 1.0; }
int p3988(unsigned char t) { return t == 1.0; }
void p3989(void) { g_uc = -0.0; }
void p3990(void) { unsigned char t = -0.0; take_uc(t); }
void p3991(void) { take_uc(-0.0); }
unsigned char p3992(void) { return -0.0; }
void p3993(void) { g_uc += -0.0; }
int p3994(unsigned char t) { return t == -0.0; }
void p3995(void) { g_uc = 'a'; }
void p3996(void) { unsigned char t = 'a'; take_uc(t); }
void p3997(void) { take_uc('a'); }
unsigned char p3998(void) { return 'a'; }
void p3999(void) { g_uc += 'a'; }
int p4000(unsigned char t) { return t == 'a'; }
void p4001(void) { g_uc = (2 + 3); }
void p4002(void) { unsigned char t = (2 + 3); take_uc(t); }
void p4003(void) { take_uc((2 + 3)); }
unsigned char p4004(void) { return (2 + 3); }
void p4005(void) { g_uc += (2 + 3); }
int p4006(unsigned char t) { return t == (2 + 3); }
void p4007(void) { g_uc = (1 << 31); }
void p4008(void) { unsigned char t = (1 << 31); take_uc(t); }
void p4009(void) { take_uc((1 << 31)); }
unsigned char p4010(void) { return (1 << 31); }
void p4011(void) { g_uc += (1 << 31); }
int p4012(unsigned char t) { return t == (1 << 31); }
void p4013(void) { g_uc = (255 + 1); }
void p4014(void) { unsigned char t = (255 + 1); take_uc(t); }
void p4015(void) { take_uc((255 + 1)); }
unsigned char p4016(void) { return (255 + 1); }
void p4017(void) { g_uc += (255 + 1); }
int p4018(unsigned char t) { return t == (255 + 1); }
void p4019(void) { g_uc = E2; }
void p4020(void) { unsigned char t = E2; take_uc(t); }
void p4021(void) { take_uc(E2); }
unsigned char p4022(void) { return E2; }
void p4023(void) { g_uc += E2; }
int p4024(unsigned char t) { return t == E2; }
void p4025(void) { g_uc = G1; }
void p4026(void) { unsigned char t = G1; take_uc(t); }
void p4027(void) { take_uc(G1); }
unsigned char p4028(void) { return G1; }
void p4029(void) { g_uc += G1; }
int p4030(unsigned char t) { return t == G1; }
void p4031(void) { g_s = 0; }
void p4032(void) { short t = 0; take_s(t); }
void p4033(void) { take_s(0); }
short p4034(void) { return 0; }
void p4035(void) { g_s += 0; }
int p4036(short t) { return t == 0; }
void p4037(void) { g_s = 1; }
void p4038(void) { short t = 1; take_s(t); }
void p4039(void) { take_s(1); }
short p4040(void) { return 1; }
void p4041(void) { g_s += 1; }
int p4042(short t) { return t == 1; }
void p4043(void) { g_s = -1; }
void p4044(void) { short t = -1; take_s(t); }
void p4045(void) { take_s(-1); }
short p4046(void) { return -1; }
void p4047(void) { g_s += -1; }
int p4048(short t) { return t == -1; }
void p4049(void) { g_s = 255; }
void p4050(void) { short t = 255; take_s(t); }
void p4051(void) { take_s(255); }
short p4052(void) { return 255; }
void p4053(void) { g_s += 255; }
int p4054(short t) { return t == 255; }
void p4055(void) { g_s = 256; }
void p4056(void) { short t = 256; take_s(t); }
void p4057(void) { take_s(256); }
short p4058(void) { return 256; }
void p4059(void) { g_s += 256; }
int p4060(short t) { return t == 256; }
void p4061(void) { g_s = -129; }
void p4062(void) { short t = -129; take_s(t); }
void p4063(void) { take_s(-129); }
short p4064(void) { return -129; }
void p4065(void) { g_s += -129; }
int p4066(short t) { return t == -129; }
void p4067(void) { g_s = 65535; }
void p4068(void) { short t = 65535; take_s(t); }
void p4069(void) { take_s(65535); }
short p4070(void) { return 65535; }
void p4071(void) { g_s += 65535; }
int p4072(short t) { return t == 65535; }
void p4073(void) { g_s = 65536; }
void p4074(void) { short t = 65536; take_s(t); }
void p4075(void) { take_s(65536); }
short p4076(void) { return 65536; }
void p4077(void) { g_s += 65536; }
int p4078(short t) { return t == 65536; }
void p4079(void) { g_s = 0x7fffffff; }
void p4080(void) { short t = 0x7fffffff; take_s(t); }
void p4081(void) { take_s(0x7fffffff); }
short p4082(void) { return 0x7fffffff; }
void p4083(void) { g_s += 0x7fffffff; }
int p4084(short t) { return t == 0x7fffffff; }
void p4085(void) { g_s = 2147483647; }
void p4086(void) { short t = 2147483647; take_s(t); }
void p4087(void) { take_s(2147483647); }
short p4088(void) { return 2147483647; }
void p4089(void) { g_s += 2147483647; }
int p4090(short t) { return t == 2147483647; }
void p4091(void) { g_s = 2147483648; }
void p4092(void) { short t = 2147483648; take_s(t); }
void p4093(void) { take_s(2147483648); }
short p4094(void) { return 2147483648; }
void p4095(void) { g_s += 2147483648; }
int p4096(short t) { return t == 2147483648; }
void p4097(void) { g_s = 4294967295u; }
void p4098(void) { short t = 4294967295u; take_s(t); }
void p4099(void) { take_s(4294967295u); }
short p4100(void) { return 4294967295u; }
void p4101(void) { g_s += 4294967295u; }
int p4102(short t) { return t == 4294967295u; }
void p4103(void) { g_s = 0xffffffffu; }
void p4104(void) { short t = 0xffffffffu; take_s(t); }
void p4105(void) { take_s(0xffffffffu); }
short p4106(void) { return 0xffffffffu; }
void p4107(void) { g_s += 0xffffffffu; }
int p4108(short t) { return t == 0xffffffffu; }
void p4109(void) { g_s = -2147483648; }
void p4110(void) { short t = -2147483648; take_s(t); }
void p4111(void) { take_s(-2147483648); }
short p4112(void) { return -2147483648; }
void p4113(void) { g_s += -2147483648; }
int p4114(short t) { return t == -2147483648; }
void p4115(void) { g_s = 0x100000000; }
void p4116(void) { short t = 0x100000000; take_s(t); }
void p4117(void) { take_s(0x100000000); }
short p4118(void) { return 0x100000000; }
void p4119(void) { g_s += 0x100000000; }
int p4120(short t) { return t == 0x100000000; }
void p4121(void) { g_s = 1e10; }
void p4122(void) { short t = 1e10; take_s(t); }
void p4123(void) { take_s(1e10); }
short p4124(void) { return 1e10; }
void p4125(void) { g_s += 1e10; }
int p4126(short t) { return t == 1e10; }
void p4127(void) { g_s = 1.5; }
void p4128(void) { short t = 1.5; take_s(t); }
void p4129(void) { take_s(1.5); }
short p4130(void) { return 1.5; }
void p4131(void) { g_s += 1.5; }
int p4132(short t) { return t == 1.5; }
void p4133(void) { g_s = 0.5f; }
void p4134(void) { short t = 0.5f; take_s(t); }
void p4135(void) { take_s(0.5f); }
short p4136(void) { return 0.5f; }
void p4137(void) { g_s += 0.5f; }
int p4138(short t) { return t == 0.5f; }
void p4139(void) { g_s = 16777217; }
void p4140(void) { short t = 16777217; take_s(t); }
void p4141(void) { take_s(16777217); }
short p4142(void) { return 16777217; }
void p4143(void) { g_s += 16777217; }
int p4144(short t) { return t == 16777217; }
void p4145(void) { g_s = 1.0; }
void p4146(void) { short t = 1.0; take_s(t); }
void p4147(void) { take_s(1.0); }
short p4148(void) { return 1.0; }
void p4149(void) { g_s += 1.0; }
int p4150(short t) { return t == 1.0; }
void p4151(void) { g_s = -0.0; }
void p4152(void) { short t = -0.0; take_s(t); }
void p4153(void) { take_s(-0.0); }
short p4154(void) { return -0.0; }
void p4155(void) { g_s += -0.0; }
int p4156(short t) { return t == -0.0; }
void p4157(void) { g_s = 'a'; }
void p4158(void) { short t = 'a'; take_s(t); }
void p4159(void) { take_s('a'); }
short p4160(void) { return 'a'; }
void p4161(void) { g_s += 'a'; }
int p4162(short t) { return t == 'a'; }
void p4163(void) { g_s = (2 + 3); }
void p4164(void) { short t = (2 + 3); take_s(t); }
void p4165(void) { take_s((2 + 3)); }
short p4166(void) { return (2 + 3); }
void p4167(void) { g_s += (2 + 3); }
int p4168(short t) { return t == (2 + 3); }
void p4169(void) { g_s = (1 << 31); }
void p4170(void) { short t = (1 << 31); take_s(t); }
void p4171(void) { take_s((1 << 31)); }
short p4172(void) { return (1 << 31); }
void p4173(void) { g_s += (1 << 31); }
int p4174(short t) { return t == (1 << 31); }
void p4175(void) { g_s = (255 + 1); }
void p4176(void) { short t = (255 + 1); take_s(t); }
void p4177(void) { take_s((255 + 1)); }
short p4178(void) { return (255 + 1); }
void p4179(void) { g_s += (255 + 1); }
int p4180(short t) { return t == (255 + 1); }
void p4181(void) { g_s = E2; }
void p4182(void) { short t = E2; take_s(t); }
void p4183(void) { take_s(E2); }
short p4184(void) { return E2; }
void p4185(void) { g_s += E2; }
int p4186(short t) { return t == E2; }
void p4187(void) { g_s = G1; }
void p4188(void) { short t = G1; take_s(t); }
void p4189(void) { take_s(G1); }
short p4190(void) { return G1; }
void p4191(void) { g_s += G1; }
int p4192(short t) { return t == G1; }
void p4193(void) { g_i = 0; }
void p4194(void) { int t = 0; take_i(t); }
void p4195(void) { take_i(0); }
int p4196(void) { return 0; }
void p4197(void) { g_i += 0; }
int p4198(int t) { return t == 0; }
void p4199(void) { g_i = 1; }
void p4200(void) { int t = 1; take_i(t); }
void p4201(void) { take_i(1); }
int p4202(void) { return 1; }
void p4203(void) { g_i += 1; }
int p4204(int t) { return t == 1; }
void p4205(void) { g_i = -1; }
void p4206(void) { int t = -1; take_i(t); }
void p4207(void) { take_i(-1); }
int p4208(void) { return -1; }
void p4209(void) { g_i += -1; }
int p4210(int t) { return t == -1; }
void p4211(void) { g_i = 255; }
void p4212(void) { int t = 255; take_i(t); }
void p4213(void) { take_i(255); }
int p4214(void) { return 255; }
void p4215(void) { g_i += 255; }
int p4216(int t) { return t == 255; }
void p4217(void) { g_i = 256; }
void p4218(void) { int t = 256; take_i(t); }
void p4219(void) { take_i(256); }
int p4220(void) { return 256; }
void p4221(void) { g_i += 256; }
int p4222(int t) { return t == 256; }
void p4223(void) { g_i = -129; }
void p4224(void) { int t = -129; take_i(t); }
void p4225(void) { take_i(-129); }
int p4226(void) { return -129; }
void p4227(void) { g_i += -129; }
int p4228(int t) { return t == -129; }
void p4229(void) { g_i = 65535; }
void p4230(void) { int t = 65535; take_i(t); }
void p4231(void) { take_i(65535); }
int p4232(void) { return 65535; }
void p4233(void) { g_i += 65535; }
int p4234(int t) { return t == 65535; }
void p4235(void) { g_i = 65536; }
void p4236(void) { int t = 65536; take_i(t); }
void p4237(void) { take_i(65536); }
int p4238(void) { return 65536; }
void p4239(void) { g_i += 65536; }
int p4240(int t) { return t == 65536; }
void p4241(void) { g_i = 0x7fffffff; }
void p4242(void) { int t = 0x7fffffff; take_i(t); }
void p4243(void) { take_i(0x7fffffff); }
int p4244(void) { return 0x7fffffff; }
void p4245(void) { g_i += 0x7fffffff; }
int p4246(int t) { return t == 0x7fffffff; }
void p4247(void) { g_i = 2147483647; }
void p4248(void) { int t = 2147483647; take_i(t); }
void p4249(void) { take_i(2147483647); }
int p4250(void) { return 2147483647; }
void p4251(void) { g_i += 2147483647; }
int p4252(int t) { return t == 2147483647; }
void p4253(void) { g_i = 2147483648; }
void p4254(void) { int t = 2147483648; take_i(t); }
void p4255(void) { take_i(2147483648); }
int p4256(void) { return 2147483648; }
void p4257(void) { g_i += 2147483648; }
int p4258(int t) { return t == 2147483648; }
void p4259(void) { g_i = 4294967295u; }
void p4260(void) { int t = 4294967295u; take_i(t); }
void p4261(void) { take_i(4294967295u); }
int p4262(void) { return 4294967295u; }
void p4263(void) { g_i += 4294967295u; }
int p4264(int t) { return t == 4294967295u; }
void p4265(void) { g_i = 0xffffffffu; }
void p4266(void) { int t = 0xffffffffu; take_i(t); }
void p4267(void) { take_i(0xffffffffu); }
int p4268(void) { return 0xffffffffu; }
void p4269(void) { g_i += 0xffffffffu; }
int p4270(int t) { return t == 0xffffffffu; }
void p4271(void) { g_i = -2147483648; }
void p4272(void) { int t = -2147483648; take_i(t); }
void p4273(void) { take_i(-2147483648); }
int p4274(void) { return -2147483648; }
void p4275(void) { g_i += -2147483648; }
int p4276(int t) { return t == -2147483648; }
void p4277(void) { g_i = 0x100000000; }
void p4278(void) { int t = 0x100000000; take_i(t); }
void p4279(void) { take_i(0x100000000); }
int p4280(void) { return 0x100000000; }
void p4281(void) { g_i += 0x100000000; }
int p4282(int t) { return t == 0x100000000; }
void p4283(void) { g_i = 1e10; }
void p4284(void) { int t = 1e10; take_i(t); }
void p4285(void) { take_i(1e10); }
int p4286(void) { return 1e10; }
void p4287(void) { g_i += 1e10; }
int p4288(int t) { return t == 1e10; }
void p4289(void) { g_i = 1.5; }
void p4290(void) { int t = 1.5; take_i(t); }
void p4291(void) { take_i(1.5); }
int p4292(void) { return 1.5; }
void p4293(void) { g_i += 1.5; }
int p4294(int t) { return t == 1.5; }
void p4295(void) { g_i = 0.5f; }
void p4296(void) { int t = 0.5f; take_i(t); }
void p4297(void) { take_i(0.5f); }
int p4298(void) { return 0.5f; }
void p4299(void) { g_i += 0.5f; }
int p4300(int t) { return t == 0.5f; }
void p4301(void) { g_i = 16777217; }
void p4302(void) { int t = 16777217; take_i(t); }
void p4303(void) { take_i(16777217); }
int p4304(void) { return 16777217; }
void p4305(void) { g_i += 16777217; }
int p4306(int t) { return t == 16777217; }
void p4307(void) { g_i = 1.0; }
void p4308(void) { int t = 1.0; take_i(t); }
void p4309(void) { take_i(1.0); }
int p4310(void) { return 1.0; }
void p4311(void) { g_i += 1.0; }
int p4312(int t) { return t == 1.0; }
void p4313(void) { g_i = -0.0; }
void p4314(void) { int t = -0.0; take_i(t); }
void p4315(void) { take_i(-0.0); }
int p4316(void) { return -0.0; }
void p4317(void) { g_i += -0.0; }
int p4318(int t) { return t == -0.0; }
void p4319(void) { g_i = 'a'; }
void p4320(void) { int t = 'a'; take_i(t); }
void p4321(void) { take_i('a'); }
int p4322(void) { return 'a'; }
void p4323(void) { g_i += 'a'; }
int p4324(int t) { return t == 'a'; }
void p4325(void) { g_i = (2 + 3); }
void p4326(void) { int t = (2 + 3); take_i(t); }
void p4327(void) { take_i((2 + 3)); }
int p4328(void) { return (2 + 3); }
void p4329(void) { g_i += (2 + 3); }
int p4330(int t) { return t == (2 + 3); }
void p4331(void) { g_i = (1 << 31); }
void p4332(void) { int t = (1 << 31); take_i(t); }
void p4333(void) { take_i((1 << 31)); }
int p4334(void) { return (1 << 31); }
void p4335(void) { g_i += (1 << 31); }
int p4336(int t) { return t == (1 << 31); }
void p4337(void) { g_i = (255 + 1); }
void p4338(void) { int t = (255 + 1); take_i(t); }
void p4339(void) { take_i((255 + 1)); }
int p4340(void) { return (255 + 1); }
void p4341(void) { g_i += (255 + 1); }
int p4342(int t) { return t == (255 + 1); }
void p4343(void) { g_i = E2; }
void p4344(void) { int t = E2; take_i(t); }
void p4345(void) { take_i(E2); }
int p4346(void) { return E2; }
void p4347(void) { g_i += E2; }
int p4348(int t) { return t == E2; }
void p4349(void) { g_i = G1; }
void p4350(void) { int t = G1; take_i(t); }
void p4351(void) { take_i(G1); }
int p4352(void) { return G1; }
void p4353(void) { g_i += G1; }
int p4354(int t) { return t == G1; }
void p4355(void) { g_u = 0; }
void p4356(void) { unsigned t = 0; take_u(t); }
void p4357(void) { take_u(0); }
unsigned p4358(void) { return 0; }
void p4359(void) { g_u += 0; }
int p4360(unsigned t) { return t == 0; }
void p4361(void) { g_u = 1; }
void p4362(void) { unsigned t = 1; take_u(t); }
void p4363(void) { take_u(1); }
unsigned p4364(void) { return 1; }
void p4365(void) { g_u += 1; }
int p4366(unsigned t) { return t == 1; }
void p4367(void) { g_u = -1; }
void p4368(void) { unsigned t = -1; take_u(t); }
void p4369(void) { take_u(-1); }
unsigned p4370(void) { return -1; }
void p4371(void) { g_u += -1; }
int p4372(unsigned t) { return t == -1; }
void p4373(void) { g_u = 255; }
void p4374(void) { unsigned t = 255; take_u(t); }
void p4375(void) { take_u(255); }
unsigned p4376(void) { return 255; }
void p4377(void) { g_u += 255; }
int p4378(unsigned t) { return t == 255; }
void p4379(void) { g_u = 256; }
void p4380(void) { unsigned t = 256; take_u(t); }
void p4381(void) { take_u(256); }
unsigned p4382(void) { return 256; }
void p4383(void) { g_u += 256; }
int p4384(unsigned t) { return t == 256; }
void p4385(void) { g_u = -129; }
void p4386(void) { unsigned t = -129; take_u(t); }
void p4387(void) { take_u(-129); }
unsigned p4388(void) { return -129; }
void p4389(void) { g_u += -129; }
int p4390(unsigned t) { return t == -129; }
void p4391(void) { g_u = 65535; }
void p4392(void) { unsigned t = 65535; take_u(t); }
void p4393(void) { take_u(65535); }
unsigned p4394(void) { return 65535; }
void p4395(void) { g_u += 65535; }
int p4396(unsigned t) { return t == 65535; }
void p4397(void) { g_u = 65536; }
void p4398(void) { unsigned t = 65536; take_u(t); }
void p4399(void) { take_u(65536); }
unsigned p4400(void) { return 65536; }
void p4401(void) { g_u += 65536; }
int p4402(unsigned t) { return t == 65536; }
void p4403(void) { g_u = 0x7fffffff; }
void p4404(void) { unsigned t = 0x7fffffff; take_u(t); }
void p4405(void) { take_u(0x7fffffff); }
unsigned p4406(void) { return 0x7fffffff; }
void p4407(void) { g_u += 0x7fffffff; }
int p4408(unsigned t) { return t == 0x7fffffff; }
void p4409(void) { g_u = 2147483647; }
void p4410(void) { unsigned t = 2147483647; take_u(t); }
void p4411(void) { take_u(2147483647); }
unsigned p4412(void) { return 2147483647; }
void p4413(void) { g_u += 2147483647; }
int p4414(unsigned t) { return t == 2147483647; }
void p4415(void) { g_u = 2147483648; }
void p4416(void) { unsigned t = 2147483648; take_u(t); }
void p4417(void) { take_u(2147483648); }
unsigned p4418(void) { return 2147483648; }
void p4419(void) { g_u += 2147483648; }
int p4420(unsigned t) { return t == 2147483648; }
void p4421(void) { g_u = 4294967295u; }
void p4422(void) { unsigned t = 4294967295u; take_u(t); }
void p4423(void) { take_u(4294967295u); }
unsigned p4424(void) { return 4294967295u; }
void p4425(void) { g_u += 4294967295u; }
int p4426(unsigned t) { return t == 4294967295u; }
void p4427(void) { g_u = 0xffffffffu; }
void p4428(void) { unsigned t = 0xffffffffu; take_u(t); }
void p4429(void) { take_u(0xffffffffu); }
unsigned p4430(void) { return 0xffffffffu; }
void p4431(void) { g_u += 0xffffffffu; }
int p4432(unsigned t) { return t == 0xffffffffu; }
void p4433(void) { g_u = -2147483648; }
void p4434(void) { unsigned t = -2147483648; take_u(t); }
void p4435(void) { take_u(-2147483648); }
unsigned p4436(void) { return -2147483648; }
void p4437(void) { g_u += -2147483648; }
int p4438(unsigned t) { return t == -2147483648; }
void p4439(void) { g_u = 0x100000000; }
void p4440(void) { unsigned t = 0x100000000; take_u(t); }
void p4441(void) { take_u(0x100000000); }
unsigned p4442(void) { return 0x100000000; }
void p4443(void) { g_u += 0x100000000; }
int p4444(unsigned t) { return t == 0x100000000; }
void p4445(void) { g_u = 1e10; }
void p4446(void) { unsigned t = 1e10; take_u(t); }
void p4447(void) { take_u(1e10); }
unsigned p4448(void) { return 1e10; }
void p4449(void) { g_u += 1e10; }
int p4450(unsigned t) { return t == 1e10; }
void p4451(void) { g_u = 1.5; }
void p4452(void) { unsigned t = 1.5; take_u(t); }
void p4453(void) { take_u(1.5); }
unsigned p4454(void) { return 1.5; }
void p4455(void) { g_u += 1.5; }
int p4456(unsigned t) { return t == 1.5; }
void p4457(void) { g_u = 0.5f; }
void p4458(void) { unsigned t = 0.5f; take_u(t); }
void p4459(void) { take_u(0.5f); }
unsigned p4460(void) { return 0.5f; }
void p4461(void) { g_u += 0.5f; }
int p4462(unsigned t) { return t == 0.5f; }
void p4463(void) { g_u = 16777217; }
void p4464(void) { unsigned t = 16777217; take_u(t); }
void p4465(void) { take_u(16777217); }
unsigned p4466(void) { return 16777217; }
void p4467(void) { g_u += 16777217; }
int p4468(unsigned t) { return t == 16777217; }
void p4469(void) { g_u = 1.0; }
void p4470(void) { unsigned t = 1.0; take_u(t); }
void p4471(void) { take_u(1.0); }
unsigned p4472(void) { return 1.0; }
void p4473(void) { g_u += 1.0; }
int p4474(unsigned t) { return t == 1.0; }
void p4475(void) { g_u = -0.0; }
void p4476(void) { unsigned t = -0.0; take_u(t); }
void p4477(void) { take_u(-0.0); }
unsigned p4478(void) { return -0.0; }
void p4479(void) { g_u += -0.0; }
int p4480(unsigned t) { return t == -0.0; }
void p4481(void) { g_u = 'a'; }
void p4482(void) { unsigned t = 'a'; take_u(t); }
void p4483(void) { take_u('a'); }
unsigned p4484(void) { return 'a'; }
void p4485(void) { g_u += 'a'; }
int p4486(unsigned t) { return t == 'a'; }
void p4487(void) { g_u = (2 + 3); }
void p4488(void) { unsigned t = (2 + 3); take_u(t); }
void p4489(void) { take_u((2 + 3)); }
unsigned p4490(void) { return (2 + 3); }
void p4491(void) { g_u += (2 + 3); }
int p4492(unsigned t) { return t == (2 + 3); }
void p4493(void) { g_u = (1 << 31); }
void p4494(void) { unsigned t = (1 << 31); take_u(t); }
void p4495(void) { take_u((1 << 31)); }
unsigned p4496(void) { return (1 << 31); }
void p4497(void) { g_u += (1 << 31); }
int p4498(unsigned t) { return t == (1 << 31); }
void p4499(void) { g_u = (255 + 1); }
void p4500(void) { unsigned t = (255 + 1); take_u(t); }
void p4501(void) { take_u((255 + 1)); }
unsigned p4502(void) { return (255 + 1); }
void p4503(void) { g_u += (255 + 1); }
int p4504(unsigned t) { return t == (255 + 1); }
void p4505(void) { g_u = E2; }
void p4506(void) { unsigned t = E2; take_u(t); }
void p4507(void) { take_u(E2); }
unsigned p4508(void) { return E2; }
void p4509(void) { g_u += E2; }
int p4510(unsigned t) { return t == E2; }
void p4511(void) { g_u = G1; }
void p4512(void) { unsigned t = G1; take_u(t); }
void p4513(void) { take_u(G1); }
unsigned p4514(void) { return G1; }
void p4515(void) { g_u += G1; }
int p4516(unsigned t) { return t == G1; }
void p4517(void) { g_l = 0; }
void p4518(void) { long t = 0; take_l(t); }
void p4519(void) { take_l(0); }
long p4520(void) { return 0; }
void p4521(void) { g_l += 0; }
int p4522(long t) { return t == 0; }
void p4523(void) { g_l = 1; }
void p4524(void) { long t = 1; take_l(t); }
void p4525(void) { take_l(1); }
long p4526(void) { return 1; }
void p4527(void) { g_l += 1; }
int p4528(long t) { return t == 1; }
void p4529(void) { g_l = -1; }
void p4530(void) { long t = -1; take_l(t); }
void p4531(void) { take_l(-1); }
long p4532(void) { return -1; }
void p4533(void) { g_l += -1; }
int p4534(long t) { return t == -1; }
void p4535(void) { g_l = 255; }
void p4536(void) { long t = 255; take_l(t); }
void p4537(void) { take_l(255); }
long p4538(void) { return 255; }
void p4539(void) { g_l += 255; }
int p4540(long t) { return t == 255; }
void p4541(void) { g_l = 256; }
void p4542(void) { long t = 256; take_l(t); }
void p4543(void) { take_l(256); }
long p4544(void) { return 256; }
void p4545(void) { g_l += 256; }
int p4546(long t) { return t == 256; }
void p4547(void) { g_l = -129; }
void p4548(void) { long t = -129; take_l(t); }
void p4549(void) { take_l(-129); }
long p4550(void) { return -129; }
void p4551(void) { g_l += -129; }
int p4552(long t) { return t == -129; }
void p4553(void) { g_l = 65535; }
void p4554(void) { long t = 65535; take_l(t); }
void p4555(void) { take_l(65535); }
long p4556(void) { return 65535; }
void p4557(void) { g_l += 65535; }
int p4558(long t) { return t == 65535; }
void p4559(void) { g_l = 65536; }
void p4560(void) { long t = 65536; take_l(t); }
void p4561(void) { take_l(65536); }
long p4562(void) { return 65536; }
void p4563(void) { g_l += 65536; }
int p4564(long t) { return t == 65536; }
void p4565(void) { g_l = 0x7fffffff; }
void p4566(void) { long t = 0x7fffffff; take_l(t); }
void p4567(void) { take_l(0x7fffffff); }
long p4568(void) { return 0x7fffffff; }
void p4569(void) { g_l += 0x7fffffff; }
int p4570(long t) { return t == 0x7fffffff; }
void p4571(void) { g_l = 2147483647; }
void p4572(void) { long t = 2147483647; take_l(t); }
void p4573(void) { take_l(2147483647); }
long p4574(void) { return 2147483647; }
void p4575(void) { g_l += 2147483647; }
int p4576(long t) { return t == 2147483647; }
void p4577(void) { g_l = 2147483648; }
void p4578(void) { long t = 2147483648; take_l(t); }
void p4579(void) { take_l(2147483648); }
long p4580(void) { return 2147483648; }
void p4581(void) { g_l += 2147483648; }
int p4582(long t) { return t == 2147483648; }
void p4583(void) { g_l = 4294967295u; }
void p4584(void) { long t = 4294967295u; take_l(t); }
void p4585(void) { take_l(4294967295u); }
long p4586(void) { return 4294967295u; }
void p4587(void) { g_l += 4294967295u; }
int p4588(long t) { return t == 4294967295u; }
void p4589(void) { g_l = 0xffffffffu; }
void p4590(void) { long t = 0xffffffffu; take_l(t); }
void p4591(void) { take_l(0xffffffffu); }
long p4592(void) { return 0xffffffffu; }
void p4593(void) { g_l += 0xffffffffu; }
int p4594(long t) { return t == 0xffffffffu; }
void p4595(void) { g_l = -2147483648; }
void p4596(void) { long t = -2147483648; take_l(t); }
void p4597(void) { take_l(-2147483648); }
long p4598(void) { return -2147483648; }
void p4599(void) { g_l += -2147483648; }
int p4600(long t) { return t == -2147483648; }
void p4601(void) { g_l = 0x100000000; }
void p4602(void) { long t = 0x100000000; take_l(t); }
void p4603(void) { take_l(0x100000000); }
long p4604(void) { return 0x100000000; }
void p4605(void) { g_l += 0x100000000; }
int p4606(long t) { return t == 0x100000000; }
void p4607(void) { g_l = 1e10; }
void p4608(void) { long t = 1e10; take_l(t); }
void p4609(void) { take_l(1e10); }
long p4610(void) { return 1e10; }
void p4611(void) { g_l += 1e10; }
int p4612(long t) { return t == 1e10; }
void p4613(void) { g_l = 1.5; }
void p4614(void) { long t = 1.5; take_l(t); }
void p4615(void) { take_l(1.5); }
long p4616(void) { return 1.5; }
void p4617(void) { g_l += 1.5; }
int p4618(long t) { return t == 1.5; }
void p4619(void) { g_l = 0.5f; }
void p4620(void) { long t = 0.5f; take_l(t); }
void p4621(void) { take_l(0.5f); }
long p4622(void) { return 0.5f; }
void p4623(void) { g_l += 0.5f; }
int p4624(long t) { return t == 0.5f; }
void p4625(void) { g_l = 16777217; }
void p4626(void) { long t = 16777217; take_l(t); }
void p4627(void) { take_l(16777217); }
long p4628(void) { return 16777217; }
void p4629(void) { g_l += 16777217; }
int p4630(long t) { return t == 16777217; }
void p4631(void) { g_l = 1.0; }
void p4632(void) { long t = 1.0; take_l(t); }
void p4633(void) { take_l(1.0); }
long p4634(void) { return 1.0; }
void p4635(void) { g_l += 1.0; }
int p4636(long t) { return t == 1.0; }
void p4637(void) { g_l = -0.0; }
void p4638(void) { long t = -0.0; take_l(t); }
void p4639(void) { take_l(-0.0); }
long p4640(void) { return -0.0; }
void p4641(void) { g_l += -0.0; }
int p4642(long t) { return t == -0.0; }
void p4643(void) { g_l = 'a'; }
void p4644(void) { long t = 'a'; take_l(t); }
void p4645(void) { take_l('a'); }
long p4646(void) { return 'a'; }
void p4647(void) { g_l += 'a'; }
int p4648(long t) { return t == 'a'; }
void p4649(void) { g_l = (2 + 3); }
void p4650(void) { long t = (2 + 3); take_l(t); }
void p4651(void) { take_l((2 + 3)); }
long p4652(void) { return (2 + 3); }
void p4653(void) { g_l += (2 + 3); }
int p4654(long t) { return t == (2 + 3); }
void p4655(void) { g_l = (1 << 31); }
void p4656(void) { long t = (1 << 31); take_l(t); }
void p4657(void) { take_l((1 << 31)); }
long p4658(void) { return (1 << 31); }
void p4659(void) { g_l += (1 << 31); }
int p4660(long t) { return t == (1 << 31); }
void p4661(void) { g_l = (255 + 1); }
void p4662(void) { long t = (255 + 1); take_l(t); }
void p4663(void) { take_l((255 + 1)); }
long p4664(void) { return (255 + 1); }
void p4665(void) { g_l += (255 + 1); }
int p4666(long t) { return t == (255 + 1); }
void p4667(void) { g_l = E2; }
void p4668(void) { long t = E2; take_l(t); }
void p4669(void) { take_l(E2); }
long p4670(void) { return E2; }
void p4671(void) { g_l += E2; }
int p4672(long t) { return t == E2; }
void p4673(void) { g_l = G1; }
void p4674(void) { long t = G1; take_l(t); }
void p4675(void) { take_l(G1); }
long p4676(void) { return G1; }
void p4677(void) { g_l += G1; }
int p4678(long t) { return t == G1; }
void p4679(void) { g_ul = 0; }
void p4680(void) { unsigned long t = 0; take_ul(t); }
void p4681(void) { take_ul(0); }
unsigned long p4682(void) { return 0; }
void p4683(void) { g_ul += 0; }
int p4684(unsigned long t) { return t == 0; }
void p4685(void) { g_ul = 1; }
void p4686(void) { unsigned long t = 1; take_ul(t); }
void p4687(void) { take_ul(1); }
unsigned long p4688(void) { return 1; }
void p4689(void) { g_ul += 1; }
int p4690(unsigned long t) { return t == 1; }
void p4691(void) { g_ul = -1; }
void p4692(void) { unsigned long t = -1; take_ul(t); }
void p4693(void) { take_ul(-1); }
unsigned long p4694(void) { return -1; }
void p4695(void) { g_ul += -1; }
int p4696(unsigned long t) { return t == -1; }
void p4697(void) { g_ul = 255; }
void p4698(void) { unsigned long t = 255; take_ul(t); }
void p4699(void) { take_ul(255); }
unsigned long p4700(void) { return 255; }
void p4701(void) { g_ul += 255; }
int p4702(unsigned long t) { return t == 255; }
void p4703(void) { g_ul = 256; }
void p4704(void) { unsigned long t = 256; take_ul(t); }
void p4705(void) { take_ul(256); }
unsigned long p4706(void) { return 256; }
void p4707(void) { g_ul += 256; }
int p4708(unsigned long t) { return t == 256; }
void p4709(void) { g_ul = -129; }
void p4710(void) { unsigned long t = -129; take_ul(t); }
void p4711(void) { take_ul(-129); }
unsigned long p4712(void) { return -129; }
void p4713(void) { g_ul += -129; }
int p4714(unsigned long t) { return t == -129; }
void p4715(void) { g_ul = 65535; }
void p4716(void) { unsigned long t = 65535; take_ul(t); }
void p4717(void) { take_ul(65535); }
unsigned long p4718(void) { return 65535; }
void p4719(void) { g_ul += 65535; }
int p4720(unsigned long t) { return t == 65535; }
void p4721(void) { g_ul = 65536; }
void p4722(void) { unsigned long t = 65536; take_ul(t); }
void p4723(void) { take_ul(65536); }
unsigned long p4724(void) { return 65536; }
void p4725(void) { g_ul += 65536; }
int p4726(unsigned long t) { return t == 65536; }
void p4727(void) { g_ul = 0x7fffffff; }
void p4728(void) { unsigned long t = 0x7fffffff; take_ul(t); }
void p4729(void) { take_ul(0x7fffffff); }
unsigned long p4730(void) { return 0x7fffffff; }
void p4731(void) { g_ul += 0x7fffffff; }
int p4732(unsigned long t) { return t == 0x7fffffff; }
void p4733(void) { g_ul = 2147483647; }
void p4734(void) { unsigned long t = 2147483647; take_ul(t); }
void p4735(void) { take_ul(2147483647); }
unsigned long p4736(void) { return 2147483647; }
void p4737(void) { g_ul += 2147483647; }
int p4738(unsigned long t) { return t == 2147483647; }
void p4739(void) { g_ul = 2147483648; }
void p4740(void) { unsigned long t = 2147483648; take_ul(t); }
void p4741(void) { take_ul(2147483648); }
unsigned long p4742(void) { return 2147483648; }
void p4743(void) { g_ul += 2147483648; }
int p4744(unsigned long t) { return t == 2147483648; }
void p4745(void) { g_ul = 4294967295u; }
void p4746(void) { unsigned long t = 4294967295u; take_ul(t); }
void p4747(void) { take_ul(4294967295u); }
unsigned long p4748(void) { return 4294967295u; }
void p4749(void) { g_ul += 4294967295u; }
int p4750(unsigned long t) { return t == 4294967295u; }
void p4751(void) { g_ul = 0xffffffffu; }
void p4752(void) { unsigned long t = 0xffffffffu; take_ul(t); }
void p4753(void) { take_ul(0xffffffffu); }
unsigned long p4754(void) { return 0xffffffffu; }
void p4755(void) { g_ul += 0xffffffffu; }
int p4756(unsigned long t) { return t == 0xffffffffu; }
void p4757(void) { g_ul = -2147483648; }
void p4758(void) { unsigned long t = -2147483648; take_ul(t); }
void p4759(void) { take_ul(-2147483648); }
unsigned long p4760(void) { return -2147483648; }
void p4761(void) { g_ul += -2147483648; }
int p4762(unsigned long t) { return t == -2147483648; }
void p4763(void) { g_ul = 0x100000000; }
void p4764(void) { unsigned long t = 0x100000000; take_ul(t); }
void p4765(void) { take_ul(0x100000000); }
unsigned long p4766(void) { return 0x100000000; }
void p4767(void) { g_ul += 0x100000000; }
int p4768(unsigned long t) { return t == 0x100000000; }
void p4769(void) { g_ul = 1e10; }
void p4770(void) { unsigned long t = 1e10; take_ul(t); }
void p4771(void) { take_ul(1e10); }
unsigned long p4772(void) { return 1e10; }
void p4773(void) { g_ul += 1e10; }
int p4774(unsigned long t) { return t == 1e10; }
void p4775(void) { g_ul = 1.5; }
void p4776(void) { unsigned long t = 1.5; take_ul(t); }
void p4777(void) { take_ul(1.5); }
unsigned long p4778(void) { return 1.5; }
void p4779(void) { g_ul += 1.5; }
int p4780(unsigned long t) { return t == 1.5; }
void p4781(void) { g_ul = 0.5f; }
void p4782(void) { unsigned long t = 0.5f; take_ul(t); }
void p4783(void) { take_ul(0.5f); }
unsigned long p4784(void) { return 0.5f; }
void p4785(void) { g_ul += 0.5f; }
int p4786(unsigned long t) { return t == 0.5f; }
void p4787(void) { g_ul = 16777217; }
void p4788(void) { unsigned long t = 16777217; take_ul(t); }
void p4789(void) { take_ul(16777217); }
unsigned long p4790(void) { return 16777217; }
void p4791(void) { g_ul += 16777217; }
int p4792(unsigned long t) { return t == 16777217; }
void p4793(void) { g_ul = 1.0; }
void p4794(void) { unsigned long t = 1.0; take_ul(t); }
void p4795(void) { take_ul(1.0); }
unsigned long p4796(void) { return 1.0; }
void p4797(void) { g_ul += 1.0; }
int p4798(unsigned long t) { return t == 1.0; }
void p4799(void) { g_ul = -0.0; }
void p4800(void) { unsigned long t = -0.0; take_ul(t); }
void p4801(void) { take_ul(-0.0); }
unsigned long p4802(void) { return -0.0; }
void p4803(void) { g_ul += -0.0; }
int p4804(unsigned long t) { return t == -0.0; }
void p4805(void) { g_ul = 'a'; }
void p4806(void) { unsigned long t = 'a'; take_ul(t); }
void p4807(void) { take_ul('a'); }
unsigned long p4808(void) { return 'a'; }
void p4809(void) { g_ul += 'a'; }
int p4810(unsigned long t) { return t == 'a'; }
void p4811(void) { g_ul = (2 + 3); }
void p4812(void) { unsigned long t = (2 + 3); take_ul(t); }
void p4813(void) { take_ul((2 + 3)); }
unsigned long p4814(void) { return (2 + 3); }
void p4815(void) { g_ul += (2 + 3); }
int p4816(unsigned long t) { return t == (2 + 3); }
void p4817(void) { g_ul = (1 << 31); }
void p4818(void) { unsigned long t = (1 << 31); take_ul(t); }
void p4819(void) { take_ul((1 << 31)); }
unsigned long p4820(void) { return (1 << 31); }
void p4821(void) { g_ul += (1 << 31); }
int p4822(unsigned long t) { return t == (1 << 31); }
void p4823(void) { g_ul = (255 + 1); }
void p4824(void) { unsigned long t = (255 + 1); take_ul(t); }
void p4825(void) { take_ul((255 + 1)); }
unsigned long p4826(void) { return (255 + 1); }
void p4827(void) { g_ul += (255 + 1); }
int p4828(unsigned long t) { return t == (255 + 1); }
void p4829(void) { g_ul = E2; }
void p4830(void) { unsigned long t = E2; take_ul(t); }
void p4831(void) { take_ul(E2); }
unsigned long p4832(void) { return E2; }
void p4833(void) { g_ul += E2; }
int p4834(unsigned long t) { return t == E2; }
void p4835(void) { g_ul = G1; }
void p4836(void) { unsigned long t = G1; take_ul(t); }
void p4837(void) { take_ul(G1); }
unsigned long p4838(void) { return G1; }
void p4839(void) { g_ul += G1; }
int p4840(unsigned long t) { return t == G1; }
void p4841(void) { g_e = 0; }
void p4842(void) { enum E t = 0; take_e(t); }
void p4843(void) { take_e(0); }
enum E p4844(void) { return 0; }
void p4845(void) { g_e += 0; }
int p4846(enum E t) { return t == 0; }
void p4847(void) { g_e = 1; }
void p4848(void) { enum E t = 1; take_e(t); }
void p4849(void) { take_e(1); }
enum E p4850(void) { return 1; }
void p4851(void) { g_e += 1; }
int p4852(enum E t) { return t == 1; }
void p4853(void) { g_e = -1; }
void p4854(void) { enum E t = -1; take_e(t); }
void p4855(void) { take_e(-1); }
enum E p4856(void) { return -1; }
void p4857(void) { g_e += -1; }
int p4858(enum E t) { return t == -1; }
void p4859(void) { g_e = 255; }
void p4860(void) { enum E t = 255; take_e(t); }
void p4861(void) { take_e(255); }
enum E p4862(void) { return 255; }
void p4863(void) { g_e += 255; }
int p4864(enum E t) { return t == 255; }
void p4865(void) { g_e = 256; }
void p4866(void) { enum E t = 256; take_e(t); }
void p4867(void) { take_e(256); }
enum E p4868(void) { return 256; }
void p4869(void) { g_e += 256; }
int p4870(enum E t) { return t == 256; }
void p4871(void) { g_e = -129; }
void p4872(void) { enum E t = -129; take_e(t); }
void p4873(void) { take_e(-129); }
enum E p4874(void) { return -129; }
void p4875(void) { g_e += -129; }
int p4876(enum E t) { return t == -129; }
void p4877(void) { g_e = 65535; }
void p4878(void) { enum E t = 65535; take_e(t); }
void p4879(void) { take_e(65535); }
enum E p4880(void) { return 65535; }
void p4881(void) { g_e += 65535; }
int p4882(enum E t) { return t == 65535; }
void p4883(void) { g_e = 65536; }
void p4884(void) { enum E t = 65536; take_e(t); }
void p4885(void) { take_e(65536); }
enum E p4886(void) { return 65536; }
void p4887(void) { g_e += 65536; }
int p4888(enum E t) { return t == 65536; }
void p4889(void) { g_e = 0x7fffffff; }
void p4890(void) { enum E t = 0x7fffffff; take_e(t); }
void p4891(void) { take_e(0x7fffffff); }
enum E p4892(void) { return 0x7fffffff; }
void p4893(void) { g_e += 0x7fffffff; }
int p4894(enum E t) { return t == 0x7fffffff; }
void p4895(void) { g_e = 2147483647; }
void p4896(void) { enum E t = 2147483647; take_e(t); }
void p4897(void) { take_e(2147483647); }
enum E p4898(void) { return 2147483647; }
void p4899(void) { g_e += 2147483647; }
int p4900(enum E t) { return t == 2147483647; }
void p4901(void) { g_e = 2147483648; }
void p4902(void) { enum E t = 2147483648; take_e(t); }
void p4903(void) { take_e(2147483648); }
enum E p4904(void) { return 2147483648; }
void p4905(void) { g_e += 2147483648; }
int p4906(enum E t) { return t == 2147483648; }
void p4907(void) { g_e = 4294967295u; }
void p4908(void) { enum E t = 4294967295u; take_e(t); }
void p4909(void) { take_e(4294967295u); }
enum E p4910(void) { return 4294967295u; }
void p4911(void) { g_e += 4294967295u; }
int p4912(enum E t) { return t == 4294967295u; }
void p4913(void) { g_e = 0xffffffffu; }
void p4914(void) { enum E t = 0xffffffffu; take_e(t); }
void p4915(void) { take_e(0xffffffffu); }
enum E p4916(void) { return 0xffffffffu; }
void p4917(void) { g_e += 0xffffffffu; }
int p4918(enum E t) { return t == 0xffffffffu; }
void p4919(void) { g_e = -2147483648; }
void p4920(void) { enum E t = -2147483648; take_e(t); }
void p4921(void) { take_e(-2147483648); }
enum E p4922(void) { return -2147483648; }
void p4923(void) { g_e += -2147483648; }
int p4924(enum E t) { return t == -2147483648; }
void p4925(void) { g_e = 0x100000000; }
void p4926(void) { enum E t = 0x100000000; take_e(t); }
void p4927(void) { take_e(0x100000000); }
enum E p4928(void) { return 0x100000000; }
void p4929(void) { g_e += 0x100000000; }
int p4930(enum E t) { return t == 0x100000000; }
void p4931(void) { g_e = 1e10; }
void p4932(void) { enum E t = 1e10; take_e(t); }
void p4933(void) { take_e(1e10); }
enum E p4934(void) { return 1e10; }
void p4935(void) { g_e += 1e10; }
int p4936(enum E t) { return t == 1e10; }
void p4937(void) { g_e = 1.5; }
void p4938(void) { enum E t = 1.5; take_e(t); }
void p4939(void) { take_e(1.5); }
enum E p4940(void) { return 1.5; }
void p4941(void) { g_e += 1.5; }
int p4942(enum E t) { return t == 1.5; }
void p4943(void) { g_e = 0.5f; }
void p4944(void) { enum E t = 0.5f; take_e(t); }
void p4945(void) { take_e(0.5f); }
enum E p4946(void) { return 0.5f; }
void p4947(void) { g_e += 0.5f; }
int p4948(enum E t) { return t == 0.5f; }
void p4949(void) { g_e = 16777217; }
void p4950(void) { enum E t = 16777217; take_e(t); }
void p4951(void) { take_e(16777217); }
enum E p4952(void) { return 16777217; }
void p4953(void) { g_e += 16777217; }
int p4954(enum E t) { return t == 16777217; }
void p4955(void) { g_e = 1.0; }
void p4956(void) { enum E t = 1.0; take_e(t); }
void p4957(void) { take_e(1.0); }
enum E p4958(void) { return 1.0; }
void p4959(void) { g_e += 1.0; }
int p4960(enum E t) { return t == 1.0; }
void p4961(void) { g_e = -0.0; }
void p4962(void) { enum E t = -0.0; take_e(t); }
void p4963(void) { take_e(-0.0); }
enum E p4964(void) { return -0.0; }
void p4965(void) { g_e += -0.0; }
int p4966(enum E t) { return t == -0.0; }
void p4967(void) { g_e = 'a'; }
void p4968(void) { enum E t = 'a'; take_e(t); }
void p4969(void) { take_e('a'); }
enum E p4970(void) { return 'a'; }
void p4971(void) { g_e += 'a'; }
int p4972(enum E t) { return t == 'a'; }
void p4973(void) { g_e = (2 + 3); }
void p4974(void) { enum E t = (2 + 3); take_e(t); }
void p4975(void) { take_e((2 + 3)); }
enum E p4976(void) { return (2 + 3); }
void p4977(void) { g_e += (2 + 3); }
int p4978(enum E t) { return t == (2 + 3); }
void p4979(void) { g_e = (1 << 31); }
void p4980(void) { enum E t = (1 << 31); take_e(t); }
void p4981(void) { take_e((1 << 31)); }
enum E p4982(void) { return (1 << 31); }
void p4983(void) { g_e += (1 << 31); }
int p4984(enum E t) { return t == (1 << 31); }
void p4985(void) { g_e = (255 + 1); }
void p4986(void) { enum E t = (255 + 1); take_e(t); }
void p4987(void) { take_e((255 + 1)); }
enum E p4988(void) { return (255 + 1); }
void p4989(void) { g_e += (255 + 1); }
int p4990(enum E t) { return t == (255 + 1); }
void p4991(void) { g_e = E2; }
void p4992(void) { enum E t = E2; take_e(t); }
void p4993(void) { take_e(E2); }
enum E p4994(void) { return E2; }
void p4995(void) { g_e += E2; }
int p4996(enum E t) { return t == E2; }
void p4997(void) { g_e = G1; }
void p4998(void) { enum E t = G1; take_e(t); }
void p4999(void) { take_e(G1); }
enum E p5000(void) { return G1; }
void p5001(void) { g_e += G1; }
int p5002(enum E t) { return t == G1; }
void p5003(void) { g_f = 0; }
void p5004(void) { float t = 0; take_f(t); }
void p5005(void) { take_f(0); }
float p5006(void) { return 0; }
void p5007(void) { g_f += 0; }
int p5008(float t) { return t == 0; }
void p5009(void) { g_f = 1; }
void p5010(void) { float t = 1; take_f(t); }
void p5011(void) { take_f(1); }
float p5012(void) { return 1; }
void p5013(void) { g_f += 1; }
int p5014(float t) { return t == 1; }
void p5015(void) { g_f = -1; }
void p5016(void) { float t = -1; take_f(t); }
void p5017(void) { take_f(-1); }
float p5018(void) { return -1; }
void p5019(void) { g_f += -1; }
int p5020(float t) { return t == -1; }
void p5021(void) { g_f = 255; }
void p5022(void) { float t = 255; take_f(t); }
void p5023(void) { take_f(255); }
float p5024(void) { return 255; }
void p5025(void) { g_f += 255; }
int p5026(float t) { return t == 255; }
void p5027(void) { g_f = 256; }
void p5028(void) { float t = 256; take_f(t); }
void p5029(void) { take_f(256); }
float p5030(void) { return 256; }
void p5031(void) { g_f += 256; }
int p5032(float t) { return t == 256; }
void p5033(void) { g_f = -129; }
void p5034(void) { float t = -129; take_f(t); }
void p5035(void) { take_f(-129); }
float p5036(void) { return -129; }
void p5037(void) { g_f += -129; }
int p5038(float t) { return t == -129; }
void p5039(void) { g_f = 65535; }
void p5040(void) { float t = 65535; take_f(t); }
void p5041(void) { take_f(65535); }
float p5042(void) { return 65535; }
void p5043(void) { g_f += 65535; }
int p5044(float t) { return t == 65535; }
void p5045(void) { g_f = 65536; }
void p5046(void) { float t = 65536; take_f(t); }
void p5047(void) { take_f(65536); }
float p5048(void) { return 65536; }
void p5049(void) { g_f += 65536; }
int p5050(float t) { return t == 65536; }
void p5051(void) { g_f = 0x7fffffff; }
void p5052(void) { float t = 0x7fffffff; take_f(t); }
void p5053(void) { take_f(0x7fffffff); }
float p5054(void) { return 0x7fffffff; }
void p5055(void) { g_f += 0x7fffffff; }
int p5056(float t) { return t == 0x7fffffff; }
void p5057(void) { g_f = 2147483647; }
void p5058(void) { float t = 2147483647; take_f(t); }
void p5059(void) { take_f(2147483647); }
float p5060(void) { return 2147483647; }
void p5061(void) { g_f += 2147483647; }
int p5062(float t) { return t == 2147483647; }
void p5063(void) { g_f = 2147483648; }
void p5064(void) { float t = 2147483648; take_f(t); }
void p5065(void) { take_f(2147483648); }
float p5066(void) { return 2147483648; }
void p5067(void) { g_f += 2147483648; }
int p5068(float t) { return t == 2147483648; }
void p5069(void) { g_f = 4294967295u; }
void p5070(void) { float t = 4294967295u; take_f(t); }
void p5071(void) { take_f(4294967295u); }
float p5072(void) { return 4294967295u; }
void p5073(void) { g_f += 4294967295u; }
int p5074(float t) { return t == 4294967295u; }
void p5075(void) { g_f = 0xffffffffu; }
void p5076(void) { float t = 0xffffffffu; take_f(t); }
void p5077(void) { take_f(0xffffffffu); }
float p5078(void) { return 0xffffffffu; }
void p5079(void) { g_f += 0xffffffffu; }
int p5080(float t) { return t == 0xffffffffu; }
void p5081(void) { g_f = -2147483648; }
void p5082(void) { float t = -2147483648; take_f(t); }
void p5083(void) { take_f(-2147483648); }
float p5084(void) { return -2147483648; }
void p5085(void) { g_f += -2147483648; }
int p5086(float t) { return t == -2147483648; }
void p5087(void) { g_f = 0x100000000; }
void p5088(void) { float t = 0x100000000; take_f(t); }
void p5089(void) { take_f(0x100000000); }
float p5090(void) { return 0x100000000; }
void p5091(void) { g_f += 0x100000000; }
int p5092(float t) { return t == 0x100000000; }
void p5093(void) { g_f = 1e10; }
void p5094(void) { float t = 1e10; take_f(t); }
void p5095(void) { take_f(1e10); }
float p5096(void) { return 1e10; }
void p5097(void) { g_f += 1e10; }
int p5098(float t) { return t == 1e10; }
void p5099(void) { g_f = 1.5; }
void p5100(void) { float t = 1.5; take_f(t); }
void p5101(void) { take_f(1.5); }
float p5102(void) { return 1.5; }
void p5103(void) { g_f += 1.5; }
int p5104(float t) { return t == 1.5; }
void p5105(void) { g_f = 0.5f; }
void p5106(void) { float t = 0.5f; take_f(t); }
void p5107(void) { take_f(0.5f); }
float p5108(void) { return 0.5f; }
void p5109(void) { g_f += 0.5f; }
int p5110(float t) { return t == 0.5f; }
void p5111(void) { g_f = 16777217; }
void p5112(void) { float t = 16777217; take_f(t); }
void p5113(void) { take_f(16777217); }
float p5114(void) { return 16777217; }
void p5115(void) { g_f += 16777217; }
int p5116(float t) { return t == 16777217; }
void p5117(void) { g_f = 1.0; }
void p5118(void) { float t = 1.0; take_f(t); }
void p5119(void) { take_f(1.0); }
float p5120(void) { return 1.0; }
void p5121(void) { g_f += 1.0; }
int p5122(float t) { return t == 1.0; }
void p5123(void) { g_f = -0.0; }
void p5124(void) { float t = -0.0; take_f(t); }
void p5125(void) { take_f(-0.0); }
float p5126(void) { return -0.0; }
void p5127(void) { g_f += -0.0; }
int p5128(float t) { return t == -0.0; }
void p5129(void) { g_f = 'a'; }
void p5130(void) { float t = 'a'; take_f(t); }
void p5131(void) { take_f('a'); }
float p5132(void) { return 'a'; }
void p5133(void) { g_f += 'a'; }
int p5134(float t) { return t == 'a'; }
void p5135(void) { g_f = (2 + 3); }
void p5136(void) { float t = (2 + 3); take_f(t); }
void p5137(void) { take_f((2 + 3)); }
float p5138(void) { return (2 + 3); }
void p5139(void) { g_f += (2 + 3); }
int p5140(float t) { return t == (2 + 3); }
void p5141(void) { g_f = (1 << 31); }
void p5142(void) { float t = (1 << 31); take_f(t); }
void p5143(void) { take_f((1 << 31)); }
float p5144(void) { return (1 << 31); }
void p5145(void) { g_f += (1 << 31); }
int p5146(float t) { return t == (1 << 31); }
void p5147(void) { g_f = (255 + 1); }
void p5148(void) { float t = (255 + 1); take_f(t); }
void p5149(void) { take_f((255 + 1)); }
float p5150(void) { return (255 + 1); }
void p5151(void) { g_f += (255 + 1); }
int p5152(float t) { return t == (255 + 1); }
void p5153(void) { g_f = E2; }
void p5154(void) { float t = E2; take_f(t); }
void p5155(void) { take_f(E2); }
float p5156(void) { return E2; }
void p5157(void) { g_f += E2; }
int p5158(float t) { return t == E2; }
void p5159(void) { g_f = G1; }
void p5160(void) { float t = G1; take_f(t); }
void p5161(void) { take_f(G1); }
float p5162(void) { return G1; }
void p5163(void) { g_f += G1; }
int p5164(float t) { return t == G1; }
void p5165(void) { g_d = 0; }
void p5166(void) { double t = 0; take_d(t); }
void p5167(void) { take_d(0); }
double p5168(void) { return 0; }
void p5169(void) { g_d += 0; }
int p5170(double t) { return t == 0; }
void p5171(void) { g_d = 1; }
void p5172(void) { double t = 1; take_d(t); }
void p5173(void) { take_d(1); }
double p5174(void) { return 1; }
void p5175(void) { g_d += 1; }
int p5176(double t) { return t == 1; }
void p5177(void) { g_d = -1; }
void p5178(void) { double t = -1; take_d(t); }
void p5179(void) { take_d(-1); }
double p5180(void) { return -1; }
void p5181(void) { g_d += -1; }
int p5182(double t) { return t == -1; }
void p5183(void) { g_d = 255; }
void p5184(void) { double t = 255; take_d(t); }
void p5185(void) { take_d(255); }
double p5186(void) { return 255; }
void p5187(void) { g_d += 255; }
int p5188(double t) { return t == 255; }
void p5189(void) { g_d = 256; }
void p5190(void) { double t = 256; take_d(t); }
void p5191(void) { take_d(256); }
double p5192(void) { return 256; }
void p5193(void) { g_d += 256; }
int p5194(double t) { return t == 256; }
void p5195(void) { g_d = -129; }
void p5196(void) { double t = -129; take_d(t); }
void p5197(void) { take_d(-129); }
double p5198(void) { return -129; }
void p5199(void) { g_d += -129; }
int p5200(double t) { return t == -129; }
void p5201(void) { g_d = 65535; }
void p5202(void) { double t = 65535; take_d(t); }
void p5203(void) { take_d(65535); }
double p5204(void) { return 65535; }
void p5205(void) { g_d += 65535; }
int p5206(double t) { return t == 65535; }
void p5207(void) { g_d = 65536; }
void p5208(void) { double t = 65536; take_d(t); }
void p5209(void) { take_d(65536); }
double p5210(void) { return 65536; }
void p5211(void) { g_d += 65536; }
int p5212(double t) { return t == 65536; }
void p5213(void) { g_d = 0x7fffffff; }
void p5214(void) { double t = 0x7fffffff; take_d(t); }
void p5215(void) { take_d(0x7fffffff); }
double p5216(void) { return 0x7fffffff; }
void p5217(void) { g_d += 0x7fffffff; }
int p5218(double t) { return t == 0x7fffffff; }
void p5219(void) { g_d = 2147483647; }
void p5220(void) { double t = 2147483647; take_d(t); }
void p5221(void) { take_d(2147483647); }
double p5222(void) { return 2147483647; }
void p5223(void) { g_d += 2147483647; }
int p5224(double t) { return t == 2147483647; }
void p5225(void) { g_d = 2147483648; }
void p5226(void) { double t = 2147483648; take_d(t); }
void p5227(void) { take_d(2147483648); }
double p5228(void) { return 2147483648; }
void p5229(void) { g_d += 2147483648; }
int p5230(double t) { return t == 2147483648; }
void p5231(void) { g_d = 4294967295u; }
void p5232(void) { double t = 4294967295u; take_d(t); }
void p5233(void) { take_d(4294967295u); }
double p5234(void) { return 4294967295u; }
void p5235(void) { g_d += 4294967295u; }
int p5236(double t) { return t == 4294967295u; }
void p5237(void) { g_d = 0xffffffffu; }
void p5238(void) { double t = 0xffffffffu; take_d(t); }
void p5239(void) { take_d(0xffffffffu); }
double p5240(void) { return 0xffffffffu; }
void p5241(void) { g_d += 0xffffffffu; }
int p5242(double t) { return t == 0xffffffffu; }
void p5243(void) { g_d = -2147483648; }
void p5244(void) { double t = -2147483648; take_d(t); }
void p5245(void) { take_d(-2147483648); }
double p5246(void) { return -2147483648; }
void p5247(void) { g_d += -2147483648; }
int p5248(double t) { return t == -2147483648; }
void p5249(void) { g_d = 0x100000000; }
void p5250(void) { double t = 0x100000000; take_d(t); }
void p5251(void) { take_d(0x100000000); }
double p5252(void) { return 0x100000000; }
void p5253(void) { g_d += 0x100000000; }
int p5254(double t) { return t == 0x100000000; }
void p5255(void) { g_d = 1e10; }
void p5256(void) { double t = 1e10; take_d(t); }
void p5257(void) { take_d(1e10); }
double p5258(void) { return 1e10; }
void p5259(void) { g_d += 1e10; }
int p5260(double t) { return t == 1e10; }
void p5261(void) { g_d = 1.5; }
void p5262(void) { double t = 1.5; take_d(t); }
void p5263(void) { take_d(1.5); }
double p5264(void) { return 1.5; }
void p5265(void) { g_d += 1.5; }
int p5266(double t) { return t == 1.5; }
void p5267(void) { g_d = 0.5f; }
void p5268(void) { double t = 0.5f; take_d(t); }
void p5269(void) { take_d(0.5f); }
double p5270(void) { return 0.5f; }
void p5271(void) { g_d += 0.5f; }
int p5272(double t) { return t == 0.5f; }
void p5273(void) { g_d = 16777217; }
void p5274(void) { double t = 16777217; take_d(t); }
void p5275(void) { take_d(16777217); }
double p5276(void) { return 16777217; }
void p5277(void) { g_d += 16777217; }
int p5278(double t) { return t == 16777217; }
void p5279(void) { g_d = 1.0; }
void p5280(void) { double t = 1.0; take_d(t); }
void p5281(void) { take_d(1.0); }
double p5282(void) { return 1.0; }
void p5283(void) { g_d += 1.0; }
int p5284(double t) { return t == 1.0; }
void p5285(void) { g_d = -0.0; }
void p5286(void) { double t = -0.0; take_d(t); }
void p5287(void) { take_d(-0.0); }
double p5288(void) { return -0.0; }
void p5289(void) { g_d += -0.0; }
int p5290(double t) { return t == -0.0; }
void p5291(void) { g_d = 'a'; }
void p5292(void) { double t = 'a'; take_d(t); }
void p5293(void) { take_d('a'); }
double p5294(void) { return 'a'; }
void p5295(void) { g_d += 'a'; }
int p5296(double t) { return t == 'a'; }
void p5297(void) { g_d = (2 + 3); }
void p5298(void) { double t = (2 + 3); take_d(t); }
void p5299(void) { take_d((2 + 3)); }
double p5300(void) { return (2 + 3); }
void p5301(void) { g_d += (2 + 3); }
int p5302(double t) { return t == (2 + 3); }
void p5303(void) { g_d = (1 << 31); }
void p5304(void) { double t = (1 << 31); take_d(t); }
void p5305(void) { take_d((1 << 31)); }
double p5306(void) { return (1 << 31); }
void p5307(void) { g_d += (1 << 31); }
int p5308(double t) { return t == (1 << 31); }
void p5309(void) { g_d = (255 + 1); }
void p5310(void) { double t = (255 + 1); take_d(t); }
void p5311(void) { take_d((255 + 1)); }
double p5312(void) { return (255 + 1); }
void p5313(void) { g_d += (255 + 1); }
int p5314(double t) { return t == (255 + 1); }
void p5315(void) { g_d = E2; }
void p5316(void) { double t = E2; take_d(t); }
void p5317(void) { take_d(E2); }
double p5318(void) { return E2; }
void p5319(void) { g_d += E2; }
int p5320(double t) { return t == E2; }
void p5321(void) { g_d = G1; }
void p5322(void) { double t = G1; take_d(t); }
void p5323(void) { take_d(G1); }
double p5324(void) { return G1; }
void p5325(void) { g_d += G1; }
int p5326(double t) { return t == G1; }
void p5327(int x) { switch (x) { case 0: break; } }
void p5328(unsigned char x) { switch (x) { case 0: break; } }
void p5329(int x) { switch (x) { case 1: break; } }
void p5330(unsigned char x) { switch (x) { case 1: break; } }
void p5331(int x) { switch (x) { case -1: break; } }
void p5332(unsigned char x) { switch (x) { case -1: break; } }
void p5333(int x) { switch (x) { case 255: break; } }
void p5334(unsigned char x) { switch (x) { case 255: break; } }
void p5335(int x) { switch (x) { case 256: break; } }
void p5336(unsigned char x) { switch (x) { case 256: break; } }
void p5337(int x) { switch (x) { case -129: break; } }
void p5338(unsigned char x) { switch (x) { case -129: break; } }
void p5339(int x) { switch (x) { case 65535: break; } }
void p5340(unsigned char x) { switch (x) { case 65535: break; } }
void p5341(int x) { switch (x) { case 65536: break; } }
void p5342(unsigned char x) { switch (x) { case 65536: break; } }
void p5343(int x) { switch (x) { case 0x7fffffff: break; } }
void p5344(unsigned char x) { switch (x) { case 0x7fffffff: break; } }
void p5345(int x) { switch (x) { case 2147483647: break; } }
void p5346(unsigned char x) { switch (x) { case 2147483647: break; } }
void p5347(int x) { switch (x) { case 2147483648: break; } }
void p5348(unsigned char x) { switch (x) { case 2147483648: break; } }
void p5349(int x) { switch (x) { case 4294967295u: break; } }
void p5350(unsigned char x) { switch (x) { case 4294967295u: break; } }
void p5351(int x) { switch (x) { case 0xffffffffu: break; } }
void p5352(unsigned char x) { switch (x) { case 0xffffffffu: break; } }
void p5353(int x) { switch (x) { case -2147483648: break; } }
void p5354(unsigned char x) { switch (x) { case -2147483648: break; } }
void p5355(int x) { switch (x) { case 0x100000000: break; } }
void p5356(unsigned char x) { switch (x) { case 0x100000000: break; } }
void p5357(int x) { switch (x) { case 16777217: break; } }
void p5358(unsigned char x) { switch (x) { case 16777217: break; } }
void p5359(int x) { switch (x) { case 'a': break; } }
void p5360(unsigned char x) { switch (x) { case 'a': break; } }
void p5361(int x) { switch (x) { case (2 + 3): break; } }
void p5362(unsigned char x) { switch (x) { case (2 + 3): break; } }
void p5363(int x) { switch (x) { case (1 << 31): break; } }
void p5364(unsigned char x) { switch (x) { case (1 << 31): break; } }
void p5365(int x) { switch (x) { case (255 + 1): break; } }
void p5366(unsigned char x) { switch (x) { case (255 + 1): break; } }
void p5367(int x) { switch (x) { case E2: break; } }
void p5368(unsigned char x) { switch (x) { case E2: break; } }
void p5369(int x) { switch (x) { case G1: break; } }
void p5370(unsigned char x) { switch (x) { case G1: break; } }
