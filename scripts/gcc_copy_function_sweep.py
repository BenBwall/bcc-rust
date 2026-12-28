#!/usr/bin/env python3
"""Sweep GCC's `copy` from functions over parameter and result types of real headers.

The functions take or return types from the installed headers (packed,
aligned, `may_alias` vectors, a transparent union, deprecated and
noreturn-handler typedefs), and are aliased through glibc's weak and strong
alias macros and the kernel's `__copy` alias. For each unit, GCC 14 must
accept it (else it is skipped); bcc's GCC identity must accept it with no
refusal, and its object must equal its object for the same unit with the copy
macro emptied: GCC's `copy` reads no parameter or result type, and the
functions carry no attribute of their own. The exception is a function
returning a `noreturn` handler pointer typedef, which bcc must refuse
(`EXPECTED_REFUSALS`); it exits 1 on any other outcome. GCC's assembly
with and without the copy is compared too. A manual gate (it needs a GCC 14
driver and the host's headers), not part of CI:

    python3 scripts/gcc_copy_function_sweep.py --bcc target/.../bcc-rust --gcc gcc-14
"""
import argparse
import random
import re
import subprocess
import tempfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor

B = G = None
ENV = {"LC_ALL": "C", "PATH": "/usr/bin:/bin", "NO_COLOR": "1"}
HEADER = '''#define _GNU_SOURCE
#include <stdio.h>
#include <stddef.h>
#include <signal.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <linux/types.h>
#include <linux/bpf.h>
#include <linux/if_ether.h>
#include <mtd/ubi-user.h>
#include <emmintrin.h>
#include <mmintrin.h>
#define __attribute_copy__(arg) COPYON(__attribute__ ((__copy__ (arg))))
#define COPYON(x) x
#define weak_alias(name, aliasname) extern __typeof (name) aliasname __attribute__ ((weak, alias (#name))) __attribute_copy__ (name);
#define strong_alias(name, aliasname) extern __typeof (name) aliasname __attribute__ ((alias (#name))) __attribute_copy__ (name);
#define __copy(symbol) COPYON(__attribute__((__copy__(symbol))))
typedef void (*nr_handler)(int) __attribute__((__noreturn__));
typedef int dep_int __attribute__((__deprecated__));
typedef int alias_int __attribute__((__may_alias__));
struct __attribute__((__aligned__(64))) cacheline { int v; };
'''
# (type, whether it can be returned and passed by value)
TYPES = [
    ('struct epoll_event *', 1), ('struct epoll_event', 1), ('union bpf_attr *', 1), ('struct ethhdr *', 1),
    ('struct ethhdr', 1), ('__aligned_u64', 1), ('struct ubi_mkvol_req *', 1), ('struct ubi_attach_req *', 1),
    ('__m128i', 1), ('__m128i *', 1), ('__m128d', 1), ('__m64', 1), ('__m128', 1), ('__SOCKADDR_ARG', 0),
    ('__CONST_SOCKADDR_ARG', 0), ('nr_handler', 1), ('nr_handler *', 1), ('dep_int', 1), ('alias_int *', 1),
    ('struct cacheline *', 1), ('struct cacheline', 1), ('struct cacheline **', 1), ('sighandler_t', 1),
    ('FILE *', 1), ('struct sockaddr_in6 *', 1), ('size_t', 1),
]
SHAPES = ['param', 'param2', 'return']
# A function returning a `noreturn` handler pointer typedef: GCC's copy
# makes the destination not return (the typedef's declaration attribute,
# shown by a caller), which bcc refuses naming `copy`.
EXPECTED_REFUSALS = {('nr_handler', 'return'), ('nr_handler *', 'return')}
MACROS = ['weak', 'strong', 'kernel']


def unit(ty, shape, macro):
    if shape == 'param':
        signature = f'long NAME({ty} a)'
        body = '{ (void)&a; return 0; }'
    elif shape == 'param2':
        signature = f'long NAME(int x, {ty} a, ...)'
        body = '{ (void)&a; return x; }'
    else:
        signature = f'{ty} NAME(void)'
        body = '{ static ' + ty + ' r; return r; }'
    text = HEADER + f'/* {shape} {macro}: {ty} */\n{signature.replace("NAME", "__impl")} {body}\n'
    if macro == 'weak':
        text += 'weak_alias (__impl, impl)\n'
    elif macro == 'strong':
        text += 'strong_alias (__impl, impl)\n'
    else:
        text += f'{signature.replace("NAME", "sys_x")} __copy(__impl) __attribute__((alias("__impl")));\n'
    return text


def compile(command, text, out):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / 'u.c'
        p.write_text(text)
        o = Path(d) / 'u.o'
        r = subprocess.run(command + [str(p), '-o', str(o) if out == 'obj' else '-'], capture_output=True,
                           text=out != 'obj', env=ENV, timeout=120)
        data = o.read_bytes() if out == 'obj' and r.returncode == 0 else r.stdout
    return r.returncode, data, r.stderr if isinstance(r.stderr, str) else r.stderr.decode(errors='replace')


def plain(text):
    return text.replace('#define COPYON(x) x', '#define COPYON(x)')


def check(job):
    ty, shape, macro = job
    text = unit(ty, shape, macro)
    gopt = [G, '-std=gnu17', '-O2', '-w', '-S']
    g = compile(gopt, text, 'asm')
    if g[0] != 0:
        return job, 'gcc-rejects', ''
    gp = compile(gopt, plain(text), 'asm')
    gsame = re.sub(r'\.file.*|\.ident.*', '', g[1]) == re.sub(r'\.file.*|\.ident.*', '', gp[1])
    bopt = [B, '--compiler-identity=gcc', '-std=gnu17', '-O2', '-w', '-c']
    h = compile(bopt, text, 'obj')
    if h[0] != 0:
        return job, 'REFUSED' if 'not yet supported' in h[2] else 'HEAD-ERROR', h[2][-300:]
    hp = compile(bopt, plain(text), 'obj')
    if hp[0] != 0:
        return job, 'plain-error', hp[2][-200:]
    return job, ('same' if h[1] == hp[1] else 'OBJECT-DIFFERS') + ('' if gsame else '/gcc-copy-changes'), ''


def main():
    global B, G
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bcc", required=True, help="the bcc-rust binary")
    parser.add_argument("--gcc", required=True, help="a GCC 14 driver for x86-64 Linux")
    parser.add_argument("--count", type=int, default=300, help="units to run (all 228 by default)")
    parser.add_argument("--seed", type=int, default=7)
    args = parser.parse_args()
    B, G = args.bcc, args.gcc
    jobs = [(t, s, m) for t, value in TYPES for s in SHAPES for m in MACROS if value or s != 'return']
    random.Random(args.seed).shuffle(jobs)
    jobs = jobs[:args.count]
    with ThreadPoolExecutor(6) as ex:
        results = list(ex.map(check, jobs))
    from collections import Counter
    print(len(results), 'units;', Counter(v for _, v, _ in results))
    failed = False
    for job, verdict, detail in results:
        expected = 'REFUSED' if (job[0], job[1]) in EXPECTED_REFUSALS else 'same'
        if verdict not in (expected, 'gcc-rejects'):
            failed = True
            print(verdict, job, detail.replace('\n', ' | ')[:300])
    return 1 if failed else 0


if __name__ == '__main__':
    raise SystemExit(main())
