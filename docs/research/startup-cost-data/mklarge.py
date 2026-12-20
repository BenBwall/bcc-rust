"""mklarge.py OUT TAG=BIN ...: large inputs, THP on and off."""
import json, sys
import os
SCRATCH = os.environ["SCRATCH"]
I = SCRATCH + "/inputs"
O = SCRATCH + "/out"
modes = {"syntax": ["-fsyntax-only"], "llvm": ["-c", "-o", O + "/L.o"], "native": ["-c", "--backend=native", "-o", O + "/L.o"]}
cfgs = []
for a in sys.argv[2:]:
    tag, b = a.split("=", 1)
    for i in ["sqlite3", "funcs50k", "onefunc100k", "array1m", "nest16"]:
        for m, f in modes.items():
            for t in (True, False):
                cfgs.append({"label": f"{tag} {m} {i}{'' if t else ' nothp'}", "argv": [b, "-w", *f, f"{I}/{i}.c"], "thp": t})
json.dump(cfgs, open(sys.argv[1], "w"))
