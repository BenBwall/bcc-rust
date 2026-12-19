#!/bin/sh
# Driver options Clang 23 takes that bcc's Clang identity does not, found
# while building; no project of the campaign passes them. Run with BCC set
# to bcc-rust and CLANG to the pinned clang, in an empty directory.
printf 'int main(void) { return 0; }\n' > d.c
# Clang writes LLVM IR; bcc reads `-emit-llvm` as `-e mit-llvm`, an entry
# point for a link that `-S` never runs, and writes assembly.
"$CLANG" -S -emit-llvm d.c -o clang.ll && head -1 clang.ll
"$BCC" --clang-mode -S -emit-llvm d.c -o bcc.ll; head -1 bcc.ll
# Clang links a static position-independent executable; bcc's Clang
# identity reports the option unknown.
"$CLANG" -static-pie d.c -o clang-static-pie && file clang-static-pie
"$BCC" --clang-mode -static-pie d.c -o bcc-static-pie
