#!/bin/bash
# same.sh FILE: compare main and branch output for every mode and identity;
# prints "DIFF <file> <mode> <identity>" for each difference.
F=$1; S=${SCRATCH:?}
A=${BASE:?}; B=${NEW:?}
D=$(mktemp -d -p $S/cmp)
for id in clang gcc; do
  for mode in E ir llvm asm nasm obj nobj; do
    case $mode in
      E) args=(-E);; ir) args=(--emit=ir);; llvm) args=(--emit=llvm);;
      asm) args=(-S -o -);; nasm) args=(-S --backend=native -o -);;
      obj) args=(-c -o OUT);; nobj) args=(-c --backend=native -o OUT);;
    esac
    for side in a b; do
      bin=$A; [ $side = b ] && bin=$B
      a2=("${args[@]/OUT/$D/$side.o}")
      (cd $D && timeout 120 env -u TMPDIR $bin --compiler-identity=$id -w "${a2[@]}" "$F" > $D/$side.out 2> $D/$side.err; echo $? > $D/$side.st)
      sed -i "s#$D/$side.o#OUT#g" $D/$side.err
    done
    for x in out err st; do cmp -s $D/a.$x $D/b.$x || echo "DIFF $F $mode $id $x"; done
    if [ -f $D/a.o ] || [ -f $D/b.o ]; then cmp -s $D/a.o $D/b.o || echo "DIFF $F $mode $id obj"; fi
    rm -f $D/a.o $D/b.o
  done
done
rm -f $D/a.out $D/b.out $D/a.err $D/b.err $D/a.st $D/b.st; rmdir $D
echo "OK $F"
