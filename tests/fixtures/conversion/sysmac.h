#pragma GCC system_header
#define SYS_ID(x) (x)
#define SYS_MASK(x) ((x) & 0xff)
#define SYS_LOW(x) ((unsigned char)(x))
#define SYS_NOT(x) (~(x))
#define SYS_SHR(x) ((x) >> 4)
#define SYS_BIG 0x1ffff
#define SYS_SMALL 100
#define SYS_NEG (-5)
#define SYS_FLT 1.5
#define SYS_MASKV 0xffu
#define SYS_WIDE 300
#define SYS_ASSIGN(a, b) ((a) = (b))
#define SYS_PLUS(a, b) ((a) + (b))
#define SYS_CALL_ID(x) sys_id_fn(x)
static inline long sys_id_fn(long x) { return x; }
