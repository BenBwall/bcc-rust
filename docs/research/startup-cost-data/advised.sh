#!/bin/bash
# advised.sh BIN T ARGS...: "regions-advised huge-pages-committed" of one run.
B=$1 T=$2; shift 2
f=$(mktemp -p "${SCRATCH:?}/out" st.XXXX)
BCC_SWEEP_T=$T strace -f -e trace=madvise,mprotect,munmap -o "$f" "$B" "$@" >/dev/null 2>&1
python3 -I "$(dirname "$0")/advised.py" "$f" | tr ' ' /
