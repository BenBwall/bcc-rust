#!/bin/bash
# Byte identity of two compilers on one source: standard output, standard
# error and exit status. usage: identity.sh BEFORE AFTER FILE MODE IDENTITY
#   MODE ir|asm|optasm|syntax|pre|args (args: the flags in FILE's .args);
#   IDENTITY gcc|clang|none. Prints "SAME ..." or "DIFF ...", and keeps the
#   outputs of a difference in $SCRATCH/identity. Runs from FILE's directory.
BEFORE=$1 AFTER=$2 F=$3 MODE=$4 ID=$5
D=${SCRATCH:?set SCRATCH to a scratch directory}/identity
mkdir -p "$D"
case $MODE in
  ir) A="--emit=ir";; asm) A="--emit=asm --backend=native";; optasm) A="--emit=asm --backend=native --opt=bcc";;
  syntax) A="-fsyntax-only";; pre) A="-E";; args) A="$(cat "${F%.c}.args" 2>/dev/null)";;
esac
[ "$ID" = none ] && IDA="" || IDA="--compiler-identity=$ID"
K=$(echo "$F $MODE $ID" | md5sum | cut -c1-12)
for side in before after; do
  [ $side = before ] && B=$BEFORE || B=$AFTER
  (cd "$(dirname "$F")" && timeout 120 "$B" $IDA $A "$(basename "$F")" > "$D/$K.$side.out" 2> "$D/$K.$side.err"; echo $? > "$D/$K.$side.st")
done
if cmp -s "$D/$K.before.out" "$D/$K.after.out" && cmp -s "$D/$K.before.err" "$D/$K.after.err" && cmp -s "$D/$K.before.st" "$D/$K.after.st"; then
  echo "SAME $F $MODE $ID"
else
  echo "DIFF $F $MODE $ID $K"
fi
