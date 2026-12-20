"""advised.py STRACE: regions advised MADV_HUGEPAGE and the bytes committed
(mprotect RW) inside advised ranges after their advice, i.e. the 2 MiB pages
the kernel would try to fault in."""
import re, sys
adv = []; huge = 0
for line in open(sys.argv[1]):
    m = re.search(r"madvise\((0x[0-9a-f]+), (\d+), MADV_HUGEPAGE\) = 0", line)
    if m:
        a = int(m.group(1), 16); adv.append((a, a + int(m.group(2)))); continue
    m = re.search(r"munmap\((0x[0-9a-f]+), (\d+)\) = 0", line)
    if m:
        a = int(m.group(1), 16); e = a + int(m.group(2))
        adv = [(s, t) for s, t in adv if not (s >= a and t <= e)]; continue
    m = re.search(r"mprotect\((0x[0-9a-f]+), (\d+), PROT_READ\|PROT_WRITE\) = 0", line)
    if m:
        a = int(m.group(1), 16); e = a + int(m.group(2))
        for s, t in adv:
            lo, hi = max(a, s), min(e, t)
            if lo < hi: huge += hi - lo
total = sum(1 for l in open(sys.argv[1]) if "MADV_HUGEPAGE) = 0" in l)
print(total, huge // (2 << 20))
