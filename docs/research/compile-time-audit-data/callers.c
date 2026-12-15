// Exact caller histogram of one function: breakpoint at ADDR, record return address on each hit.
// usage: callers ADDR_HEX OUT prog args...   (ADDR absolute under no-ASLR)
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
int main(int argc,char**argv){
  unsigned long addr=strtoul(argv[1],0,16); FILE*out=fopen(argv[2],"w");
  pid_t child=fork();
  if(!child){personality(ADDR_NO_RANDOMIZE);ptrace(PTRACE_TRACEME,0,0,0);raise(SIGSTOP);execvp(argv[3],argv+3);_exit(127);}
  int st; waitpid(child,&st,0);
  ptrace(PTRACE_SETOPTIONS,child,0,PTRACE_O_TRACECLONE|PTRACE_O_EXITKILL|PTRACE_O_TRACEEXEC);
  ptrace(PTRACE_CONT,child,0,0); waitpid(child,&st,0); // exec
  long orig=ptrace(PTRACE_PEEKTEXT,child,addr,0);
  long bp=(orig&~0xffL)|0xcc;
  ptrace(PTRACE_POKETEXT,child,addr,bp);
  ptrace(PTRACE_CONT,child,0,0);
  int live=1; long hits=0; pid_t stepping=0;
  while(live>0){
    pid_t p=waitpid(-1,&st,__WALL); if(p<0){if(errno==EINTR)continue;break;}
    if(WIFEXITED(st)||WIFSIGNALED(st)){live--;continue;}
    int sig=WSTOPSIG(st), ev=st>>16;
    if(ev==PTRACE_EVENT_CLONE){live++;ptrace(PTRACE_CONT,p,0,0);continue;}
    if(ev){ptrace(PTRACE_CONT,p,0,0);continue;}
    if(sig==SIGTRAP){
      struct user_regs_struct r; ptrace(PTRACE_GETREGS,p,0,&r);
      if(p==stepping){ ptrace(PTRACE_POKETEXT,p,addr,bp); stepping=0; ptrace(PTRACE_CONT,p,0,0); continue; }
      if(r.rip-1==addr){
        unsigned long ret=ptrace(PTRACE_PEEKDATA,p,r.rsp,0); fprintf(out,"%lx\n",ret); hits++;
        r.rip=addr; ptrace(PTRACE_SETREGS,p,0,&r); ptrace(PTRACE_POKETEXT,p,addr,orig); stepping=p;
        ptrace(PTRACE_SINGLESTEP,p,0,0); continue;
      }
      ptrace(PTRACE_CONT,p,0,0); continue;
    }
    if(sig==SIGSTOP){ptrace(PTRACE_CONT,p,0,0);continue;}
    ptrace(PTRACE_CONT,p,0,sig);
  }
  fclose(out); fprintf(stderr,"hits %ld\n",hits); return 0;
}
