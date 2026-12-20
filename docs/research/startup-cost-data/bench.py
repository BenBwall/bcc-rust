"""Interleaved start-up measurements: python3 -I bench.py ROUNDS CONFIG.json
CONFIG: list of {"label":..., "argv":[...], "thp":true|false, "cwd":...}.
Prints per label: median user+sys ms, user ms, sys ms, minflt, maxrss KiB,
and the spread (p25-p75) of user+sys."""
import ctypes, json, os, statistics, sys
libc = ctypes.CDLL(None, use_errno=True)
PR_SET_THP_DISABLE = 41
def run(cfg):
    pid = os.fork()
    if pid == 0:
        try:
            libc.prctl(PR_SET_THP_DISABLE, 0 if cfg.get("thp", True) else 1, 0, 0, 0)
            fd = os.open(os.devnull, os.O_RDWR)
            os.dup2(fd, 1); os.dup2(fd, 2)
            if cfg.get("cwd"): os.chdir(cfg["cwd"])
            for k, v in cfg.get("env", {}).items(): os.environ[k] = v
            os.execv(cfg["argv"][0], cfg["argv"])
        finally:
            os._exit(127)
    _, status, ru = os.wait4(pid, 0)
    return status, ru
rounds = int(sys.argv[1]); cfgs = json.load(open(sys.argv[2]))
res = {c["label"]: [] for c in cfgs}
bad = {}
for r in range(rounds):
    order = cfgs if r % 2 == 0 else list(reversed(cfgs))
    for c in order:
        st, ru = run(c)
        if st != 0: bad[c["label"]] = st
        res[c["label"]].append((ru.ru_utime*1e3, ru.ru_stime*1e3, ru.ru_minflt, ru.ru_maxrss))
print(f"{'label':40} {'cpu_ms':>7} {'p25':>6} {'p75':>6} {'user':>6} {'sys':>6} {'minflt':>7} {'rssKiB':>7}")
for c in cfgs:
    v = res[c["label"]]
    tot = sorted(u+s for u,s,_,_ in v)
    q = statistics.quantiles(tot, n=4) if len(tot) > 1 else [tot[0]]*3
    print(f"{c['label']:40} {statistics.median(tot):7.2f} {q[0]:6.2f} {q[2]:6.2f} "
          f"{statistics.median(u for u,_,_,_ in v):6.2f} {statistics.median(s for _,s,_,_ in v):6.2f} "
          f"{statistics.median(m for _,_,m,_ in v):7.0f} {statistics.median(x for _,_,_,x in v):7.0f}"
          + (f"  EXIT {bad[c['label']]}" if c['label'] in bad else ""))
