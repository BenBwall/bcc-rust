Scripts of the start-up cost study (`../startup-cost-2026-12-20.md`).
Set `SCRATCH` to a scratch directory holding `inputs/` (the inputs the
study lists) and `out/`.

- `bench.py ROUNDS CONFIG.json`: runs every configuration once per round,
  alternating the order, each in a forked child with transparent huge pages
  allowed or refused (`PR_SET_THP_DISABLE`), and prints the median user plus
  system time from `wait4`, its quartiles, minor faults and peak resident set.
  Run it in its own `systemd-run --user --scope -p MemoryMax=2G
  -p MemorySwapMax=0`.
- `matrix.py OUT TAG=BIN ...` and `mklarge.py OUT TAG=BIN ...`: the
  small-input and large-input configurations (`TAG` beginning `bcc` for
  bcc's own command line, `gccp`/`clangp` for bcc run as `gcc`/`clang`,
  `clang`/`gcc` for the reference compilers).
- `advised.sh BIN T ARGS...` with `advised.py`: from `strace`, the regions a
  run advised as huge pages and the 2 MiB pages it committed inside them
  (`T` is ignored by builds without the measurement hook).
- `cat.py SYMBOLS SAMPLES EVERY [BASE]`: groups the instruction samples of
  `compile-time-audit-data/icount.c -p` by kind of code.
- `thp.c`: `thp 0|1 COMMAND...` runs a command with huge pages refused (0)
  or allowed (1).
- `same.sh FILE` with `BASE` and `NEW` set to two binaries: compares their
  output, diagnostics and status in every mode under both identities.
