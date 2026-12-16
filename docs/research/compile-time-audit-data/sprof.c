// Exact per-instruction-address counts inside the first activation of one
// function: breakpoint at ENTRY, then single-step that thread until it
// returns. Other threads run freely.
// usage: sprof ENTRY_HEX OUT prog args...   (absolute address, no ASLR)
// OUT lines: "rip count"; stderr: total instructions.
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

#define HBITS 22
#define HSIZE (1UL << HBITS)
static unsigned long keys[HSIZE]; static unsigned long vals[HSIZE];
static unsigned long ikeys[HSIZE], ivals[HSIZE], imark[HSIZE];
static unsigned long gen;
static void ibump(unsigned long k) {
  unsigned long h = (k * 0x9E3779B97F4A7C15UL) >> (64 - HBITS);
  while (ikeys[h] && ikeys[h] != k) h = (h + 1) & (HSIZE - 1);
  ikeys[h] = k; if (imark[h] != gen) { imark[h] = gen; ivals[h]++; }
}
static unsigned long sentry[100000], ssp[100000]; static int depth;
static void bump(unsigned long k) {
  unsigned long h = (k * 0x9E3779B97F4A7C15UL) >> (64 - HBITS);
  while (keys[h] && keys[h] != k) h = (h + 1) & (HSIZE - 1);
  keys[h] = k; vals[h]++;
}

int main(int argc, char **argv) {
  unsigned long addr = strtoul(argv[1], 0, 16); FILE *out = fopen(argv[2], "w");
  pid_t child = fork();
  if (!child) { personality(ADDR_NO_RANDOMIZE); ptrace(PTRACE_TRACEME, 0, 0, 0); raise(SIGSTOP); execvp(argv[3], argv + 3); _exit(127); }
  int st; waitpid(child, &st, 0);
  ptrace(PTRACE_SETOPTIONS, child, 0, PTRACE_O_TRACECLONE | PTRACE_O_EXITKILL | PTRACE_O_TRACEEXEC);
  ptrace(PTRACE_CONT, child, 0, 0); waitpid(child, &st, 0); // exec
  long orig = ptrace(PTRACE_PEEKTEXT, child, addr, 0);
  ptrace(PTRACE_POKETEXT, child, addr, (orig & ~0xffL) | 0xcc);
  ptrace(PTRACE_CONT, child, 0, 0);
  unsigned long prev_sp = 0, prev_ip = 0;
  int live = 1; pid_t tracing = 0; unsigned long ret = 0, entry_sp = 0, total = 0; int done = 0;
  while (live > 0) {
    pid_t p = waitpid(-1, &st, __WALL); if (p < 0) { if (errno == EINTR) continue; break; }
    if (WIFEXITED(st) || WIFSIGNALED(st)) { live--; continue; }
    int sig = WSTOPSIG(st), ev = st >> 16;
    if (ev == PTRACE_EVENT_CLONE) { live++; ptrace(PTRACE_CONT, p, 0, 0); continue; }
    if (ev) { ptrace(PTRACE_CONT, p, 0, 0); continue; }
    if (sig == SIGTRAP) {
      struct user_regs_struct r; ptrace(PTRACE_GETREGS, p, 0, &r);
      if (p == tracing) {
        if (r.rip == ret && r.rsp > entry_sp) { tracing = 0; done = 1; ptrace(PTRACE_CONT, p, 0, 0); continue; }
        while (depth > 0 && r.rsp > ssp[depth - 1]) depth--;
        if (r.rsp == prev_sp - 8) {
          unsigned long top = ptrace(PTRACE_PEEKDATA, p, r.rsp, 0);
          if (top > prev_ip && top <= prev_ip + 16 && depth < 100000) { sentry[depth] = r.rip; ssp[depth++] = r.rsp; }
        }
        gen++; for (int d = 0; d < depth; d++) ibump(sentry[d]);
        prev_sp = r.rsp; prev_ip = r.rip;
        bump(r.rip); total++;
        ptrace(PTRACE_SINGLESTEP, p, 0, 0); continue;
      }
      if (!done && !tracing && r.rip - 1 == addr) {
        r.rip = addr; ptrace(PTRACE_SETREGS, p, 0, &r);
        ptrace(PTRACE_POKETEXT, p, addr, orig);
        ret = ptrace(PTRACE_PEEKDATA, p, r.rsp, 0); entry_sp = r.rsp;
        tracing = p; bump(r.rip); total++; prev_sp = r.rsp; prev_ip = r.rip; depth = 0;
        ptrace(PTRACE_SINGLESTEP, p, 0, 0); continue;
      }
      ptrace(PTRACE_CONT, p, 0, 0); continue;
    }
    if (sig == SIGSTOP) { ptrace(PTRACE_CONT, p, 0, 0); continue; }
    ptrace(PTRACE_CONT, p, 0, sig);
  }
  for (unsigned long i = 0; i < HSIZE; i++) if (keys[i]) fprintf(out, "%lx %lu\n", keys[i], vals[i]);
  char ipath[4096]; snprintf(ipath, sizeof ipath, "%s.incl", argv[2]); FILE *io = fopen(ipath, "w");
  for (unsigned long i = 0; i < HSIZE; i++) if (ikeys[i]) fprintf(io, "%lx %lu\n", ikeys[i], ivals[i]);
  fclose(io);
  fclose(out); fprintf(stderr, "total %lu\n", total); return 0;
}
