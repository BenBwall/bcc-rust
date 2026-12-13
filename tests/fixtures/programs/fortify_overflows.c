/* Deliberate overflows of glibc's fortified calls, each in a child process:
   prints whether glibc's checks stopped it ("abort") or the copy ran
   ("ran"), case by case. Built with -D_FORTIFY_SOURCE=2 or =3. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#include <unistd.h>
#include <sys/wait.h>

struct rec { char name[8]; int tag; char tail[8]; };

static volatile size_t big = 9, small = 8;

/* Custom allocators whose alloc_size is what the checks read; each hands
   out more, so a copy the checks let through would not corrupt the heap. */
__attribute__ ((noinline, alloc_size (1))) static void *
grab (size_t n)
{
  return malloc (n + 32);
}

__attribute__ ((noinline, alloc_size (1, 2))) static void *
grab_array (size_t count, size_t size)
{
  return calloc (count * size + 32, 1);
}
static const char *volatile long_text = "123456789";

static void
attempt (int which)
{
  char buf[8];
  struct rec r;
  char *p;
  switch (which)
    {
    case 0: memcpy (buf, long_text, big); break;             /* array, mode 0 */
    case 1: strcpy (r.name, long_text); break;               /* member, mode 1 */
    case 2: p = r.name; strcpy (p, long_text); break;        /* member via a variable */
    case 3: p = malloc (8); memcpy (p, long_text, big); break; /* allocation */
    case 4: p = malloc (small); memset (p, 0, big); break;   /* runtime size */
    case 5: snprintf (buf, big + 1, "%s", long_text); break; /* size argument */
    case 6: p = &r.name[4]; memcpy (p, long_text, 5); break; /* offset into a member */
    case 7: p = (big & 1) ? buf : r.tail; memcpy (p, long_text, big); break; /* either */
    case 8: p = grab (8); memcpy (p, long_text, big); break; /* alloc_size, one past */
    case 9: p = grab (small); memcpy (p, long_text, big); break; /* runtime alloc_size */
    case 10: p = grab_array (small, 1); strcpy (p, long_text); break; /* product */
    }
  __asm__ volatile ("" : : "r" (buf), "r" (&r) : "memory");
}

int
main (void)
{
  for (int which = 0; which < 11; which++)
    {
      fflush (stdout);
      pid_t child = fork ();
      if (child == 0)
        {
          /* Keep glibc's message off the output. */
          freopen ("/dev/null", "w", stderr);
          attempt (which);
          _exit (0);
        }
      int status;
      waitpid (child, &status, 0);
      printf ("%d %s\n", which,
              WIFSIGNALED (status) && WTERMSIG (status) == SIGABRT ? "abort" : "ran");
    }
  return 0;
}
