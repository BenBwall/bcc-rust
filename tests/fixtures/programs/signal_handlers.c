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
   the program though `SIGABRT` is ignored. 6: the signal mask: a signal
   raised while blocked stays pending whatever its disposition, a handler's
   return restores the whole mask of its entry, `__sigsetjmp (env, 1)` and
   the function `setjmp` save the mask and `longjmp` restores it, several
   signals unblocked at once run highest first, a real-time signal queues
   every instance, `abort` delivers a pending `SIGABRT` before it ends the
   program, and `raise` accepts 0 and refuses glibc's internal signals.
   7: a handler that sets `SIG_DFL` and raises its own, blocked signal goes
   on until its return unblocks it. 8: Linux's order: `siglongjmp` restores
   the mask before it jumps, so a handler it unblocks still sees the
   frames the jump discards; raising `SIGCONT` discards a pending stop
   signal and a stop signal a pending `SIGCONT`; of several signals
   unblocked at once, those a fault raises synchronously are taken first.
   The interpreter must write what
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
/* The function, which saves the signal mask; <setjmp.h> defines `setjmp`
   as `_setjmp`, which does not. */
int setjmp(jump_buffer);
int __sigsetjmp(jump_buffer, int);
void longjmp(jump_buffer, int);
void siglongjmp(jump_buffer, int);

#define SIG_DFL ((handler)0)
#define SIG_IGN ((handler)1)
#define SIG_ERR ((handler)-1)
enum { SIGHUP = 1, SIGINT = 2, SIGQUIT = 3, SIGILL = 4, SIGTRAP = 5, SIGABRT = 6, SIGKILL = 9,
       SIGFPE = 8, SIGUSR1 = 10, SIGSEGV = 11, SIGUSR2 = 12, SIGPIPE = 13, SIGALRM = 14, SIGTERM = 15, SIGSTKFLT = 16,
       SIGCHLD = 17, SIGCONT = 18, SIGSTOP = 19, SIGTSTP = 20, SIGURG = 23, SIGWINCH = 28, SIGRTMIN = 34 };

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
  /* The call's result first: the order of a call's arguments is
     unspecified, and `signal` sets `errno`. */
  handler previous;
  *__errno_location() = 0;
  previous = signal(SIGKILL, counting);
  printf("kill: %s errno %d\n", name(previous), *__errno_location());
  *__errno_location() = 0;
  previous = signal(SIGSTOP, SIG_IGN);
  printf("stop: %s errno %d\n", name(previous), *__errno_location());
  *__errno_location() = 0;
  previous = signal(0, counting);
  printf("zero: %s errno %d\n", name(previous), *__errno_location());
  *__errno_location() = 0;
  previous = signal(SIGUSR1, SIG_ERR);
  printf("error handler: %s errno %d\n", name(previous), *__errno_location());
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

static jump_buffer inner, saved;
static int entered;

static void adding(int signal) { seen += signal; }
static void jumping_in(int signal) { longjmp(inner, signal); }
static void restoring(int signal) { siglongjmp(saved, signal); }
/* Raises the inner handler's signal, which jumps back here. */
static void parent(int signal) {
  if (_setjmp(inner) == 0)
    raise(SIGINT);
  entered = 1;
}
static void ordered(int signal) {
  printf("enter %d\n", signal);
  if (signal == SIGALRM)
    printf("raise in %d: %d\n", signal, raise(SIGUSR2));
  printf("leave %d\n", signal);
}
static void queueing(int signal) {
  printf("queued %d: %d\n", signal, ++entered);
  if (entered == 1) {
    raise(signal);
    raise(signal);
    raise(SIGRTMIN + 1);
    raise(SIGRTMIN + 1);
    raise(SIGUSR1);
    raise(SIGUSR1);
  }
}
static void twice(int signal) {
  if (++entered == 1)
    raise(signal);
  else
    longjmp(environment, 1);
}
static void defaulting(int number) {
  signal(number, SIG_DFL);
  printf("blocked raise: %d\n", raise(number));
  fflush(stdout);
}

