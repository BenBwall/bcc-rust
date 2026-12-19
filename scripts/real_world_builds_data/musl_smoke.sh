#!/bin/sh
# Link musl_smoke.c statically against the musl just built (the current
# directory, the source tree) with CC, and run it.
set -eu
$CC -std=c99 -O2 -static -nostdinc -nostdlib -isystem include -isystem obj/include \
    -isystem arch/x86_64 -isystem arch/generic -D_GNU_SOURCE \
    -o "$TMPDIR/musl_smoke" lib/crt1.o lib/crti.o "$(dirname "$0")/musl_smoke.c" \
    lib/libc.a lib/crtn.o
"$TMPDIR/musl_smoke"
