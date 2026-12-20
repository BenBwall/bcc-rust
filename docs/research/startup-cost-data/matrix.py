"""matrix.py OUT TAG=BIN [TAG=BIN ...] [--thp=both|on] [--inputs=a,b] [--kinds=...]
BIN kinds by TAG prefix: bcc*, gccp* (bcc as gcc), clangp* (bcc as clang), clang (real), gcc (real)."""
import json, sys
import os
SCRATCH = os.environ["SCRATCH"]
I = SCRATCH + "/inputs"
O = SCRATCH + "/out"
args = [a for a in sys.argv[2:] if not a.startswith("--")]
opts = dict(a[2:].split("=", 1) for a in sys.argv[2:] if a.startswith("--"))
thps = [True, False] if opts.get("thp") == "both" else [True]
inputs = opts.get("inputs", "empty,main,tenline,header,probe").split(",")
want = opts.get("modes")
def modes(tag):
    if tag.startswith("bcc"):
        m = {"syntax": ["-fsyntax-only"], "E": ["-E", "-o", "/dev/null"],
             "llvm": ["-c", "-o", O + "/x.o"], "native": ["-c", "--backend=native", "-o", O + "/x.o"],
             "link": ["-o", O + "/a.out"]}
    elif tag.startswith(("gccp", "clangp", "clang", "gcc")):
        m = {"syntax": ["-fsyntax-only"], "E": ["-E", "-o", "/dev/null"],
             "c": ["-c", "-o", O + "/x.o"], "link": ["-o", O + "/a.out"]}
    return {k: v for k, v in m.items() if not want or k in want.split(",")}
cfgs = []
for a in args:
    tag, b = a.split("=", 1)
    cfgs.append({"label": f"{tag} --version", "argv": [b, "--version"], "thp": True})
    for m, flags in modes(tag).items():
        for i in inputs:
            if m == "link" and i not in ("main", "probe"):
                continue
            for t in thps:
                cfgs.append({"label": f"{tag} {m} {i}{'' if t else ' nothp'}", "argv": [b, *flags, f"{I}/{i}.c"], "thp": t})
json.dump(cfgs, open(sys.argv[1], "w"), indent=0)
