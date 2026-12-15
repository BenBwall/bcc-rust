// Exact user-space instruction counter by ptrace single-stepping every thread.
// usage: icount [-p SAMPLE_EVERY OUTFILE] prog args...
// With -p, writes the RIP of every SAMPLE_EVERY-th instruction (per process total) as hex lines.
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
#include <elf.h>
int main(int argc,char**argv){
  long every=0; FILE*out=NULL; int a=1;
  if(argc>3&&!strcmp(argv[1],"-p")){every=atol(argv[2]);out=fopen(argv[3],"w");a=4;}
  pid_t child=fork();
  if(!child){personality(ADDR_NO_RANDOMIZE);ptrace(PTRACE_TRACEME,0,0,0);raise(SIGSTOP);execvp(argv[a],argv+a);_exit(127);}
  int st; waitpid(child,&st,0);
  ptrace(PTRACE_SETOPTIONS,child,0,PTRACE_O_TRACECLONE|PTRACE_O_EXITKILL|PTRACE_O_TRACEEXEC);
  ptrace(PTRACE_CONT,child,0,0); // run to exec without stepping
  waitpid(child,&st,0); // exec stop
  unsigned long long n=0; int exitcode=0; int live=1;
  ptrace(PTRACE_SINGLESTEP,child,0,0);
  while(live>0){
    pid_t p=waitpid(-1,&st,__WALL);
    if(p<0){if(errno==EINTR)continue;break;}
    if(WIFEXITED(st)||WIFSIGNALED(st)){ if(p==child) exitcode=WIFEXITED(st)?WEXITSTATUS(st):128+WTERMSIG(st); live--; continue;}
    if(WIFSTOPPED(st)){
      int sig=WSTOPSIG(st); int ev=st>>16;
      if(ev==PTRACE_EVENT_CLONE){ live++; ptrace(PTRACE_SINGLESTEP,p,0,0); continue;}
      if(sig==SIGTRAP && ev==0){ n++;
        if(every && n%every==0){struct user_regs_struct r; ptrace(PTRACE_GETREGS,p,0,&r); fprintf(out,"%llx\n",r.rip);}
        ptrace(PTRACE_SINGLESTEP,p,0,0); continue;}
      if(sig==SIGSTOP && ev==0){ ptrace(PTRACE_SINGLESTEP,p,0,0); continue;} // new thread initial stop
      if(ev){ptrace(PTRACE_SINGLESTEP,p,0,0);continue;}
      ptrace(PTRACE_SINGLESTEP,p,0,sig);
    }
  }
  if(out)fclose(out);
  fprintf(stderr,"icount %llu exit %d\n",n,exitcode);
  return 0;
}
