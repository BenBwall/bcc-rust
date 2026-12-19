/* bcc's bundled C library for wasm32-wasip1: <stdio.h>. */
#ifndef _BCC_WASI_STDIO_H
#define _BCC_WASI_STDIO_H
#include <stddef.h>
#include <stdarg.h>

typedef struct __bcc_file FILE;
typedef long long fpos_t;

extern FILE *const stdin;
extern FILE *const stdout;
extern FILE *const stderr;
#define stdin stdin
#define stdout stdout
#define stderr stderr

#define EOF (-1)
#define BUFSIZ 1024
#define FILENAME_MAX 4096
#define FOPEN_MAX 8
#define L_tmpnam 20
#define TMP_MAX 238328
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define _IOFBF 0
#define _IOLBF 1
#define _IONBF 2

int printf(const char *__restrict format, ...);
int fprintf(FILE *__restrict stream, const char *__restrict format, ...);
int sprintf(char *__restrict s, const char *__restrict format, ...);
int snprintf(char *__restrict s, size_t n, const char *__restrict format, ...);
int vprintf(const char *__restrict format, va_list ap);
int vfprintf(FILE *__restrict stream, const char *__restrict format, va_list ap);
int vsprintf(char *__restrict s, const char *__restrict format, va_list ap);
int vsnprintf(char *__restrict s, size_t n, const char *__restrict format, va_list ap);
/* C23's %i reads a 0b prefix. As glibc's headers do, C23 and _GNU_SOURCE
   call the C23 functions by their own names. */
#if defined _GNU_SOURCE || defined _ISOC2X_SOURCE || defined _ISOC23_SOURCE || \
    defined _ISOC2Y_SOURCE || (defined __STDC_VERSION__ && __STDC_VERSION__ > 201710L)
int sscanf(const char *__restrict s, const char *__restrict format, ...) __asm__("__isoc23_sscanf");
int vsscanf(const char *__restrict s, const char *__restrict format, va_list ap) __asm__("__isoc23_vsscanf");
int scanf(const char *__restrict format, ...) __asm__("__isoc23_scanf");
int fscanf(FILE *__restrict stream, const char *__restrict format, ...) __asm__("__isoc23_fscanf");
#else
int sscanf(const char *__restrict s, const char *__restrict format, ...);
int vsscanf(const char *__restrict s, const char *__restrict format, va_list ap);
int scanf(const char *__restrict format, ...);
int fscanf(FILE *__restrict stream, const char *__restrict format, ...);
#endif

int fputc(int c, FILE *stream);
int putc(int c, FILE *stream);
int putchar(int c);
int fputs(const char *__restrict s, FILE *__restrict stream);
int puts(const char *s);
int fgetc(FILE *stream);
int getc(FILE *stream);
int getchar(void);
int ungetc(int c, FILE *stream);
char *fgets(char *__restrict s, int n, FILE *__restrict stream);
size_t fread(void *__restrict ptr, size_t size, size_t nmemb, FILE *__restrict stream);
size_t fwrite(const void *__restrict ptr, size_t size, size_t nmemb, FILE *__restrict stream);
int fflush(FILE *stream);
int setvbuf(FILE *__restrict stream, char *__restrict buf, int mode, size_t size);
void setbuf(FILE *__restrict stream, char *__restrict buf);
int feof(FILE *stream);
int ferror(FILE *stream);
void clearerr(FILE *stream);
void perror(const char *s);
int fclose(FILE *stream);
FILE *fopen(const char *__restrict filename, const char *__restrict mode);
int remove(const char *filename);
int rename(const char *old, const char *new);

#endif
