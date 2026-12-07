/* `signal`, `raise` and `abort` as glibc runs them on x86-64 GNU/Linux,
   chosen by MODE. 0: dispositions and their previous values, a handler
   called by `raise`, an instance raised inside its own handler (blocked
   until the handler returns, then delivered), `SIG_IGN`, signals whose
   default action ignores them, invalid signals (`SIG_ERR`, a failing
   `raise`, `EINVAL`), and a handler left by `longjmp`, whose signal stays
   blocked since `setjmp` saves no mask. 1: `abort` calls a `SIGABRT`
   handler and ends the program when it returns. 2: `raise (SIGTERM)` at its
   default disposition ends the program. 3: so does `raise (SIGABRT)`.
   4: a handler that calls `exit` runs the exit handlers. 5: `abort` ends
   the program though `SIGABRT` is ignored. The interpreter must write what
   the program built against glibc writes and end with the status a shell
   reports for it (128 plus the signal that killed it).
   Declarations are written out so that no system header is needed. */
typedef struct _IO_FILE FILE;
extern FILE *stdout;
int printf(const char *, ...);
int fflush(FILE *);
int atexit(void (*)(void));
void exit(int);
void abort(void);
int *__errno_location(void);
typedef void (*handler)(int);
handler signal(int, handler);
int raise(int);
typedef struct { long words[32]; } jump_buffer[1];
int _setjmp(jump_buffer);
void longjmp(jump_buffer, int);

#define SIG_DFL ((handler)0)
#define SIG_IGN ((handler)1)
#define SIG_ERR ((handler)-1)
enum { SIGINT = 2, SIGABRT = 6, SIGKILL = 9, SIGUSR1 = 10, SIGUSR2 = 12, SIGTERM = 15,
       SIGCHLD = 17, SIGSTOP = 19, SIGURG = 23, SIGWINCH = 28 };

static int seen, depth;
static jump_buffer environment;

static void counting(int signal) {
  seen += signal;
  printf("handler %d depth %d\n", signal, depth);
  if (depth++ == 0) {
    printf("raise inside: %d\n", raise(signal));
    printf("still inside\n");
  }
}
static void jumping(int signal) { longjmp(environment, signal); }
static void on_abort(int signal) {
  printf("abort handler %d\n", signal);
  fflush(stdout);
}
static void exiting(int signal) {
  printf("exiting handler %d\n", signal);
  exit(5);
}
static void at_end(void) { printf("exit handler\n"); }
static const char *name(handler function) {
  return function == SIG_DFL   ? "SIG_DFL"
         : function == SIG_IGN ? "SIG_IGN"
         : function == SIG_ERR ? "SIG_ERR"
         : function == counting ? "counting"
         : function == jumping  ? "jumping"
                                : "other";
}

static void dispositions(void) {
  int result;
  printf("first: %s\n", name(signal(SIGUSR1, counting)));
  result = raise(SIGUSR1);
  printf("raise: %d seen %d\n", result, seen);
  printf("second: %s\n", name(signal(SIGUSR1, SIG_IGN)));
  result = raise(SIGUSR1);
  printf("ignored: %d seen %d\n", result, seen);
  printf("third: %s\n", name(signal(SIGUSR1, SIG_DFL)));
  printf("fourth: %s\n", name(signal(SIGUSR1, SIG_DFL)));
  *__errno_location() = 0;
  printf("kill: %s errno %d\n", name(signal(SIGKILL, counting)), *__errno_location());
  *__errno_location() = 0;
  printf("stop: %s errno %d\n", name(signal(SIGSTOP, SIG_IGN)), *__errno_location());
  *__errno_location() = 0;
  printf("zero: %s errno %d\n", name(signal(0, counting)), *__errno_location());
  printf("high: %s negative: %s\n", name(signal(65, counting)), name(signal(-1, counting)));
  printf("reserved: %s %s\n", name(signal(32, counting)), name(signal(33, counting)));
  printf("real time: %s\n", name(signal(34, counting)));
  printf("default ignores: %d %d %d\n", raise(SIGCHLD), raise(SIGURG), raise(SIGWINCH));
  *__errno_location() = 0;
  result = raise(1000);
  printf("invalid raise: %d errno %d\n", result != 0, *__errno_location());
  signal(SIGUSR2, jumping);
  switch (_setjmp(environment)) {
  case 0:
    raise(SIGUSR2);
    printf("not reached\n");
    break;
  default:
    printf("jumped out\n");
  }
  /* The handler never returned, so its signal is still blocked. */
  signal(SIGUSR2, counting);
  depth = 1;
  result = raise(SIGUSR2);
  printf("blocked: %d seen %d\n", result, seen);
  signal(SIGINT, counting);
  result = raise(SIGINT);
  printf("another: %d seen %d\n", result, seen);
}

int main(void) {
  switch (MODE) {
  case 0:
    dispositions();
    break;
  case 1:
    signal(SIGABRT, on_abort);
    abort();
  case 2:
    printf("before SIGTERM\n");
    fflush(stdout);
    raise(SIGTERM);
    printf("not reached\n");
    break;
  case 3:
    fflush(stdout);
    raise(SIGABRT);
    printf("not reached\n");
    break;
  case 4:
    atexit(at_end);
    signal(SIGTERM, exiting);
    raise(SIGTERM);
    printf("not reached\n");
    break;
  case 5:
    signal(SIGABRT, SIG_IGN);
    printf("before abort\n");
    fflush(stdout);
    abort();
  }
  return 0;
}
