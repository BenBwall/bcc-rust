/* bcc's bundled C library for wasm32-wasip1: <setjmp.h>. WebAssembly
   without the exception-handling proposal cannot return to a frame twice,
   and bcc's WebAssembly back end does not emit that proposal, so including
   the header is an error, as wasi-libc's header makes it without
   __wasm_exception_handling__ (which Clang defines for
   `-mllvm -wasm-enable-sjlj` or `-mexception-handling`). A program that
   declares setjmp itself is refused by the back end instead. */
#ifndef _BCC_WASI_SETJMP_H
#define _BCC_WASI_SETJMP_H
#ifndef __wasm_exception_handling__
#error setjmp and longjmp need the WebAssembly exception-handling proposal, which the WebAssembly back end of bcc does not implement
#endif
typedef long long jmp_buf[8];
int setjmp(jmp_buf env) __attribute__((returns_twice));
_Noreturn void longjmp(jmp_buf env, int val);
#endif
