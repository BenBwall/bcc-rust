/* Switches for the jump-table tests: every scrutinee width, case sets that
   wrap or touch a type's limits, dense runs among scattered cases, shared
   and unreachable defaults, and edges that carry values. `switches_main.c`
   calls them; the two also compile as one unit. */

/* A plain dense run from zero. */
int dense(int x) {
    switch (x) {
    case 0: return 10;
    case 1: return 11;
    case 2: return 12;
    case 3: return 13;
    case 4: return 14;
    case 5: return 15;
    default: return -1;
    }
}

/* A signed run across zero: -3 to 3 wraps as unsigned bit patterns. */
int across_zero(signed char c) {
    switch (c) {
    case -3: return 30;
    case -2: return 20;
    case -1: return 10;
    case 0: return 0;
    case 1: return 11;
    case 2: return 12;
    case 3: return 13;
    }
    return 99;
}

/* Runs at both ends of an unsigned char, and both ends of a signed one. */
int byte_ends(unsigned char u) {
    switch (u) {
    case 0: case 1: case 2: case 3: return 1;
    case 252: return 2;
    case 253: return 3;
    case 254: return 4;
    case 255: return 5;
    case 127: case 128: case 129: case 130: return 6;
    }
    return 0;
}

int short_run(short s) {
    switch (s) {
    case -32768: return 1;
    case -32767: return 2;
    case -32766: return 3;
    case -32765: return 4;
    case 32764: return 5;
    case 32765: return 6;
    case 32766: return 7;
    case 32767: return 8;
    case 1000: return 9;
    }
    return 0;
}

/* The limits of int and of unsigned. */
int int_limits(int x) {
    switch (x) {
    case 2147483647: return 1;
    case 2147483646: return 2;
    case 2147483645: return 3;
    case 2147483644: return 4;
    case -2147483647 - 1: return 5;
    case -2147483647: return 6;
    case -2147483646: return 7;
    case -2147483645: return 8;
    }
    return 0;
}

int unsigned_limits(unsigned x) {
    switch (x) {
    case 4294967295u: return 1;
    case 4294967294u: return 2;
    case 4294967293u: return 3;
    case 4294967292u: return 4;
    case 4294967290u: return 5;
    case 0: return 6;
    case 2: return 7;
    }
    return 0;
}

/* 64-bit cases no 32-bit immediate holds, at both limits. */
int wide_cases(long long x) {
    switch (x) {
    case 0x7fffffffffffffffLL: return 1;
    case 0x7ffffffffffffffeLL: return 2;
    case 0x7ffffffffffffffdLL: return 3;
    case 0x7ffffffffffffffbLL: return 4;
    case -0x7fffffffffffffffLL - 1: return 5;
    case -0x7fffffffffffffffLL: return 6;
    case 0x123456789aLL: return 7;
    case 0x123456789bLL: return 8;
    case 0x123456789cLL: return 9;
    case 0x123456789eLL: return 10;
    case 5: return 11;
    }
    return 0;
}

int unsigned_wide(unsigned long long x) {
    switch (x) {
    case 0xffffffffffffffffULL: return 1;
    case 0xfffffffffffffffeULL: return 2;
    case 0xfffffffffffffffdULL: return 3;
    case 0xfffffffffffffffcULL: return 4;
    case 0: return 5;
    case 1: return 6;
    }
    return 0;
}

/* Two dense runs far apart and scattered single cases. */
int clusters(int x) {
    switch (x) {
    case 100: return 1;
    case 101: return 2;
    case 102: return 3;
    case 104: return 4;
    case 105: return 5;
    case -7: return 6;
    case 100000: return 7;
    case 100001: return 8;
    case 100002: return 9;
    case 100003: return 10;
    case 100010: return 11;
    case 5000: return 12;
    case 77777777: return 13;
    }
    return 0;
}

/* Cases sharing a block with each other and with the default, falling
   through, and carrying values into the join. */
int shared(int x, int y) {
    int result = y;
    switch (x) {
    case 1:
    case 3:
    case 5:
        result += 100;
    case 2:
        result += 10;
        break;
    case 4:
    case 9:
    default:
        result = -result;
        break;
    case 6:
        result *= 3;
        break;
    case 7:
        return result + 7000;
    case 8:
        break;
    }
    return result;
}

/* No default: everything else skips the statement. */
int no_default(unsigned char op, int acc) {
    switch (op) {
    case 10: acc += 1; break;
    case 11: acc -= 2; break;
    case 12: acc *= 3; break;
    case 13: acc ^= 4; break;
    case 14: acc |= 5; break;
    }
    return acc;
}

/* A default the program promises not to reach. */
int promised(int x) {
    switch (x & 7) {
    case 0: return 70;
    case 1: return 61;
    case 2: return 52;
    case 3: return 43;
    case 4: return 34;
    case 5: return 25;
    case 6: return 16;
    case 7: return 7;
    default: __builtin_unreachable();
    }
}

/* An interpreter loop: the table's edges carry the loop's state. */
long run(const unsigned char *code, int length) {
    long acc = 0, other = 1;
    for (int pc = 0; pc < length; pc++) {
        switch (code[pc]) {
        case 0: acc += other; break;
        case 1: acc -= other; break;
        case 2: other += 3; break;
        case 3: { long swap = acc; acc = other; other = swap; break; }
        case 4: acc *= 2; break;
        case 5: other = -other; break;
        case 6: if (acc > 1000) return acc; break;
        case 7: continue;
        default: acc ^= code[pc]; break;
        }
        other++;
    }
    return acc * 31 + other;
}

/* A switch on a 128-bit integer. */
int huge(__int128 x) {
    switch (x) {
    case ((__int128)1 << 100) + 0: return 1;
    case ((__int128)1 << 100) + 1: return 2;
    case ((__int128)1 << 100) + 2: return 3;
    case ((__int128)1 << 100) + 3: return 4;
    case ((__int128)1 << 100) + 5: return 5;
    case -1: return 6;
    case -2: return 7;
    case -3: return 8;
    case 0: return 9;
    case 1: return 10;
    case 77: return 11;
    }
    return 0;
}