static void masks(void) {
  int result, number;
  /* A handler left by `_setjmp`'s `longjmp` leaves its signal blocked:
     raised at `SIG_DFL`, it stays pending instead of ending the program. */
  signal(SIGUSR1, jumping);
  if (_setjmp(environment) == 0)
    raise(SIGUSR1);
  signal(SIGUSR1, SIG_DFL);
  result = raise(SIGUSR1);
  printf("still blocked: %d\n", result);
  /* Blocked, it stays pending while ignored too; `SIG_IGN` set afterwards
     discards it. */
  signal(SIGUSR1, SIG_IGN);
  /* A handler's return restores the mask of its entry, which unblocks the
     signal of a handler that jumped back into it. */
  signal(SIGINT, jumping_in);
  signal(SIGHUP, parent);
  raise(SIGHUP);
  signal(SIGINT, adding);
  raise(SIGINT);
  printf("restored: entered %d seen %d\n", entered, seen);
  /* A saved mask comes back with the jump; without one the signal stays
     blocked. */
  seen = 0;
  for (number = SIGQUIT; number <= SIGTRAP; number++) {
    int first;
    signal(number, number == SIGTRAP ? jumping : restoring);
    first = number == SIGQUIT   ? __sigsetjmp(saved, 1)
            : number == SIGILL  ? __sigsetjmp(saved, 0)
                                : setjmp(environment);
    if (first == 0)
      raise(number);
    signal(number, adding);
    raise(number);
    printf("after jump %d: seen %d\n", number, seen);
  }
  /* Several pending signals unblocked at once: the highest runs first,
     with the lower ones blocked, and one raised meanwhile waits for the
     handler below to return. */
  if (__sigsetjmp(saved, 1) == 0) {
    for (number = SIGUSR2; number <= SIGSTKFLT; number += 2) {
      signal(number, jumping);
      if (_setjmp(environment) == 0)
        raise(number);
      signal(number, ordered);
    }
    raise(SIGALRM);
    raise(SIGSTKFLT);
    raise(SIGUSR2);
    /* Pending while ignored, delivered to the handler set meanwhile. */
    signal(SIGPIPE, jumping);
    if (_setjmp(environment) == 0)
      raise(SIGPIPE);
    signal(SIGPIPE, SIG_IGN);
    raise(SIGPIPE);
    signal(SIGPIPE, SIG_IGN);
    raise(SIGPIPE);
    signal(SIGPIPE, ordered);
    printf("all pending\n");
    siglongjmp(saved, 1);
  }
  printf("all delivered\n");
  /* A real-time signal queues every instance raised while it is blocked,
     a standard signal one. */
  entered = 0;
  signal(SIGUSR1, queueing);
  signal(SIGRTMIN, queueing);
  signal(SIGRTMIN + 1, queueing);
  raise(SIGRTMIN);
  printf("queued: %d\n", entered);
  /* `raise (0)` only checks that the thread exists; glibc refuses its own
     two signals. */
  for (number = -1; number <= 65; number += number == 0 ? 32 : number == 33 ? 32 : 1) {
    *__errno_location() = 0;
    result = raise(number);
    printf("raise %d: %d errno %d\n", number, result, *__errno_location());
  }
  /* `abort` delivers the `SIGABRT` its handler raised before it ends the
     program, and that handler leaves. */
  entered = 0;
  signal(SIGABRT, twice);
  if (_setjmp(environment) == 0)
    abort();
  printf("escaped the second handler: %d\n", entered);
}

static volatile int *observed;

static void observing(int number) { printf("live %d\n", *observed); }
static void escaping(int number) {
  signal(number, observing);
  raise(number);
  siglongjmp(saved, 1);
}
static void interrupted(void) {
  volatile int local = 42;
  observed = &local;
  raise(SIGUSR1);
}
/* Leaves `number` blocked, with `ordered` as its handler. */
static void block(int number) {
  signal(number, jumping);
  if (_setjmp(environment) == 0)
    raise(number);
  signal(number, ordered);
}

static void linux_order(void) {
  int index;
  signal(SIGUSR1, escaping);
  if (__sigsetjmp(saved, 1) == 0)
    interrupted();
  printf("resumed\n");
  if (__sigsetjmp(saved, 1) == 0) {
    block(SIGTSTP);
    raise(SIGTSTP);
    raise(SIGCONT);
    siglongjmp(saved, 1);
  }
  printf("continued\n");
  if (__sigsetjmp(saved, 1) == 0) {
    block(SIGCONT);
    block(SIGTSTP);
    raise(SIGCONT);
    raise(SIGTSTP);
    siglongjmp(saved, 1);
  }
  printf("stopped\n");
  if (__sigsetjmp(saved, 1) == 0) {
    static const int numbers[] = {SIGHUP, SIGFPE, SIGUSR1, SIGSEGV};
    for (index = 0; index < 4; index++)
      block(numbers[index]);
    for (index = 0; index < 4; index++)
      raise(numbers[index]);
    siglongjmp(saved, 1);
  }
  printf("ordered\n");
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
  case 6:
    masks();
    break;
  case 7:
    signal(SIGUSR1, defaulting);
    raise(SIGUSR1);
    printf("not reached\n");
    break;
  case 8:
    linux_order();
    break;
  }
  return 0;
}
