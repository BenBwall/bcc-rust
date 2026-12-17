/* L1 (real-world builds, 2026-12-17): BearSSL 0.6's src/rand/sysrng.c.
 * Clang 23 and GCC 13 compile this; bcc reports `_rdrand32_step` as an
 * implicitly declared function, since its <x86intrin.h> declares no
 * RDRAND or RDSEED intrinsics and it has no __builtin_ia32_rdrand*_step.
 *
 *   bcc-rust --clang-mode -c rdrand.c -o rdrand.o
 */
#include <x86intrin.h>

__attribute__((target("rdrnd"))) int seed(unsigned *x)
{
    for (int i = 0; i < 10; i++)
        if (_rdrand32_step(x))
            return 1;
    return 0;
}
