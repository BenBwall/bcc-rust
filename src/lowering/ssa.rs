//! The function under construction and its SSA variables.
//!
//! Lowering appends instructions to a [`Draft`] rather than to the IR
//! builder directly, because SSA construction keeps changing the control-flow
//! edges it has already made: Braun et al.'s algorithm adds a block
//! parameter when a variable is read before all of a block's predecessors are
//! known, and later appends the matching argument to every edge into that
//! block. A draft keeps each edge's arguments in a growable list, so those
//! edits are cheap, and a parameter found redundant is merely aliased to the
//! value it equals. `emit.rs` copies the finished draft into the module.
//!
//! [`Draft::use_var`] is Cranelift's formulation of Braun's `readVariable`:
//! a lookup that would recurse into predecessors pushes [`Lookup`] calls onto
//! an explicit stack instead, and their results come back on a second stack.
//! Blocks are sealed when all their predecessors are known: a loop header
//! after its back edge, a label block at the end of the function. A read in
//! an unsealed block adds an incomplete parameter that sealing completes.
//! A variable read where no definition reaches is [`Def::Uninit`], C's
//! indeterminate value (C99 §6.2.4 paragraph 5, p. 32; PDF p. 44), which
//! emission writes as a `freeze` of `poison`, or as `poison` on an edge
//! (`optimizer/promote.rs` says why).
//!
//! Draft values and blocks reuse the IR's entity types but number the draft,
//! not the emitted function; emission renumbers them in reverse post-order.

use crate::{
    ir::{
        Block,
        DebugLoc,
        DeclaredVariable,
        Entity,
        FuncId,
        InstData,
        SigId,
        SlotScope,
        StackSlot,
        StackSlotData,
        Type,
        Value,
    },
    util::bump::{
        ArenaMap,
        ArenaSet,
        ArenaVec,
        Bump,
    },
};

/// A function body being lowered: blocks of operations, edges whose
/// arguments can still grow, and the SSA variables of its scalar locals.
pub(super) struct Draft<'s> {
    scratch:             &'s Bump,
    pub(super) blocks:   ArenaVec<'s, DraftBlock<'s>>,
    /// The block of each IR label, in label order: the function's
    /// address-taken C labels. GNU extension: GCC "Labels as Values".
    pub(super) labels:   ArenaVec<'s, Block>,
    pub(super) values:   ArenaVec<'s, DraftValue>,
    pub(super) slots:    ArenaVec<'s, StackSlotData>,
    constants:           ArenaVec<'s, i128>,
    variables:           ArenaVec<'s, Type>,
    /// The current definition of each variable at the end of each block.
    definitions:         ArenaMap<'s, (Block, Var), Value>,
    /// One `poison` per type, materialized in the entry block on emission.
    poison:              [Option<Value>; Type::ALL.len()],
    /// One uninitialized value per type, likewise.
    uninit:              [Option<Value>; Type::ALL.len()],
    current:             Block,
    lookups:             ArenaVec<'s, Lookup>,
    results:             ArenaVec<'s, Value>,
    visited:             ArenaSet<'s, Block>,
    /// The source line of the instructions pushed from now on, or 0.
    pub(super) line:     u32,
    /// The debug location of the code being built, when the module has
    /// debug information.
    pub(super) location: Option<DebugLoc>,
    /// Whether instructions record [`Self::location`].
    pub(super) locating: bool,
    /// Where the function keeps its described variables, in draft values.
    pub(super) declared: ArenaVec<'s, DeclaredVariable>,
    /// The scopes opened so far where the slots' scopes are recorded
    /// ([`Self::record_scopes`]), the function's own first: for each, one
    /// past the last scope opened inside it, once it has closed.
    scope_ends:          ArenaVec<'s, u32>,
    /// The scope being lowered.
    scope:               u32,
    /// The slots that hold variables, each with its variable's scope.
    scoped_slots:        ArenaVec<'s, (StackSlot, u32)>,
}

