# Synthetic scale inputs of the memory audit.
# usage: python3 -I inputs.py OUTPUT_DIRECTORY
# Synthetic scale inputs for the memory audit.
import sys
out = sys.argv[1]
def w(name, text):
    open(f"{out}/{name}", "w").write(text)
w("funcs50k.c", "".join(f"int f{i}(int a, int b) {{ int c = a * {i} + b; if (c > {i}) return c - b; return a + c; }}\n" for i in range(50000)))
w("onefunc100k.c", "int g(int);\nint f(int a) {\n" + "".join(f"  a = g(a + {i}) ^ (a >> 3);\n" for i in range(100000)) + "  return a;\n}\n")
w("array1m.c", "int table[1000000] = {\n" + ",\n".join(", ".join(str((i*16+j) * 2654435761 % 1000003) for j in range(16)) for i in range(62500)) + "\n};\nint get(int i) { return table[i]; }\n")
for k in (14, 16, 18):
    n = 1 << k
    w(f"nest{k}.c", "int f(int a) { return " + "(a + " * n + "a" + ")" * n + "; }\n")
