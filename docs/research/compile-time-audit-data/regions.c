// Resident pages of every large mapping (THP disabled for the child) (arena regions, region vectors,
// large blocks) at the moment it is unmapped or the process exits, with a
// stack scan at its creation for labeling.
// usage: regions OUT prog args...   (no ASLR; lines: B base, R id addr len,
// S id word..., U id rss_kb, all at exit as U too)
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
#include <sys/syscall.h>
#include <sys/prctl.h>

#define MAXR 4096
#define MINLEN (8UL << 20)
static unsigned long ra[MAXR], rl[MAXR]; static int rdead[MAXR], nr;
static unsigned long tlo, thi;
static FILE *out;

static long rss_kb(pid_t pid, unsigned long lo, unsigned long hi) {
  char path[64]; snprintf(path, sizeof path, "/proc/%d/smaps", pid);
  FILE *f = fopen(path, "r"); if (!f) return -1;
  char line[512]; long total = 0; int in = 0;
  while (fgets(line, sizeof line, f)) {
    unsigned long a, b;
    if (sscanf(line, "%lx-%lx ", &a, &b) == 2) {
      in = a >= lo && b <= hi; continue;
    }
    long kb; if (in && sscanf(line, "Rss: %ld kB", &kb) == 1) total += kb;
  }
  fclose(f); return total;
}

static void text_range(pid_t pid, const char *exe) {
  char path[64]; snprintf(path, sizeof path, "/proc/%d/maps", pid);
  FILE *f = fopen(path, "r"); char line[512]; int first = 1;
  while (fgets(line, sizeof line, f)) {
    unsigned long a, b; char perm[8];
    if (sscanf(line, "%lx-%lx %7s", &a, &b, perm) != 3) continue;
    if (!strstr(line, exe)) continue;
    if (first) { fprintf(out, "B %lx\n", a); first = 0; }
    if (perm[2] == 'x') { tlo = a; thi = b; }
  }
  fclose(f);
}

int main(int argc, char **argv) {
  out = fopen(argv[1], "w");
  const char *exe = strrchr(argv[2], '/'); exe = exe ? exe + 1 : argv[2];
  pid_t child = fork();
  if (!child) { prctl(PR_SET_THP_DISABLE, 1, 0, 0, 0); personality(ADDR_NO_RANDOMIZE); ptrace(PTRACE_TRACEME, 0, 0, 0); raise(SIGSTOP); execvp(argv[2], argv + 2); _exit(127); }
  int st; waitpid(child, &st, 0);
  ptrace(PTRACE_SETOPTIONS, child, 0, PTRACE_O_TRACECLONE | PTRACE_O_EXITKILL | PTRACE_O_TRACEEXEC | PTRACE_O_TRACESYSGOOD);
  ptrace(PTRACE_CONT, child, 0, 0); waitpid(child, &st, 0); // exec
  text_range(child, exe);
  ptrace(PTRACE_SYSCALL, child, 0, 0);
  int live = 1; static int insys[1 << 22]; static unsigned long pend[1 << 22];
  while (live > 0) {
    pid_t p = waitpid(-1, &st, __WALL); if (p < 0) { if (errno == EINTR) continue; break; }
    if (WIFEXITED(st) || WIFSIGNALED(st)) { live--; continue; }
    int sig = WSTOPSIG(st), ev = st >> 16;
    if (ev == PTRACE_EVENT_CLONE) { live++; ptrace(PTRACE_SYSCALL, p, 0, 0); continue; }
    if (ev) { ptrace(PTRACE_SYSCALL, p, 0, 0); continue; }
    if (sig == (SIGTRAP | 0x80)) {
      struct user_regs_struct r; ptrace(PTRACE_GETREGS, p, 0, &r);
      int entry = !insys[p]; insys[p] = entry;
      long nrsys = r.orig_rax;
      if (entry && nrsys == SYS_mmap && r.rsi >= MINLEN) {
        pend[p] = r.rsi;
        if (nr < MAXR) {
          fprintf(out, "S %d", nr);
          for (int i = 0; i < 4096; i++) {
            unsigned long w = ptrace(PTRACE_PEEKDATA, p, r.rsp + 8 * i, 0);
            if (w >= tlo && w < thi) fprintf(out, " %lx", w);
          }
          fprintf(out, "\n");
        }
      } else if (!entry && nrsys == SYS_mmap && pend[p]) {
        if (nr < MAXR && (long)r.rax > 0) { ra[nr] = r.rax; rl[nr] = pend[p]; fprintf(out, "R %d %lx %lx\n", nr, ra[nr], rl[nr]); nr++; }
        pend[p] = 0;
      } else if (entry && nrsys == SYS_munmap) {
        unsigned long a = r.rdi, l = (r.rsi + 4095) & ~4095UL;
        for (int i = 0; i < nr; i++) if (!rdead[i] && a >= ra[i] && a < ra[i] + rl[i]) {
          if (a == ra[i] && l >= rl[i]) { fprintf(out, "U %d %ld\n", i, rss_kb(p, ra[i], ra[i] + rl[i])); rdead[i] = 1; }
          else if (a == ra[i]) { ra[i] += l; rl[i] -= l; }
          else if (a + l >= ra[i] + rl[i]) { rl[i] = a - ra[i]; }
          else fprintf(out, "P %d %lx %lx\n", i, a, l);
        }
      } else if (entry && (nrsys == SYS_exit_group)) {
        for (int i = 0; i < nr; i++) if (!rdead[i]) { fprintf(out, "U %d %ld\n", i, rss_kb(p, ra[i], ra[i] + rl[i])); rdead[i] = 1; }
        long total = rss_kb(p, 0, ~0UL); fprintf(out, "T %ld\n", total);
      }
      ptrace(PTRACE_SYSCALL, p, 0, 0); continue;
    }
    if (sig == SIGSTOP) { ptrace(PTRACE_SYSCALL, p, 0, 0); continue; }
    ptrace(PTRACE_SYSCALL, p, 0, sig);
  }
  fclose(out); return 0;
}
