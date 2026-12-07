/* Calls every function of `switches.c` across and around its cases. */

int printf(const char *, ...);
int dense(int);
int across_zero(signed char);
int byte_ends(unsigned char);
int short_run(short);
int int_limits(int);
int unsigned_limits(unsigned);
int wide_cases(long long);
int unsigned_wide(unsigned long long);
int clusters(int);
int shared(int, int);
int no_default(unsigned char, int);
int promised(int);
long run(const unsigned char *, int);
int huge(__int128);

int main(void) {
    unsigned long sum = 0;
    for (int i = -4; i < 10; i++) printf("%d ", dense(i));
    printf("\n");
    for (int i = -128; i < 128; i++) {
        sum = sum * 3 + (unsigned long)across_zero((signed char)i) + (unsigned long)byte_ends((unsigned char)i)
              + (unsigned long)no_default((unsigned char)i, i);
    }
    printf("%lu\n", sum);
    sum = 0;
    for (int i = -32768; i < 32768; i++) sum += (unsigned long)short_run((short)i) * (unsigned long)(i & 15);
    printf("%lu\n", sum);
    int ints[] = {2147483647, 2147483646, 2147483645, 2147483644, 2147483643, -2147483647 - 1,
                  -2147483647, -2147483646, -2147483645, -2147483644, 0, 1, -1, 2, 5};
    for (unsigned i = 0; i < sizeof ints / sizeof ints[0]; i++)
        printf("%d%d ", int_limits(ints[i]), unsigned_limits((unsigned)ints[i]));
    printf("%d%d%d%d\n", unsigned_limits(4294967290u), unsigned_limits(4294967291u),
           unsigned_limits(4294967292u), unsigned_limits(4294967295u));
    long long wides[] = {0x7fffffffffffffffLL, 0x7ffffffffffffffeLL, 0x7ffffffffffffffdLL,
                         0x7ffffffffffffffcLL, 0x7ffffffffffffffbLL, 0x7ffffffffffffffaLL,
                         -0x7fffffffffffffffLL - 1, -0x7fffffffffffffffLL, -0x7ffffffffffffffeLL,
                         0x1234567899LL, 0x123456789aLL, 0x123456789bLL, 0x123456789cLL,
                         0x123456789dLL, 0x123456789eLL, 0x123456789fLL, 5, 0, 1, -1, -2, -3, -4, -5,
                         0x10000000aLL, 0x100000005LL, 0x23456789aLL};
    for (unsigned i = 0; i < sizeof wides / sizeof wides[0]; i++)
        printf("%d,%d ", wide_cases(wides[i]), unsigned_wide((unsigned long long)wides[i]));
    printf("\n");
    for (int i = -10; i < 100020; i++) sum += (unsigned long)(clusters(i) * (i % 7));
    printf("%lu %d %d\n", sum, clusters(77777777), clusters(100000 + (1 << 30)));
    for (int i = -2; i < 12; i++) printf("%d ", shared(i, i + 20));
    printf("\n");
    for (int i = -9; i < 9; i++) printf("%d ", promised(i));
    printf("\n");
    unsigned char code[64];
    for (int i = 0; i < 64; i++) code[i] = (unsigned char)((i * 7 + i / 5) % 11);
    printf("%ld %ld\n", run(code, 64), run(code + 9, 40));
    __int128 base = (__int128)1 << 100;
    for (int i = -2; i < 8; i++) printf("%d", huge(base + i));
    for (int i = -5; i < 4; i++) printf("%d", huge(i));
    printf("%d%d%d\n", huge(77), huge(((__int128)1 << 64) + 1), huge(base + ((__int128)1 << 64)));
    return 0;
}