/// A scalar local whose value lives in SSA values rather than memory.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Var(u32);

/// One block of a draft.
pub(super) struct DraftBlock<'s> {
    /// Explicit parameters first, then those SSA construction adds.
    pub(super) params: ArenaVec<'s, Value>,
    pub(super) insts: ArenaVec<'s, (Op<'s>, Option<Value>)>,
    /// The source line of each instruction, or 0.
    pub(super) lines: ArenaVec<'s, u32>,
    /// The debug location of each instruction, when the function has them.
    pub(super) locations: ArenaVec<'s, Option<DebugLoc>>,
    pub(super) terminator: Option<Terminator<'s>>,
    /// The source line of the terminator: the line current when it was
    /// created (the `if`, `switch` or loop statement, a `return`, the closing
    /// brace for the implicit return), as GCC's and Clang's line tables
    /// give it. 0 for the entry block's jump into the body, which belongs
    /// to the prologue, and for a terminator with no line: those take the
    /// line of the block's last instruction.
    pub(super) terminator_line: u32,
    /// The debug location of the terminator, chosen as its line is.
    pub(super) terminator_location: Option<DebugLoc>,
    /// Each incoming edge: the block it leaves and its index there.
    pub(super) preds: ArenaVec<'s, (Block, u32)>,
    /// The block's last instruction is a call that a `musttail` attribute
    /// requires to be a tail call, and its `return` gives back what the
    /// call does ([`Draft::end_with_musttail`]).
    pub(super) musttail: bool,
    sealed: bool,
    /// Parameters added while the block was unsealed, still without their
    /// arguments.
    incomplete: ArenaVec<'s, (Var, Value)>,
}

/// A draft value: its type, where it comes from, and, once SSA
/// construction found it redundant, the value it equals.
#[derive(Clone, Copy, Debug)]
pub(super) struct DraftValue {
    pub(super) ty:    Type,
    pub(super) def:   Def,
    pub(super) alias: Option<Value>,
}

/// Where a draft value is defined.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Def {
    Result,
    /// The result of an `iconst`, by its index in the draft's constants,
    /// kept so lowering can fold on it.
    Constant(u32),
    /// The result of an `fconst`, its bits at that index.
    FloatConstant(u32),
    Param(Block),
    Poison,
    /// What a variable holds where no definition reaches it.
    Uninit,
}

