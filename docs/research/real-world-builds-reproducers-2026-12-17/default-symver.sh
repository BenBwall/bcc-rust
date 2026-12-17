#!/bin/sh
# L2 (real-world builds, 2026-12-17): jansson 2.14 links its shared library
# with GNU ld's --default-symver whenever __GLIBC__ is declared. The pinned
# Clang links it with the system's GNU ld; bcc links with LLD, which does
# not know the option. Since F6, -fuse-ld=bfd links it with GNU ld.
#
#   sh default-symver.sh BCC CLANG
set -u
bcc=$1 clang=$2
dir=$(mktemp -d)
printf 'int json_f(void) { return 1; }\n' > "$dir/lib.c"
"$clang" -fPIC -shared -Wl,--default-symver "$dir/lib.c" -o "$dir/clang.so" && echo "clang: ok"
"$clang" -fuse-ld=lld -fPIC -shared -Wl,--default-symver "$dir/lib.c" -o "$dir/clang-lld.so" || echo "clang -fuse-ld=lld: fails as bcc does"
"$bcc" --clang-mode -fPIC -shared -Wl,--default-symver "$dir/lib.c" -o "$dir/bcc.so" || echo "bcc --clang-mode: fails, as LLD does"
"$bcc" --clang-mode -fPIC -shared -fuse-ld=bfd -Wl,--default-symver "$dir/lib.c" -o "$dir/bcc-bfd.so" && echo "bcc --clang-mode -fuse-ld=bfd: ok"
