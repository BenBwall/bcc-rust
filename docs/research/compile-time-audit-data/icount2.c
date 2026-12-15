// Exact instruction count, plus inclusive counts of listed functions (outermost activation).
// usage: icount2 ADDR1,ADDR2,... prog args...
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
#define MAXF 32
unsigned long fa[MAXF]; int nf=0; unsigned long long incl[MAXF], calls[MAXF]; int active[MAXF]; unsigned long retaddr[MAXF], retsp[MAXF];
int main(int argc,char**argv){
  char*s=strdup(argv[1]); for(char*t=strtok(s,",");t;t=strtok(0,",")) fa[nf++]=strtoul(t,0,16);
  pid_t child=fork();
  if(!child){personality(ADDR_NO_RANDOMIZE);ptrace(PTRACE_TRACEME,0,0,0);raise(SIGSTOP);execvp(argv[2],argv+2);_exit(127);}
  int st; waitpid(child,&st,0);
  ptrace(PTRACE_SETOPTIONS,child,0,PTRACE_O_TRACECLONE|PTRACE_O_EXITKILL|PTRACE_O_TRACEEXEC);
  ptrace(PTRACE_CONT,child,0,0); waitpid(child,&st,0);
  unsigned long long n=0; int live=1;
  ptrace(PTRACE_SINGLESTEP,child,0,0);
  while(live>0){
    pid_t p=waitpid(-1,&st,__WALL); if(p<0){if(errno==EINTR)continue;break;}
    if(WIFEXITED(st)||WIFSIGNALED(st)){live--;continue;}
    int sig=WSTOPSIG(st), ev=st>>16;
    if(ev==PTRACE_EVENT_CLONE){live++;ptrace(PTRACE_SINGLESTEP,p,0,0);continue;}
    if(sig==SIGTRAP&&ev==0){ n++;
      struct user_regs_struct r; ptrace(PTRACE_GETREGS,p,0,&r);
      for(int i=0;i<nf;i++){
        if(active[i]){ incl[i]++; if(r.rip==retaddr[i]&&r.rsp>retsp[i]) active[i]=0; }
        else if(r.rip==fa[i]){ active[i]=1; calls[i]++; retaddr[i]=ptrace(PTRACE_PEEKDATA,p,r.rsp,0); retsp[i]=r.rsp; }
      }
      ptrace(PTRACE_SINGLESTEP,p,0,0); continue;}
    if(sig==SIGSTOP||ev){ptrace(PTRACE_SINGLESTEP,p,0,0);continue;}
    ptrace(PTRACE_SINGLESTEP,p,0,sig);
  }
  fprintf(stderr,"total %llu\n",n); for(int i=0;i<nf;i++) fprintf(stderr,"%lx calls %llu incl %llu\n",fa[i],calls[i],incl[i]);
  return 0;
}
