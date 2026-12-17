#!/bin/bash
# Peak resident set and processor time of one compilation.
# usage: SCRATCH=dir measure.sh KIND BIN MODE NAME
#   KIND bcc|clang|gcc; MODE syntax|ir|llvm|native|opt|interp; NAME a line of
#   $SCRATCH/inputs.list ("name|path|flags"). Prints: NAME KIND MODE maxrss_KiB
#   user_s sys_s status. Each run is capped at 3 GiB in its own systemd scope;
#   /usr/bin/time's %M is the compiler's own peak, since the scope execs it.
KIND=$1 BIN=$2 MODE=$3 NAME=$4
D=${SCRATCH:?set SCRATCH to a scratch directory holding inputs.list}
LINE=$(grep "^$NAME|" "$D/inputs.list"); IN=$(echo "$LINE" | cut -d'|' -f2); FLAGS=$(echo "$LINE" | cut -d'|' -f3)
mkdir -p "$D/out"; OUT=$D/out/$NAME.$KIND.$MODE
case $KIND-$MODE in
  bcc-syntax) ARGS="-fsyntax-only";;
  bcc-ir) ARGS="--emit=ir";;
  bcc-llvm) ARGS="-c -o $OUT.o";;
  bcc-native) ARGS="-c --backend=native -o $OUT.o";;
  bcc-opt) ARGS="-c --backend=native --opt=bcc -o $OUT.o";;
  bcc-interp) ARGS="--interpret";;
  clang-syntax|gcc-syntax) ARGS="-fsyntax-only";;
  clang-ir) ARGS="-S -emit-llvm -O0 -o $OUT.ll";;
  clang-llvm|gcc-llvm) ARGS="-c -O0 -o $OUT.o";;
  clang-opt|gcc-opt) ARGS="-c -O2 -o $OUT.o";;
esac
eval "set -- $FLAGS"
/usr/bin/time -o "$OUT.time" -f "%M %U %S %x" systemd-run --user --scope -q -p MemoryMax=3G -p MemorySwapMax=0 \
  timeout 900 $BIN "$@" -w $ARGS "$IN" > "$OUT.stdout" 2> "$OUT.stderr"
echo "$NAME $KIND $MODE $(tail -1 "$OUT.time")"