/// A non-terminator operation. Operands are draft values.
#[derive(Clone, Copy, Debug)]
pub(super) enum Op<'s> {
    /// Any instruction whose operands fit in its record.
    Inst(InstData),
    Iconst(Type, i128),
    /// A floating constant given by its bits (see `floats.rs`).
    Fconst(Type, u128),
    /// Keep the record beside its operands in scratch: storing both inline
    /// would enlarge every operation, including functions without atomics.
    Atomic(&'s InstData, &'s [Value]),
    Call(FuncId, &'s [Value]),
    Diagnostic(&'s super::CallDiagnostic),
    CallIndirect(SigId, Value, &'s [Value]),
    /// Inline assembly with one value per descriptor operand; the
    /// descriptor joins the module when the draft is emitted.
    InlineAsm(&'s crate::ir::InlineAsm<'s>, &'s [Value]),
    /// A named target instruction with its immediate and operands.
    Intrinsic(crate::ir::Intrinsic, u8, &'s [Value]),
}

/// How a block ends.
pub(super) enum Terminator<'s> {
    Jump(Edge<'s>),
    Brif(Value, [Edge<'s>; 2]),
    Switch {
        value:   Value,
        default: Edge<'s>,
        cases:   ArenaVec<'s, (i128, Edge<'s>)>,
    },
    Return(Option<Value>),
    /// A computed goto's dispatch: continue at the listed label block whose
    /// address the value is. GNU extension: GCC "Labels as Values".
    IndirectBr(Value, ArenaVec<'s, Edge<'s>>),
    Unreachable,
    /// After a call that may unwind: on at the first edge when it returns,
    /// to the landing block of the second when it unwinds
    /// (`exceptions.rs`).
    Try([Edge<'s>; 2]),
    /// Unwinding goes on with the exception object.
    Resume(Value),
}

/// A branch to a block with arguments for its parameters.
pub(super) struct Edge<'s> {
    pub(super) target: Block,
    pub(super) args:   ArenaVec<'s, Value>,
}

/// A step of a variable lookup on the explicit stack.
#[derive(Clone, Copy)]
enum Lookup {
    /// Find the variable's value at the end of a block.
    Use(Block),
    /// The predecessors' values are on the result stack: pass them to the
    /// parameter on each edge into the block.
    FinishPredecessors(Value, Block),
}

impl Draft<'_> {
    /// Reads `var` in the current block.
    pub(super) fn use_var(&mut self, var: Var) -> Value {
        let block = self.current;
        if let Some(&value) = self.definitions.get(&(block, var)) {
            return value;
        }
        self.lookups.push(Lookup::Use(block));
        self.run_lookups(var)
    }

    /// Defines `var` in the current block.
    pub(super) fn def_var(&mut self, var: Var, value: Value) {
        _ = self.definitions.insert((self.current, var), value);
    }

    /// Declares that every predecessor of `block` is known, completing the
    /// parameters that reads added while it was open.
    pub(super) fn seal(&mut self, block: Block) {
        let data = &mut self.blocks[block.index()];
        if data.sealed {
            return;
        }
        data.sealed = true;
        let incomplete = std::mem::replace(&mut data.incomplete, ArenaVec::new_in(self.scratch));
        for (var, param) in incomplete {
            self.begin_predecessors(param, block);
            _ = self.run_lookups(var);
        }
    }

    /// Runs the lookups on the stack for `var` and returns the value the
    /// first one asked for.
    fn run_lookups(&mut self, var: Var) -> Value {
        while let Some(lookup) = self.lookups.pop() {
            match lookup {
                | Lookup::Use(block) => match self.definitions.get(&(block, var)) {
                    | Some(&value) => self.results.push(value),
                    | None => self.use_var_nonlocal(var, block),
                },
                | Lookup::FinishPredecessors(param, block) => {
                    let count = self.blocks[block.index()].preds.len();
                    let start = self.results.len() - count;
                    for index in 0..count {
                        let (pred, edge) = self.blocks[block.index()].preds[index];
                        let value = self.results[start + index];
                        self.blocks[pred.index()]
                            .terminator
                            .as_mut()
                            .expect("a predecessor ends in a branch")
                            .edge_mut(edge)
                            .args
                            .push(value);
                    }
                    self.results.truncate(start);
                    self.results.push(param);
                },
            }
        }
        self.results.pop().expect("a lookup leaves its result")
    }

    /// Finds `var` above `block`, which does not define it: along the chain
    /// of single predecessors, or in a parameter of the block where the
    /// chain ends. Every block on the chain records the result.
    fn use_var_nonlocal(&mut self, var: Var, start: Block) {
        let ty = self.variables[var.0 as usize];
        self.visited.clear();
        let mut block = start;
        let found = loop {
            let data = &self.blocks[block.index()];
            if !(data.sealed && data.preds.len() == 1 && self.visited.insert(block)) {
                break None;
            }
            block = data.preds[0].0;
            if let Some(&value) = self.definitions.get(&(block, var)) {
                self.results.push(value);
                break Some(value);
            }
        };
        let value = found.unwrap_or_else(|| {
            let data = &self.blocks[block.index()];
            if data.sealed && data.preds.is_empty() {
                let value = self.uninit(ty);
                self.results.push(value);
                return value;
            }
            let sealed = data.sealed;
            let param = self.add_param(block, ty);
            if sealed {
                self.begin_predecessors(param, block);
            } else {
                self.blocks[block.index()].incomplete.push((var, param));
                self.results.push(param);
            }
            param
        });
        _ = self.definitions.insert((block, var), value);
        let mut on_path = start;
        while on_path != block {
            _ = self.definitions.insert((on_path, var), value);
            on_path = self.blocks[on_path.index()].preds[0].0;
        }
    }

    /// Schedules a lookup in each predecessor of `block`, then passing the
    /// results to `param`.
    fn begin_predecessors(&mut self, param: Value, block: Block) {
        self.lookups.push(Lookup::FinishPredecessors(param, block));
        let preds = &self.blocks[block.index()].preds;
        // The first predecessor's lookup runs first, so results arrive in
        // predecessor order.
        for &(pred, _) in preds.iter().rev() {
            self.lookups.push(Lookup::Use(pred));
        }
    }
}

// Blocks and edges

impl<'s> Draft<'s> {
    /// A new block with explicit parameters of these types.
    pub(super) fn create_block(&mut self, params: &[Type]) -> Block {
        let block = Block::new(self.blocks.len());
        self.blocks.push(DraftBlock {
            params:              ArenaVec::new_in(self.scratch),
            insts:               ArenaVec::new_in(self.scratch),
            lines:               ArenaVec::new_in(self.scratch),
            locations:           ArenaVec::new_in(self.scratch),
            terminator:          None,
            terminator_line:     0,
            terminator_location: None,
            preds:               ArenaVec::new_in(self.scratch),
            musttail:            false,
            sealed:              false,
            incomplete:          ArenaVec::new_in(self.scratch),
        });
        for &ty in params {
            _ = self.add_param(block, ty);
        }
        block
    }

    /// A new sealed block without predecessors, for code after a jump.
    pub(super) fn create_dead_block(&mut self) -> Block {
        let block = self.create_block(&[]);
        self.blocks[block.index()].sealed = true;
        block
    }

    pub(super) fn current(&self) -> Block {
        self.current
    }

    /// How many instructions the current block holds.
    pub(super) fn current_len(&self) -> usize {
        self.blocks[self.current.index()].insts.len()
    }

    /// Ends the current block with a `return` of `value` right after its
    /// instruction `call`, a call a `musttail` attribute requires to be a
    /// tail call: what lowering emitted after the call to receive its
    /// result into the caller's own result object, which the callee now
    /// fills, is dropped, and the call is marked when the block is emitted.
    pub(super) fn end_with_musttail(&mut self, call: usize, value: Option<Value>) {
        let block = &mut self.blocks[self.current.index()];
        block.insts.truncate(call + 1);
        block.lines.truncate(call + 1);
        if block.locations.len() > call + 1 {
            block.locations.truncate(call + 1);
        }
        block.musttail = true;
        self.terminate_and_continue_dead(Terminator::Return(value));
    }

    pub(super) fn switch_to(&mut self, block: Block) {
        self.current = block;
    }

    pub(super) fn block_params(&self, block: Block) -> &[Value] {
        &self.blocks[block.index()].params
    }

    pub(super) fn entry() -> Block {
        Block::new(0)
    }

    fn add_param(&mut self, block: Block, ty: Type) -> Value {
        let value = self.new_value(ty, Def::Param(block));
        self.blocks[block.index()].params.push(value);
        value
    }

    /// Ends the current block with `terminator`, recording each edge as a
    /// predecessor of its target.
    pub(super) fn terminate(&mut self, terminator: Terminator<'s>) {
        let block = self.current;
        debug_assert!(
            self.blocks[block.index()].terminator.is_none(),
            "{block} is already terminated"
        );
        for (index, edge) in terminator.edges().enumerate() {
            let target = &mut self.blocks[edge.target.index()];
            debug_assert!(
                !target.sealed,
                "{} gains an edge after sealing",
                edge.target
            );
            target.preds.push((
                block,
                u32::try_from(index).expect("a terminator has few edges"),
            ));
        }
        let (line, location) =
            if block == Self::entry() && matches!(terminator, Terminator::Jump(_)) {
                (0, None)
            } else {
                (self.line, self.location)
            };
        self.blocks[block.index()].terminator = Some(terminator);
        self.blocks[block.index()].terminator_line = line;
        self.blocks[block.index()].terminator_location = location;
    }

    pub(super) fn edge(&self, target: Block, args: &[Value]) -> Edge<'s> {
        let mut list = ArenaVec::with_capacity_in(args.len(), self.scratch);
        list.extend_from_slice(args);
        Edge { target, args: list }
    }

    pub(super) fn jump(&mut self, target: Block, args: &[Value]) {
        let edge = self.edge(target, args);
        self.terminate(Terminator::Jump(edge));
    }

    pub(super) fn brif(&mut self, cond: Value, then: Block, otherwise: Block) {
        let edges = [self.edge(then, &[]), self.edge(otherwise, &[])];
        self.terminate(Terminator::Brif(cond, edges));
    }

    /// Ends the current block, then continues in a block nothing reaches.
    pub(super) fn terminate_and_continue_dead(&mut self, terminator: Terminator<'s>) {
        self.terminate(terminator);
        let dead = self.create_dead_block();
        self.switch_to(dead);
    }

    pub(super) fn scratch(&self) -> &'s Bump {
        self.scratch
    }
}

// Values and operations

impl<'s> Draft<'s> {
    pub(super) fn declare_var(&mut self, ty: Type) -> Var {
        let var = Var(u32::try_from(self.variables.len()).expect("too many variables"));
        self.variables.push(ty);
        var
    }

    /// The value type `var` was declared with.
    pub(super) fn var_type(&self, var: Var) -> Type {
        self.variables[var.0 as usize]
    }

    pub(super) fn value_type(&self, value: Value) -> Type {
        self.values[value.index()].ty
    }

    /// The constant an `iconst` defines, if `value` is one.
    pub(super) fn constant(&self, value: Value) -> Option<i128> {
        match self.values[self.resolve(value).index()].def {
            | Def::Constant(index) => Some(self.constants[index as usize]),
            | _ => None,
        }
    }

    /// The bits an `fconst` defines, if `value` is one.
    pub(super) fn float_constant(&self, value: Value) -> Option<u128> {
        match self.values[self.resolve(value).index()].def {
            | Def::FloatConstant(index) => Some(self.constants[index as usize].cast_unsigned()),
            | _ => None,
        }
    }

    /// The value `value` stands for once redundant parameters are removed.
    pub(super) fn resolve(&self, mut value: Value) -> Value {
        while let Some(alias) = self.values[value.index()].alias {
            value = alias;
        }
        value
    }

    pub(super) fn alias(&mut self, value: Value, to: Value) {
        self.values[value.index()].alias = Some(to);
    }

    pub(super) fn poison(&mut self, ty: Type) -> Value {
        let slot = &mut self.poison[ty as usize];
        if let Some(value) = *slot {
            return value;
        }
        let value = Value::new(self.values.len());
        self.values.push(DraftValue {
            ty,
            def: Def::Poison,
            alias: None,
        });
        self.poison[ty as usize] = Some(value);
        value
    }

    /// The value a variable of type `ty` holds where no definition reaches.
    pub(super) fn uninit(&mut self, ty: Type) -> Value {
        if let Some(value) = self.uninit[ty as usize] {
            return value;
        }
        let value = Value::new(self.values.len());
        self.values.push(DraftValue {
            ty,
            def: Def::Uninit,
            alias: None,
        });
        self.uninit[ty as usize] = Some(value);
        value
    }

    /// Appends an operation to the current block; its result, if any, has
    /// type `result`.
    pub(super) fn push(&mut self, op: Op<'s>, result: Option<Type>) -> Option<Value> {
        debug_assert!(
            self.blocks[self.current.index()].terminator.is_none(),
            "{} is already terminated",
            self.current
        );
        let def = match op {
            | Op::Iconst(_, constant) => {
                let index = u32::try_from(self.constants.len()).expect("too many constants");
                self.constants.push(constant);
                Def::Constant(index)
            },
            | Op::Fconst(_, bits) => {
                let index = u32::try_from(self.constants.len()).expect("too many constants");
                self.constants.push(bits.cast_signed());
                Def::FloatConstant(index)
            },
            | _ => Def::Result,
        };
        let value = result.map(|ty| self.new_value(ty, def));
        self.blocks[self.current.index()].insts.push((op, value));
        self.blocks[self.current.index()].lines.push(self.line);
        if self.locating {
            self.blocks[self.current.index()]
                .locations
                .push(self.location);
        }
        value
    }

    /// Whether `value` is a `global_addr` or `func_addr` of the current
    /// block: a symbol's address, which an immediate operand may hold.
    pub(super) fn is_symbol_address(&self, value: Value) -> bool {
        self.blocks[self.current.index()]
            .insts
            .iter()
            .rev()
            .find(|&&(_, result)| result == Some(value))
            .is_some_and(|&(op, _)| {
                matches!(
                    op,
                    Op::Inst(InstData::GlobalAddr { .. } | InstData::FuncAddr { .. })
                )
            })
    }

    /// The instruction that defines `value`, if one does.
    pub(super) fn defining_inst(&self, value: Value) -> Option<InstData> {
        self.blocks
            .iter()
            .flat_map(|block| block.insts.iter())
            .find(|&&(_, result)| result == Some(value))
            .and_then(|&(op, _)| match op {
                | Op::Inst(data) => Some(data),
                | _ => None,
            })
    }

    /// The alignment `slot` was created with.
    pub(super) fn slot_align(&self, slot: StackSlot) -> crate::ir::Align {
        self.slots[slot.index()].align
    }

    pub(super) fn create_slot(
        &mut self,
        size: u32,
        align: crate::ir::Align,
        guard: crate::ir::SlotGuard,
    ) -> StackSlot {
        let slot = StackSlot::new(self.slots.len());
        self.slots.push(StackSlotData { size, align, guard });
        slot
    }

    /// Starts recording where each variable's slot is in scope
    /// ([`SlotScope`]), from the function's own scope.
    pub(super) fn record_scopes(&mut self) {
        if self.scope_ends.is_empty() {
            self.scope_ends.push(u32::MAX);
        }
    }

    /// Opens a block's scope inside the current one, which is returned for
    /// [`Self::close_scope`]; `None` when scopes are not recorded.
    pub(super) fn open_scope(&mut self) -> Option<u32> {
        let scope = u32::try_from(self.scope_ends.len()).ok()?;
        if scope == 0 {
            return None;
        }
        self.scope_ends.push(u32::MAX);
        Some(core::mem::replace(&mut self.scope, scope))
    }

    /// Closes the current scope and returns to `parent`.
    pub(super) fn close_scope(&mut self, parent: u32) {
        self.scope_ends[self.scope as usize] =
            u32::try_from(self.scope_ends.len()).unwrap_or(u32::MAX);
        self.scope = parent;
    }

    /// Records that `slot` holds a variable of the current scope.
    pub(super) fn keep_in_scope(&mut self, slot: StackSlot) {
        if !self.scope_ends.is_empty() {
            self.scoped_slots.push((slot, self.scope));
        }
    }

    /// How many scopes were recorded, and each variable's slot with its
    /// scope.
    pub(super) fn slot_scopes(&self) -> (u32, impl Iterator<Item = (StackSlot, SlotScope)> + '_) {
        let extent = u32::try_from(self.scope_ends.len()).unwrap_or(u32::MAX);
        let scopes = self.scoped_slots.iter().map(move |&(slot, scope)| {
            (
                slot,
                SlotScope {
                    depth: 0,
                    open:  scope,
                    close: self.scope_ends[scope as usize].min(extent),
                },
            )
        });
        (extent, scopes)
    }

    fn new_value(&mut self, ty: Type, def: Def) -> Value {
        let value = Value::new(self.values.len());
        self.values.push(DraftValue {
            ty,
            def,
            alias: None,
        });
        value
    }
}

impl<'s> Terminator<'s> {
    /// Every edge, in the order the IR lists them: a `brif`'s targets, a
    /// `switch`'s default and then its cases, or an indirect branch's
    /// targets.
    pub(super) fn edges(&self) -> impl Iterator<Item = &Edge<'s>> {
        let (first, rest): (&[Edge<'s>], &[(i128, Edge<'s>)]) = match self {
            | Self::Jump(edge) => (std::slice::from_ref(edge), &[]),
            | Self::Brif(_, edges) => (edges, &[]),
            | Self::IndirectBr(_, edges) => (edges, &[]),
            | Self::Switch { default, cases, .. } => (std::slice::from_ref(default), cases),
            | Self::Try(edges) => (edges, &[]),
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) => (&[], &[]),
        };
        first.iter().chain(rest.iter().map(|(_, edge)| edge))
    }

    /// The number of edges [`Self::edges`] yields, in constant time.
    pub(super) fn edge_count(&self) -> usize {
        match self {
            | Self::Jump(_) => 1,
            | Self::Brif(..) | Self::Try(_) => 2,
            | Self::IndirectBr(_, edges) => edges.len(),
            | Self::Switch { cases, .. } => 1 + cases.len(),
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) => 0,
        }
    }

    /// The edge at `index` in [`Self::edges`] order, in constant time: a
    /// large `switch` would otherwise make every lookup linear.
    pub(super) fn edge(&self, index: usize) -> Option<&Edge<'s>> {
        match self {
            | Self::Jump(edge) => (index == 0).then_some(edge),
            | Self::Brif(_, edges) | Self::Try(edges) => edges.get(index),
            | Self::IndirectBr(_, edges) => edges.get(index),
            | Self::Switch { default, cases, .. } => match index.checked_sub(1) {
                | None => Some(default),
                | Some(case) => cases.get(case).map(|(_, edge)| edge),
            },
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) => None,
        }
    }

    fn edge_mut(&mut self, index: u32) -> &mut Edge<'s> {
        let index = index as usize;
        match self {
            | Self::Jump(edge) if index == 0 => edge,
            | Self::Brif(_, edges) | Self::Try(edges) => &mut edges[index],
            | Self::IndirectBr(_, edges) => &mut edges[index],
            | Self::Switch { default, .. } if index == 0 => default,
            | Self::Switch { cases, .. } => &mut cases[index - 1].1,
            | _ => unreachable!("edge {index} does not exist"),
        }
    }
}

impl<'s> Draft<'s> {
    /// An empty draft whose entry block has parameters of these types.
    pub(super) fn new(scratch: &'s Bump, params: &[Type]) -> Self {
        let mut draft = Self {
            scratch,
            blocks: ArenaVec::new_in(scratch),
            labels: ArenaVec::new_in(scratch),
            values: ArenaVec::new_in(scratch),
            slots: ArenaVec::new_in(scratch),
            constants: ArenaVec::new_in(scratch),
            variables: ArenaVec::new_in(scratch),
            definitions: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            poison: [None; Type::ALL.len()],
            uninit: [None; Type::ALL.len()],
            current: Block::new(0),
            lookups: ArenaVec::new_in(scratch),
            results: ArenaVec::new_in(scratch),
            visited: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, scratch),
            line: 0,
            location: None,
            locating: false,
            declared: ArenaVec::new_in(scratch),
            scope_ends: ArenaVec::new_in(scratch),
            scope: 0,
            scoped_slots: ArenaVec::new_in(scratch),
        };
        let entry = draft.create_block(params);
        draft.blocks[entry.index()].sealed = true;
        draft
    }
}
