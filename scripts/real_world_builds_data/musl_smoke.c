/* A program linked statically against the musl just built, by the same
   compiler: formatted output, allocation, conversions, sorting, regular
   expressions, threads, setjmp, wide characters and the math library.
   Its output is compared with the reference arm's. */
#include <ctype.h>
#include <locale.h>
#include <math.h>
#include <pthread.h>
#include <regex.h>
#include <setjmp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <wchar.h>

static int compare(const void *a, const void *b) {
    double x = *(const double *) a, y = *(const double *) b;
    return (x > y) - (x < y);
}

static long total;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

static void *work(void *arg) {
    long n = (long) (intptr_t) arg, sum = 0;
    for (long i = 1; i <= n; i++)
        sum += i * i % 1009;
    pthread_mutex_lock(&lock);
    total += sum;
    pthread_mutex_unlock(&lock);
    return 0;
}

static jmp_buf env;
static void jump(int depth) {
    if (depth == 0)
        longjmp(env, 42);
    jump(depth - 1);
}

int main(void) {
    char buffer[256];
    double values[64];
    unsigned seed = 12345;
    for (int i = 0; i < 64; i++) {
        seed = seed * 1103515245 + 12345;
        values[i] = (double) (seed >> 8) / 1000.0 - 5000.0;
    }
    qsort(values, 64, sizeof values[0], compare);
    printf("sorted %.3f %.3f %.3f\n", values[0], values[31], values[63]);
    printf("format [%8.3e] [%-10s] [%#x] [%+05d] [%lld] [%a]\n", 12345.6789, "left", 255, 42,
           -9007199254740993LL, 0.1);
    printf("strtod %.17g %.17g %g\n", strtod("3.14159265358979323846", 0), strtod("1e-310", 0),
           strtod("0x1.8p3", 0));
    printf("strtol %ld %lu %lld\n", strtol("-0x7fff", 0, 0), strtoul("777", 0, 8),
           strtoll("123456789012345", 0, 10));
    printf("math %.15g %.15g %.15g %.15g %.15g\n", sin(1.0), exp(2.5), log(10.0), pow(2.0, 0.5),
           atan2(1.0, -1.0));
    printf("math %.9g %.9g %.17g %.17g\n", sqrtf(2.0f), cbrtf(27.5f), fma(1e16, 3.0, 1.0),
           hypot(3e200, 4e200));
    char *heap = 0;
    size_t size = 0;
    for (int i = 0; i < 1000; i++) {
        size += 37;
        heap = realloc(heap, size);
        memset(heap + size - 37, 'a' + i % 26, 37);
    }
    unsigned long hash = 5381;
    for (size_t i = 0; i < size; i++)
        hash = hash * 33 + (unsigned char) heap[i];
    free(heap);
    printf("heap %zu %lu\n", size, hash);
    regex_t re;
    regmatch_t match[3];
    if (regcomp(&re, "([a-z]+)@([a-z]+)\\.org", REG_EXTENDED) == 0 &&
        regexec(&re, "mail me: someone@example.org now", 3, match, 0) == 0)
        printf("regex %d-%d %d-%d\n", (int) match[1].rm_so, (int) match[1].rm_eo,
               (int) match[2].rm_so, (int) match[2].rm_eo);
    regfree(&re);
    pthread_t threads[4];
    for (int i = 0; i < 4; i++)
        pthread_create(&threads[i], 0, work, (void *) (intptr_t) (10000 * (i + 1)));
    for (int i = 0; i < 4; i++)
        pthread_join(threads[i], 0);
    printf("threads %ld\n", total);
    int jumped = setjmp(env);
    if (jumped == 0)
        jump(10);
    printf("setjmp %d\n", jumped);
    wchar_t wide[32];
    size_t n = mbstowcs(wide, "plain ascii", 32);
    printf("wide %zu %d %d\n", n, (int) wcslen(wide), (int) towupper(L'q'));
    struct tm tm = {0};
    tm.tm_year = 124;
    tm.tm_mon = 1;
    tm.tm_mday = 29;
    time_t t = timegm(&tm);
    strftime(buffer, sizeof buffer, "%Y-%m-%d %j %a", gmtime(&t));
    printf("time %lld %s\n", (long long) t, buffer);
    snprintf(buffer, sizeof buffer, "%s|%5.2f|%c", "snprintf", 2.0 / 3.0, toupper('z'));
    printf("%s %d\n", buffer, (int) strlen(buffer));
    return 0;
}
