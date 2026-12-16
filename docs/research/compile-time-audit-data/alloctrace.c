// Bytes each arena's bump pointer advanced, by allocating stack: breakpoint
// on Inner::set_used(self, used), delta = used - previous used of that
// arena (negative deltas, from resets and rollbacks, reset the baseline).
// The stack key is the first K text addresses found scanning up from rsp.
// usage: alloctrace SET_USED_HEX OUT prog args...  (absolute, no ASLR)
// OUT: "B base", then "inner bytes calls w1..wK" per key.
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <signal.h>
#include <errno.h>
#include <sys/ptrace.h>
#include <sys/wait.h>
#include <sys/personality.h>
#include <sys/user.h>
#include <sys/uio.h>

#define K 10
#define HBITS 20
#define HSIZE (1UL << HBITS)
struct ent { unsigned long inner, w[K], bytes, calls; int used; };
static struct ent tab[HSIZE];
static unsigned long arena_inner[256], arena_used[256]; static int narena;
static unsigned long tlo, thi;

static void text_range(pid_t pid, const char *exe, FILE *out) {
  char path[64]; snprintf(path, sizeof path, "/proc/%d/maps", pid);
  FILE *f = fopen(path, "r"); char line[512]; int first = 1;
  while (fgets(line, sizeof line, f)) {
    unsigned long a, b; char perm[8];
    if (sscanf(line, "%lx-%lx %7s", &a, &b, perm) != 3 || !strstr(line, exe)) continue;
    if (first) { fprintf(out, "B %lx\n", a); first = 0; }
    if (perm[2] == 'x') { tlo = a; thi = b; }
  }
  fclose(f);
}

static void record(unsigned long inner, unsigned long *w, unsigned long bytes) {
  unsigned long h = inner * 31;
  for (int i = 0; i < K; i++) h = h * 1000003 ^ w[i];
  h = (h * 0x9E3779B97F4A7C15UL) >> (64 - HBITS);
  while (tab[h].used && (tab[h].inner != inner || memcmp(tab[h].w, w, sizeof tab[h].w))) h = (h + 1) & (HSIZE - 1);
  if (!tab[h].used) { tab[h].used = 1; tab[h].inner = inner; memcpy(tab[h].w, w, sizeof tab[h].w); }
  tab[h].bytes += bytes; tab[h].calls++;
}

int main(int argc, char **argv) {
  unsigned long addr = strtoul(argv[1], 0, 16); FILE *out = fopen(argv[2], "w");
  const char *exe = strrchr(argv[3], '/'); exe = exe ? exe + 1 : argv[3];
  pid_t child = fork();
  if (!child) { personality(ADDR_NO_RANDOMIZE); ptrace(PTRACE_TRACEME, 0, 0, 0); raise(SIGSTOP); execvp(argv[3], argv + 3); _exit(127); }
  int st; waitpid(child, &st, 0);
  ptrace(PTRACE_SETOPTIONS, child, 0, PTRACE_O_TRACECLONE | PTRACE_O_EXITKILL | PTRACE_O_TRACEEXEC);
  ptrace(PTRACE_CONT, child, 0, 0); waitpid(child, &st, 0); // exec
  text_range(child, exe, out);
  long orig = ptrace(PTRACE_PEEKTEXT, child, addr, 0);
  long bp = (orig & ~0xffL) | 0xcc;
  ptrace(PTRACE_POKETEXT, child, addr, bp);
  ptrace(PTRACE_CONT, child, 0, 0);
  int live = 1; pid_t stepping = 0;
  while (live > 0) {
    pid_t p = waitpid(-1, &st, __WALL); if (p < 0) { if (errno == EINTR) continue; break; }
    if (WIFEXITED(st) || WIFSIGNALED(st)) { live--; continue; }
    int sig = WSTOPSIG(st), ev = st >> 16;
    if (ev == PTRACE_EVENT_CLONE) { live++; ptrace(PTRACE_CONT, p, 0, 0); continue; }
    if (ev) { ptrace(PTRACE_CONT, p, 0, 0); continue; }
    if (sig == SIGTRAP) {
      struct user_regs_struct r; ptrace(PTRACE_GETREGS, p, 0, &r);
      if (p == stepping) { ptrace(PTRACE_POKETEXT, p, addr, bp); stepping = 0; ptrace(PTRACE_CONT, p, 0, 0); continue; }
      if (r.rip - 1 == addr) {
        unsigned long inner = r.rdi, used = r.rsi; int a;
        for (a = 0; a < narena && arena_inner[a] != inner; a++);
        if (a == narena && narena < 256) { arena_inner[narena] = inner; arena_used[narena++] = 0; }
        long delta = (long)(used - arena_used[a]); arena_used[a] = used;
        if (delta > 0) {
          unsigned long w[K] = {0}; int n = 0;
          static unsigned long stack[1024];
          struct iovec local = {stack, sizeof stack}, remote = {(void *)r.rsp, sizeof stack};
          long got = process_vm_readv(p, &local, 1, &remote, 1, 0);
          for (long i = 0; i < got / 8 && n < K; i++) {
            unsigned long v = stack[i];
            if (v >= tlo && v < thi) w[n++] = v;
          }
          record(inner, w, delta);
        }
        r.rip = addr; ptrace(PTRACE_SETREGS, p, 0, &r); ptrace(PTRACE_POKETEXT, p, addr, orig); stepping = p;
        ptrace(PTRACE_SINGLESTEP, p, 0, 0); continue;
      }
      ptrace(PTRACE_CONT, p, 0, 0); continue;
    }
    if (sig == SIGSTOP) { ptrace(PTRACE_CONT, p, 0, 0); continue; }
    ptrace(PTRACE_CONT, p, 0, sig);
  }
  for (unsigned long i = 0; i < HSIZE; i++) if (tab[i].used) {
    fprintf(out, "%lx %lu %lu", tab[i].inner, tab[i].bytes, tab[i].calls);
    for (int k = 0; k < K; k++) fprintf(out, " %lx", tab[i].w[k]);
    fprintf(out, "\n");
  }
  fclose(out); return 0;
}
