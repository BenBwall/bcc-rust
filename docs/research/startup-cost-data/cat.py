import bisect, collections, re, sys
base = int(sys.argv[4], 16) if len(sys.argv) > 4 and sys.argv[4] != "x" else 0x7ffff3800000
syms = []
for l in open(sys.argv[1]):
    a, _, n = l.rstrip("\n").split(" ", 2); syms.append((int(a, 16), n))
syms.sort(); addrs = [a for a, _ in syms]
cats = [
 ("static-pie relocation", r"_dl_relocate_static_pie|_dl_relocate|elf_dynamic_do_Rela"),
 ("LLVM static constructors", r"^llvm::|^\(anonymous namespace\)|^_GLOBAL__sub_I|^__cxx_global|^std::|^__cxa_atexit|^__new_exitfn|^operator new|^_ZN|^__cxa"),
 ("exit handlers", r"__run_exit_handlers|__call_tls_dtors|_IO_cleanup"),
 ("clap (argument parsing)", r"clap"),
 ("lexing/preprocessing", r"preprocessor_tokenizer|preprocessing|byte_scan|initial_processing|Lexer|Expander|macro"),
 ("parsing", r"translation_phases::parsing|Parser"),
 ("semantic analysis", r"semantic_analysis|builtins"),
 ("arenas/collections", r"util::memory|util::collections|bump::|ArenaString|ArenaVec|RegionVec|hashbrown|rustc_hash|string_cache"),
 ("libc memory/string", r"^__mem|^_int_malloc|^_int_free|^malloc|^free|^cfree|^__libc|^str|^mem"),
 ("Rust core/precondition checks", r"^core::|^<core::|^alloc::|^<alloc::|precondition_check|^<\*const|^<\*mut|^<\[|^<&|^<str|^<usize|^<u8|^<i"),
]
c = collections.Counter(); unc = collections.Counter(); total = 0
for l in open(sys.argv[2]):
    r = int(l, 16) - base
    i = bisect.bisect_right(addrs, r) - 1
    n = syms[i][1] if i >= 0 else "?"
    total += 1
    for cat, rx in cats:
        if re.search(rx, n): c[cat] += 1; break
    else: c["other"] += 1; unc[n] += 1
every = int(sys.argv[3])
print(f"total ~{total*every/1e6:.2f} M instructions")
for k, v in c.most_common(): print(f"{100*v/total:5.1f}% {v*every/1e6:6.2f} M  {k}")
if len(sys.argv) > 4:
    for n, v in unc.most_common(15): print("   other:", v*every, n[:120])
