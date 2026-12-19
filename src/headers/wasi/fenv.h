/* bcc's bundled C library for wasm32-wasip1: <fenv.h>. WebAssembly
   rounds to nearest and has no floating-point status flags, so, as in
   wasi-libc (musl's header for a target without them), FE_TONEAREST is
   the only rounding direction macro, FE_ALL_EXCEPT is 0 and no exception
   macro is defined, which C allows (C99 7.6p5-p8). */
#ifndef _BCC_WASI_FENV_H
#define _BCC_WASI_FENV_H
#define FE_ALL_EXCEPT 0
#define FE_TONEAREST 0
typedef unsigned long fexcept_t;
typedef struct {
    unsigned long __cw;
} fenv_t;
#define FE_DFL_ENV ((const fenv_t *)-1)
int feclearexcept(int excepts);
int fegetexceptflag(fexcept_t *flagp, int excepts);
int feraiseexcept(int excepts);
int fesetexceptflag(const fexcept_t *flagp, int excepts);
int fetestexcept(int excepts);
int fegetround(void);
int fesetround(int round);
int fegetenv(fenv_t *envp);
int feholdexcept(fenv_t *envp);
int fesetenv(const fenv_t *envp);
int feupdateenv(const fenv_t *envp);
#endif
