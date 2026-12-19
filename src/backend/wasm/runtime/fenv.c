/* <fenv.h> for wasm32-wasip1, whose floating point rounds to nearest and
   keeps no status flags: no exception is ever raised or set, and the one
   rounding direction is FE_TONEAREST, as musl implements the functions for
   such a target (fenv.c of its "no FPU" architectures, which wasi-libc
   uses). fesetround fails for any other value, which C99 allows (7.6.3.2p3:
   "returns zero if and only if the requested rounding direction was
   established").
   C99: 7.6.2-7.6.4, pp. 188-192; PDF pp. 200-204. */
#include <fenv.h>

int feclearexcept(int excepts) {
    (void)excepts;
    return 0;
}

int fegetexceptflag(fexcept_t *flagp, int excepts) {
    *flagp = (fexcept_t)fetestexcept(excepts);
    return 0;
}

int feraiseexcept(int excepts) {
    (void)excepts;
    return 0;
}

int fesetexceptflag(const fexcept_t *flagp, int excepts) {
    (void)flagp;
    (void)excepts;
    return 0;
}

int fetestexcept(int excepts) {
    (void)excepts;
    return 0;
}

int fegetround(void) {
    return FE_TONEAREST;
}

int fesetround(int round) {
    return round == FE_TONEAREST ? 0 : -1;
}

int fegetenv(fenv_t *envp) {
    envp->__cw = 0;
    return 0;
}

int feholdexcept(fenv_t *envp) {
    return fegetenv(envp);
}

int fesetenv(const fenv_t *envp) {
    (void)envp;
    return 0;
}

int feupdateenv(const fenv_t *envp) {
    return fesetenv(envp);
}
