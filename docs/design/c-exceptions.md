# `-fexceptions` for C: cleanups during unwinding

Status (2026-12-15): steps 1 to 3 are implemented, with the interpreter
(`middle-end.md`, "Cleanups while unwinding"): the IR has `try`,
`landing_pad` and `resume`, every optimizer pass carries the unwind edge,
lowering guards each call that may unwind in a cleanup's scope, the LLVM
back end emits `invoke`, `landingpad ... cleanup` and `resume` with
`__gcc_personality_v0` (`__gcc_personality_seh0` on MinGW), and the
interpreter runs landing blocks under `_Unwind_ForcedUnwind`.
`cleanup-5.c`, `cleanup-12.c` and `cleanup-13.c` pass on the LLVM arm and in
the interpreter. Steps 4 and 5 followed (`middle-end.md`, "Native landing
pads"): the native back end writes landing pads, the LSDA, the `zPLR` CIE
and `resume` on ELF, in assembly text and in direct objects, and
`-fnon-call-exceptions` is honoured with a narrower scheme than point 5
below: an operation that may trap in a cleanup's scope is refused by name
instead of getting an exception edge, which the four `gcc.dg` tests do not
need (their faulting functions have no cleanup). What remains: landing pads
on Windows (SEH handlers on MinGW, funclets on MSVC) and on WebAssembly,
refused by name; exception edges for trapping operations inside cleanup
scopes; and `__GCC_HAVE_DWARF2_CFI_ASM`.

One deviation from the plan below: the IR has no `invoke` instruction. A
call that may unwind stays an ordinary `call` or `call_indirect`, the last
instruction of its block, and the edges are the terminator `try normal,
unwind landing` after it, so the code that reads calls (ABI lowering, the
call graph, every back end's call sequence) is unchanged and only what
reads terminators learns the new one.

Before this (2026-12-14), bcc ignored `-fexceptions` with a warning under
the GCC and Clang personalities, keeping every function's unwind table as
both compilers do then (`middle-end.md`, "Command line"). An exception or
forced unwind could pass *through* a bcc frame, since its call-frame
information is exact at every instruction, but nothing of the frame ran on
the way: no `__attribute__((cleanup))` handler, no VLA or `alloca` restore
(none is needed, as the CFA rule restores `%rsp`).

## What the tests need

Seven `gcc.dg` execute tests ask for it, all with `<unwind.h>` and a
`cleanup` variable in a frame the unwinder crosses:

| Test | Options | What happens |
| --- | --- | --- |
| `cleanup-5.c` | `-fexceptions` | `_Unwind_ForcedUnwind` from a callee; the caller's cleanup must run (it calls `exit(0)`) |
| `cleanup-12.c` | `-O2 -fexceptions` | the same through a frame with `__builtin_alloca` |
| `cleanup-13.c` | `-fexceptions` | the same, with inline `asm(".cfi_escape ...")` describing registers by DWARF expressions, under `#ifdef __GCC_HAVE_DWARF2_CFI_ASM` |
| `cleanup-8.c`, `cleanup-9.c` | `-fexceptions -fnon-call-exceptions -O2` | a `SIGSEGV` (8) or real-time signal (9) handler forces the unwind, through the kernel's signal frame and back into the faulting function and its callers; two cleanups must run |
| `cleanup-10.c`, `cleanup-11.c` | the same | as 8 and 9, the handler installed with `sigaction` and `SA_SIGINFO` |

libgcc's personality for C, `__gcc_personality_v0` (`libgcc/unwind-c.c`),
reads only call-site records: for the call or instruction that faulted, the
landing pad to run (cleanups only, no actions or type filters). The unwinder
steps through the signal frame itself (`MD_FALLBACK_FRAME_STATE_FOR` in
`libgcc/config/i386/linux-unwind.h`), so no compiler support is needed
there. `-fnon-call-exceptions` implies `-fexceptions` (GCC manual, "Code
Gen Options") and makes each instruction that may trap (a load or store
through a pointer, a division) an exception edge the optimizer must keep,
like a call's: GCC 14.2 at `-O2` puts a call-site record and a landing pad
around the load in `int load(int *q) { int d __attribute__((cleanup(h))) =
0; return *q; }` only with the option, and none with `-fexceptions`
alone. So it is more than wider call-site ranges: a pass that moves,
merges or deletes a trapping access inside a cleanup region (or hoists it
out) changes which cleanups run, and the optimizer must treat such
accesses as it treats calls that may unwind.

## What each arm needs

**IR.** A way to say "this call (or, for `-fnon-call-exceptions`, this
region) unwinds to that block": an `invoke`-style terminator with a normal
and an unwind successor, and an unwind-entry instruction that starts the
landing block (Clang's `landingpad { ptr, i32 } cleanup`) and a `resume` that
continues the unwind with the saved exception pointer. Lowering
(`lowering/cleanup.rs`) already knows each cleanup region's exit sequence;
under `-fexceptions` a call inside a region with cleanups becomes an
`invoke` whose unwind block runs the same sequence (calling each handler with
the variable's address, inner to outer) and then `resume`s. Functions
without such a call stay as they are. The verifier, printer, parser,
interpreter and every optimizer pass that walks terminators must learn the
new edge (a block with an unwind predecessor is not a normal join: no phi
from the unwind edge may carry a value defined by the invoke). The
interpreter can model forced unwinding only if it implements
`_Unwind_ForcedUnwind`; otherwise it refuses `invoke`'s unwind edge by name.

**LLVM arm.** Direct mapping: `invoke`/`landingpad cleanup`/`resume`, the
function's `personality ptr @__gcc_personality_v0`, and no `nounwind` on
functions that may unwind (Clang still marks leaves `nounwind`). LLVM emits
`.gcc_except_table`, `.cfi_personality 0x9b, DW.ref.__gcc_personality_v0`
and `.cfi_lsda 0x1b, .Lexception0`, plus the hidden weak
`DW.ref.__gcc_personality_v0` COMDAT data. `-fnon-call-exceptions` has no
direct C-API form; LLVM needs the faulting instruction to be a call
(`llvm.trap`-style) or the whole body covered, and Clang's driver ignores
`-fnon-call-exceptions` (`clang-ignored.list`): cleanup-8 to 11 would stay
out of reach on this arm, as they are for Clang.

**Native arm.** Four pieces, all in the emitter and object writers:

1. Landing pads: the `invoke`'s unwind block is an ordinary block with a
   label; on entry `%rax` holds the exception pointer and `%rdx` the selector
   (psABI §3.7, `__builtin_eh_return_data_regno`), which the block saves to a
   stack slot for `resume`. Register allocation must treat the unwind edge
   as clobbering every caller-saved register, and every value live into the
   pad must be in a callee-saved register or a slot, since the unwinder
   restores only those (it does through the CFI).
2. The LSDA: per function, a `.gcc_except_table` record, as
   `__gcc_personality_v0` parses it (`parse_lsda_header` in GCC 14.2's
   `libgcc/unwind-c.c`): the landing-pad base encoding (`DW_EH_PE_omit`,
   0xff, so pads are relative to the function's start), the type table
   encoding (0xff, no type table: C has no catch clauses), the call-site
   encoding (`DW_EH_PE_uleb128`, 0x01), then the ULEB128 byte length of the
   call-site table, which the personality reads to know where the records
   end; then one record per protected range: start, length and landing pad
   (relative to the function's start, 0 for none) and action 0 (cleanup),
   each a ULEB128. GCC 14.2's `-O2 -fexceptions` output for `extern void
   g(void); extern void h(int *); void doit(void) { int d
   __attribute__((cleanup(h))) = 0; g(); }`:

   ```text
   .LLSDA0:
           .byte   0xff                       # landing-pad base: omitted
           .byte   0xff                       # type table: omitted
           .byte   0x1                        # call sites: uleb128
           .uleb128 .LLSDACSE0-.LLSDACSB0     # call-site table length
   .LLSDACSB0:
           .uleb128 .LEHB0-.LFB0              # g's call: start
           .uleb128 .LEHE0-.LEHB0             #   length
           .uleb128 .L3-.LFB0                 #   landing pad
           .uleb128 0                         #   action: cleanup
           .uleb128 .LEHB1-.LFB0              # h's call on the normal path
           .uleb128 .LEHE1-.LEHB1
           .uleb128 0                         #   no landing pad
           .uleb128 0
   .LLSDACSE0:
   ```

   (The landing pad, moved to `.text.unlikely`, has its own LSDA.) The
   direct ELF writer needs `.uleb128 a-b` of labels in one section, which
   the line table already resolves for `.debug_line`.
3. CIE augmentation `zPLR`: the personality pointer through
   `DW.ref.__gcc_personality_v0` (indirect pcrel sdata4, `0x9b`) and the LSDA
   encoding (`0x1b`); an FDE of a function with an LSDA gets its pointer in
   the augmentation data. A second CIE is needed beside the plain one;
   `object/unwind.rs` writes one CIE today. `.cfi_personality` and
   `.cfi_lsda` join the listing vocabulary.
4. `resume` is a call to `_Unwind_Resume` with the saved pointer.

`-fnon-call-exceptions` on the native arm is easier than on LLVM's: a
call-site record may cover any instruction range, so a region's whole body
(the faulting store in cleanup-8) can be covered. But the register rule of
point 1 then holds at every instruction of the region, not just at calls,
which forces values live across the region into slots: in practice,
`--stack-locals` for such functions.

## Interactions

- **"Exact CFI" property.** Unchanged: the tables stay exact at every
  instruction; the landing pad's CFA rule is the function body's, so
  `.cfi_remember_state` around epilogues keeps working. The pad must not be
  placed after an epilogue without its `.cfi_restore_state`, which the
  block layout already guarantees for ordinary blocks.
- **Sibling calls.** A call inside a cleanup region is never in tail
  position (the cleanup runs after it), so `invoke` and sibling calls do
  not meet; a `musttail` call in a cleanup region needs a check that it
  stays refused.
- **Stack protector.** The canary check runs before each `ret` and sibling
  jump; a landing pad ends in `resume` (a call that does not return), so it
  needs no check, as GCC and Clang emit none there. The guard slot must not
  be overwritten by the pad's saved exception pointer (an ordinary slot,
  placed by the existing layout rules).
- **`-fno-asynchronous-unwind-tables`.** `-fexceptions` already keeps the
  tables (the personality adds `-funwind-tables`), so no new rule.
- **`__GCC_HAVE_DWARF2_CFI_ASM`.** bcc does not define it
  (`src/target/macro-exclusions.tsv`), so cleanup-13 compiles its
  fallback; defining it when the tables or `.debug_frame` are written would
  let inline `.cfi_*` directives in, which the direct ELF writer refuses
  ("unknown CFI directive") and would need `.cfi_escape`.
- **Windows.** SEH, not DWARF: MinGW's `__gcc_personality_seh0` and an
  `UNW_FLAG_EHANDLER` handler in `.xdata`. Out of scope for the first step;
  `-fexceptions` stays ignored there.

## Size and order

1. IR: `invoke`, unwind-entry, `resume`; verifier, printer, parser; the
   interpreter refusing the unwind edge; optimizer passes made edge-aware
   (mostly CFG utilities). About 1,500 lines with tests.
2. Lowering: cleanup regions emit `invoke` under `-fexceptions`, and the
   CLI stops ignoring the option on Linux. About 400 lines.
3. LLVM arm: personality, `landingpad`, `resume`, `nounwind` only on
   functions that cannot unwind. About 300 lines; passes cleanup-5, 12 and
   (with the macro) 13 on arms A0-A3.
4. Native arm: landing-pad liveness in register allocation, the LSDA, the
   `zPLR` CIE and `.cfi_personality`/`.cfi_lsda` in the direct writer. About
   1,500 lines; passes cleanup-5, 12 on B0/B1.
5. `-fnon-call-exceptions` on the native arm (it implies `-fexceptions`;
   trapping accesses in cleanup regions become exception edges the
   optimizer keeps, call-site records cover them, and values live across
   them stay in slots): about 600 lines; cleanup-8 to 11 on B0/B1.

Roughly 4,300 lines in five PRs, each testable on its own against GCC's
output with `readelf --debug-dump=frames` and the seven tests.
