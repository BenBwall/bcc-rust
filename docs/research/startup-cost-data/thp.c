/* thp 0|1 cmd args...: set PR_SET_THP_DISABLE to !arg then exec. */
#include <sys/prctl.h>
#include <unistd.h>
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
    if (argc < 3) return 2;
    if (prctl(PR_SET_THP_DISABLE, argv[1][0] == '0', 0, 0, 0) != 0) { perror("prctl"); return 2; }
    execvp(argv[2], argv + 2); perror("exec"); return 127;
}
