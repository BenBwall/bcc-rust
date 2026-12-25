//! The editable form of one function that the passes rewrite.
//!
//! The IR keeps no use lists and stores each block's instructions
//! contiguously, so a pass cannot splice a body in place. Instead the
//! optimizer *lifts* a body into a [`Draft`]: per block, its live parameters,
//! its instructions as ids into the original body, and its terminator with
//! owned edges (a target and the arguments it passes). Passes edit the draft
//! freely:
//!
//! - **replacing a value** records `from -> to` in a replacement map, applied
//!   to every operand when it is read or when the draft is lowered;
//! - **folding to a constant** records the constant for an instruction, which
//!   keeps its result value;
//! - **removing an instruction** marks it, and `sweep` drops the marked ones;
//! - **editing control flow** changes terminators, block parameters and `alive`
//!   flags directly;
//! - **moving an instruction** takes its id out of one block's list and puts it
//!   into another's;
//! - **adding a block** appends one, numbered after the body's blocks;
//! - **adding instructions** inserts any non-terminator at a chosen position,
//!   with ids numbered after the body and optional results; inline operands
//!   stay in the record and new call operand lists are arena-owned;
//! - **adding values** appends block parameters or instruction results;
//! - **rewriting instructions** keeps result identity and clears old folds;
//! - **weakening flags** records new flags for an instruction, which
//!   [`Draft::inst`] then reports;
//! - **adding stack slots and constant bits** copies foreign frame objects and
//!   wide constants without retaining foreign pool handles;
//! - **removing a stack slot** drops it from the lowered body, whose remaining
//!   slots are renumbered.
//!
//! Debug locations follow the instructions. An added instruction takes the
//! location of the code it is placed before, and an instruction moved to
//! another block loses its own: it now runs where its line would not, which
//! would make a debugger step to that line on a path that never reaches it.
//! A copy the inliner makes gets a provisional location
//! ([`Draft::inlined_location`]), which lowering turns into an interned one,
//! since the module's tables are out of reach while the passes borrow it.
//! Nothing in a pass reads a location to decide what to do.
//!
//! Labeled blocks, whose address `block_addr` or a global relocation takes,
//! keep their identity: no pass removes or merges one, and a labeled block
//! the entry no longer reaches is emptied to an `unreachable` stub by
//! [`Draft::retire_block`] instead, so every address stays valid. No pass
//! redirects an edge of an `indirect_br`, whose targets are those blocks.
//!
//! The original body is never mutated, so ids into it and the pool handles of
//! instructions that were not touched stay valid for the whole run. [`lower`]
//! writes a fresh body with blocks, values and instructions renumbered
//! densely in layout order, which is the numbering the textual form uses.
//! The invariants a pass keeps are those of verified IR: each edge passes as
//! many arguments as its target has parameters, and two edges of one
//! terminator to one block pass the same arguments.
//!
//! [`lower`]: Draft::lower

mod analysis;
#[cfg(test)]
pub(super) use analysis::analyzed_blocks;
mod lower;

pub(super) use analysis::IncomingEdges;

use crate::{
    ir::{
        Block,
        Body,
        DebugInfo,
        DebugLoc,
        DeclaredVariable,
        Entity,
        Inst,
        InstData,
        InstFlags,
        Opcode,
        SlotScope,
        StackSlot,
        StackSlotData,
        Type,
        Value,
        ValueData,
        ValueDef,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

/// Where the ids of provisional locations start, past any interned location:
/// `2^31` locations would exhaust the `u32` instruction index of a body long
/// before they reached it.
pub(super) const PROVISIONAL_LOCATIONS: usize = 1 << 31;

/// A function being optimized; see the module docs.
pub(super) struct Draft<'b, 's> {
    pub(super) body:    &'b Body<'b>,
    pub(super) scratch: &'s Bump,
    /// One entry per block of the original body, by block index. Block 0 is
    /// the entry and is never removed.
    pub(super) blocks:  ArenaVec<'s, DraftBlock<'s>>,
    /// Where each original value's uses go; a value maps to itself unless it
    /// was replaced.
    replacements:       ArenaVec<'s, Value>,
    /// The constant an instruction was folded to, by instruction index.
    folded:             ArenaVec<'s, Option<Constant>>,
    /// Whether an instruction was removed, by instruction index.
    removed:            ArenaVec<'s, bool>,
    /// Rewritten records and records of added instructions, by instruction id.
    edited:             ArenaVec<'s, Option<InstData>>,
    /// The values the passes added; value `body.value_count() + i` is entry
    /// `i`.
    added_values:       ArenaVec<'s, ValueData>,
    /// Optional results of added instructions, numbered after the body's.
    added_insts:        ArenaVec<'s, Option<Value>>,
    /// Owned call operands for inserted or rewritten calls. Other operands
    /// fit inline in `InstData`, including all three select operands.
    call_args:          ArenaVec<'s, Option<&'s [Value]>>,
    /// Opaque frontend diagnostic IDs, including calls copied by inlining.
    call_diagnostics:   ArenaMap<'s, Inst, u32>,
    /// The debug location of each instruction, up to the last that has one;
    /// empty for a body without them.
    locations:          ArenaVec<'s, Option<DebugLoc>>,
    /// What each provisional location stands for: a callee's location and
    /// the location of the call it was copied for, which may be provisional.
    inlined_locations:  ArenaVec<'s, (DebugLoc, DebugLoc)>,
    /// Where the function keeps its described variables, in terms of the
    /// original values and slots and those the passes added. One whose slot or
    /// address does not survive to lowering is left out then.
    variables:          ArenaVec<'s, DeclaredVariable>,
    /// Whether a stack slot was removed, by slot index.
    removed_slots:      ArenaVec<'s, bool>,
    /// Slots copied from an inlined body, after the original slots.
    added_slots:        ArenaVec<'s, StackSlotData>,
    /// Where each slot's object is in scope, by slot index.
    slot_scopes:        ArenaVec<'s, SlotScope>,
    /// How many scopes the slots' scopes number, the inlined copies' too.
    scope_extent:       u32,
    /// Owned bits for copied wide constants; foreign pool handles are never
    /// read.
    constant_bits:      ArenaVec<'s, Option<u128>>,
    /// The block each label of the body names, by label index.
    labels:             &'s [Block],
    /// Whether a label names each block, by block index; added blocks have
    /// none.
    labeled:            ArenaVec<'s, bool>,
    /// Whether the floating environment is observable; see
    /// [`Draft::keeps_floating_environment`].
    strict_floats:      bool,
    /// Whether a signaling comparison may raise an exception the program
    /// did not; see [`Draft::raises_where_moved`].
    trapping_compares:  bool,
    /// The constants [`Draft::queue_constant`] made that are not in the
    /// entry block yet, each with the position in the block's list it goes
    /// before.
    queued_constants:   ArenaVec<'s, (usize, Inst)>,
    /// While constants are queued: how many added constants the entry
    /// block's list starts with.
    queued_run:         usize,
}

/// A block of a draft.
#[derive(Clone, Debug)]
pub(super) struct DraftBlock<'s> {
    /// Whether the block is still part of the function.
    pub(super) alive:         bool,
    /// The block's parameters that remain.
    pub(super) params:        ArenaVec<'s, Value>,
    /// The instructions before the terminator, in program order.
    pub(super) insts:         ArenaVec<'s, Inst>,
    pub(super) term:          Term<'s>,
    /// The debug location of the terminator, if it has one.
    pub(super) term_location: Option<DebugLoc>,
}

/// A terminator with its edges.
#[derive(Clone, Debug)]
pub(super) enum Term<'s> {
    Jump(Edge<'s>),
    Brif {
        cond:      Value,
        then:      Edge<'s>,
        otherwise: Edge<'s>,
    },
    Switch {
        value:   Value,
        default: Edge<'s>,
        /// Each case's constant bits and edge, in order.
        cases:   ArenaVec<'s, (u128, Edge<'s>)>,
    },
    Return(Option<Value>),
    /// An `indirect_br` and its listed edges, which no pass redirects.
    IndirectBr {
        addr:  Value,
        dests: ArenaVec<'s, Edge<'s>>,
    },
    Unreachable,
    /// A `try` after the block's last instruction, a call that may
    /// unwind: the normal edge, taken when it returns, and the unwind edge
    /// to a landing block. No pass redirects the unwind edge or puts an
    /// instruction after the call.
    Try {
        normal: Edge<'s>,
        unwind: Edge<'s>,
    },
    /// A `resume` of the exception object.
    Resume(Value),
}

/// A branch edge: a target and the arguments for its parameters.
#[derive(Clone, Debug)]
pub(super) struct Edge<'s> {
    pub(super) target: Block,
    pub(super) args:   ArenaVec<'s, Value>,
}

/// A value known at compile time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(
    variant_size_differences,
    reason = "A constant is a pair of words at most; boxing the bits would cost more."
)]
pub(super) enum Constant {
    /// An integer of the type; the bits are masked to its width.
    Int(Type, u128),
    /// The poison of the type.
    Poison(Type),
}

impl<'b, 's> Draft<'b, 's> {
    /// Lifts a verified body. Panics if a block has no terminator.
    pub(super) fn lift(body: &'b Body<'b>, scratch: &'s Bump) -> Self {
        let mut blocks = ArenaVec::with_capacity_in(body.block_count(), scratch);
        for block in body.blocks() {
            let terminator = body
                .terminator(block)
                .expect("the optimizer takes verified IR, whose blocks end in terminators");
            let insts = body.block_insts(block);
            let mut params = ArenaVec::with_capacity_in(body.block_params(block).len(), scratch);
            params.extend_from_slice(body.block_params(block));
            let mut kept = ArenaVec::with_capacity_in(insts.len() - 1, scratch);
            kept.extend_from_slice(&insts[..insts.len() - 1]);
            blocks.push(DraftBlock {
                alive: true,
                params,
                insts: kept,
                term: lift_terminator(body, terminator, scratch),
                term_location: body.inst_location(terminator),
            });
        }
        let mut replacements = ArenaVec::with_capacity_in(body.value_count(), scratch);
        replacements.extend((0..body.value_count()).map(Value::new));
        let mut folded = ArenaVec::with_capacity_in(body.inst_count(), scratch);
        folded.resize(body.inst_count(), None);
        let mut removed = ArenaVec::with_capacity_in(body.inst_count(), scratch);
        removed.resize(body.inst_count(), false);
        let mut edited = ArenaVec::with_capacity_in(body.inst_count(), scratch);
        edited.resize(body.inst_count(), None);
        let mut call_args = ArenaVec::with_capacity_in(body.inst_count(), scratch);
        call_args.resize(body.inst_count(), None);
        let mut removed_slots = ArenaVec::with_capacity_in(body.stack_slot_count(), scratch);
        removed_slots.resize(body.stack_slot_count(), false);
        let labels = scratch.alloc_slice_fill_iter(body.labels().map(|(_, block)| block));
        let mut labeled = ArenaVec::with_capacity_in(body.block_count(), scratch);
        labeled.resize(body.block_count(), false);
        for &block in &*labels {
            labeled[block.index()] = true;
        }
        Self {
            body,
            scratch,
            blocks,
            replacements,
            folded,
            removed,
            edited,
            added_values: ArenaVec::new_in(scratch),
            added_insts: ArenaVec::new_in(scratch),
            removed_slots,
            call_args,
            locations: {
                let mut locations = ArenaVec::new_in(scratch);
                if body.has_locations() {
                    locations.reserve(body.inst_count());
                    for index in 0..body.inst_count() {
                        locations.push(body.inst_location(Inst::new(index)));
                    }
                }
                locations
            },
            inlined_locations: ArenaVec::new_in(scratch),
            variables: {
                let mut variables = ArenaVec::new_in(scratch);
                variables.extend_from_slice(body.declared_variables());
                variables
            },
            call_diagnostics: {
                let mut ids = ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, scratch);
                for block in body.blocks() {
                    for &inst in body.block_insts(block) {
                        if let Some(id) = body.call_diagnostic(inst) {
                            _ = ids.insert(inst, id);
                        }
                    }
                }
                ids
            },
            added_slots: ArenaVec::new_in(scratch),
            slot_scopes: {
                let mut scopes = ArenaVec::with_capacity_in(body.stack_slot_count(), scratch);
                scopes.extend(body.stack_slots().map(|(slot, _)| body.slot_scope(slot)));
                scopes
            },
            scope_extent: body.scope_extent(),
            constant_bits: {
                let mut bits = ArenaVec::new_in(scratch);
                bits.resize(body.inst_count(), None);
                bits
            },
            labels,
            labeled,
            strict_floats: true,
            trapping_compares: true,
            queued_constants: ArenaVec::new_in(scratch),
            queued_run: 0,
        }
    }

    /// Takes the floating rules of `module`: whether the floating
    /// environment is observable (`Module::floating_environment_access`)
    /// and whether its signaling comparisons may trap
    /// (`Module::signaling_compares_trap`). A new draft takes both to hold,
    /// and the pipeline says otherwise for a module where they do not.
    pub(super) const fn adopt_floating_rules(&mut self, module: &crate::ir::Module<'_>) {
        self.strict_floats = module.floating_environment_access();
        self.trapping_compares = module.signaling_compares_trap();
    }

    /// Whether running `data` where the program did not would raise an
    /// exception it did not: what [`Draft::keeps_floating_environment`]
    /// pins, and, while traps are kept, a signaling comparison, which
    /// raises the invalid exception for a quiet NaN. `licm` hoists no such
    /// instruction out of a loop that may not run, and `simplify-cfg` does
    /// not evaluate one on a path that skipped it. A signaling comparison
    /// may still be removed when unused, decided from constant operands or
    /// merged with an equal one, as GCC does under its default
    /// `-ftrapping-math` without `FENV_ACCESS`: those lose an exception at
    /// most, which the program cannot count on there.
    /// C99: §7.6.1 paragraph 2, p. 187; PDF p. 199; §F.8.1, p. 461; PDF
    /// p. 473; GNU extension: GCC manual, "Optimize Options"
    /// (`-ftrapping-math`).
    pub(super) fn raises_where_moved(&self, data: &InstData) -> bool {
        self.keeps_floating_environment(data)
            || self.trapping_compares
                && matches!(
                    *data,
                    InstData::FloatCompare { flags, .. } if flags.contains(InstFlags::SIGNALING)
                )
    }

    /// Whether the passes must leave `data` where and as often as the
    /// program runs it, because the floating environment is observable and
    /// the instruction raises floating exceptions or rounds by the dynamic
    /// rounding mode: a floating comparison (invalid, for a NaN), floating
    /// arithmetic, and a conversion from or to a floating type. Removing
    /// one loses its flags, running one on another path adds them, and two
    /// equal ones around a change of rounding mode differ. Negation and
    /// `bitcast` only move bits.
    /// C99: §7.6 paragraph 5, p. 187; PDF p. 199; §F.8.1, p. 461; PDF p. 473.
    pub(super) fn keeps_floating_environment(&self, data: &InstData) -> bool {
        self.strict_floats
            && match *data {
                | InstData::FloatCompare { .. } => true,
                | InstData::Binary { ty, .. } => ty.is_float(),
                | InstData::Unary { opcode, ty, arg } =>
                    !matches!(opcode, Opcode::Fneg | Opcode::Bitcast)
                        && (ty.is_float() || self.value_type(arg).is_float()),
                | _ => false,
            }
    }

    /// Whether `guard`, the condition of the branch that ends `block`, is
    /// the result of a signaling comparison that raises the invalid
    /// exception whenever one of `operands` is a NaN: it compares each of
    /// them that is not a constant number. A signaling comparison of
    /// `operands` placed at the end of `block` then raises nothing new, so
    /// it may run where the program skipped it, as GCC's
    /// `combine_comparisons` lets `x < y && x > y` become one comparison
    /// under `-ftrapping-math`; `x < 0.24 || x > 0.26` becomes a select.
    ///
    /// That holds only while nothing between the guard and the end of the
    /// block can clear or read the flags or enable traps: the guard is in
    /// `block`, and no call, inline assembly, intrinsic or other effect
    /// but a load or store follows it there. `feclearexcept` between the
    /// two would otherwise see an exception the program never raised after
    /// it.
    pub(super) fn signals_for(&self, guard: Value, block: Block, operands: [Value; 2]) -> bool {
        let ValueDef::Result(inst) = self.value_def(self.resolve(guard)) else {
            return false;
        };
        if self.is_removed(inst) || self.inst_constant(inst).is_some() {
            return false;
        }
        let insts = &self.block(block).insts;
        let Some(position) = insts.iter().position(|&other| other == inst) else {
            return false;
        };
        let barrier = insts[position + 1..].iter().any(|&other| {
            !self.is_removed(other)
                && self.inst_constant(other).is_none()
                && !matches!(
                    self.inst(other),
                    InstData::Load { .. } | InstData::Store { .. }
                )
                && super::dce::has_side_effects(self.inst(other))
        });
        if barrier {
            return false;
        }
        let InstData::FloatCompare { flags, args, .. } = *self.inst(inst) else {
            return false;
        };
        let compared = args.map(|value| self.resolve(value));
        flags.contains(InstFlags::SIGNALING)
            && operands.iter().all(|&value| {
                compared.contains(&self.resolve(value))
                    || super::combine::compare::is_number(self, value)
            })
    }

    // Values

    /// The value that uses of `value` now refer to.
    pub(super) fn resolve(&self, mut value: Value) -> Value {
        // Replacements may point at new values; the bound catches cycles.
        for _ in 0..=self.replacements.len() {
            let next = self.replacements[value.index()];
            if next == value {
                return value;
            }
            value = next;
        }
        panic!("the replacements of value {value} form a cycle")
    }

    /// Redirects every use of `from` to `to`, either of which may be an added
    /// value. `to` must dominate the uses of `from`.
    pub(super) fn replace(&mut self, from: Value, to: Value) {
        let from = self.resolve(from);
        let to = self.resolve(to);
        if from != to {
            self.replacements[from.index()] = to;
        }
    }

    /// How many values the draft has: the body's, then the added ones.
    pub(super) fn value_count(&self) -> usize {
        self.body.value_count() + self.added_values.len()
    }

    pub(super) fn value_type(&self, value: Value) -> Type {
        self.value_data(value).ty
    }

    /// Where a value is defined. An added parameter records the position it
    /// was added at, which later edits to the block's parameters may change.
    pub(super) fn value_def(&self, value: Value) -> ValueDef {
        self.value_data(value).def
    }

    fn value_data(&self, value: Value) -> ValueData {
        match value.index().checked_sub(self.body.value_count()) {
            | Some(added) => self.added_values[added],
            | None => ValueData {
                ty:  self.body.value_type(value),
                def: self.body.value_def(value),
            },
        }
    }

    /// Appends a parameter of type `ty` to `block` and returns it. The pass
    /// must append a matching argument to every edge into the block.
    pub(super) fn add_block_param(&mut self, block: Block, ty: Type) -> Value {
        let index = u32::try_from(self.block(block).params.len())
            .expect("a block has fewer than 2^32 parameters");
        let value = self.add_value(ValueData {
            ty,
            def: ValueDef::Param(block, index),
        });
        self.block_mut(block).params.push(value);
        value
    }

    /// Adds an instruction defining `constant` to the entry block, after the
    /// constants added before it and ahead of the original instructions, and
    /// returns its result, which dominates every block.
    pub(super) fn add_constant(&mut self, constant: Constant) -> Value {
        self.place_queued_constants();
        let (inst, value) = self.new_constant(constant);
        let position = self.leading_constants();
        self.blocks[Self::entry().index()]
            .insts
            .insert(position, inst);
        value
    }

    /// How many added constants the entry block starts with, which is where
    /// [`Draft::add_constant`] puts the next one.
    pub(super) fn leading_constants(&self) -> usize {
        debug_assert!(
            self.queued_constants.is_empty(),
            "queued constants are placed first"
        );
        let entry = &self.blocks[Self::entry().index()].insts;
        entry
            .iter()
            .position(|&inst| !self.is_added_constant(inst))
            .unwrap_or(entry.len())
    }

    /// Whether a pass added `inst` and it defines a constant, as the
    /// instructions [`Draft::add_constant`] adds do.
    fn is_added_constant(&self, inst: Inst) -> bool {
        inst.index() >= self.body.inst_count() && self.folded[inst.index()].is_some()
    }

    /// [`Draft::add_constant`] for a pass that may add a constant for every
    /// instruction it rewrites: the constant is made now and goes into the
    /// entry block's list with the others when
    /// [`Draft::place_queued_constants`] is called, where `add_constant`
    /// would have put it. Inserting each at once moves the rest of the list
    /// every time.
    ///
    /// Until then the entry block's list lacks the queued constants. The
    /// pass must not rewrite an added constant or insert an instruction
    /// among the added constants the list starts with, and must place the
    /// queue before it returns; [`Draft::sweep`] and `add_constant` place it
    /// too.
    pub(super) fn queue_constant(&mut self, constant: Constant) -> Value {
        if self.queued_constants.is_empty() {
            self.queued_run = self.leading_constants();
        }
        let (inst, value) = self.new_constant(constant);
        self.queued_constants.push((self.queued_run, inst));
        value
    }

    /// Puts the queued constants into the entry block's list.
    pub(super) fn place_queued_constants(&mut self) {
        if self.queued_constants.is_empty() {
            return;
        }
        let old = &self.blocks[Self::entry().index()].insts;
        let mut insts =
            ArenaVec::with_capacity_in(old.len() + self.queued_constants.len(), self.scratch);
        let mut queued = self.queued_constants.iter().peekable();
        for (position, &inst) in old.iter().enumerate() {
            while let Some(&(_, constant)) = queued.next_if(|&&(before, _)| before == position) {
                insts.push(constant);
            }
            insts.push(inst);
        }
        insts.extend(queued.map(|&(_, constant)| constant));
        self.blocks[Self::entry().index()].insts = insts;
        self.queued_constants.clear();
    }

    /// Counts the added constants that follow the ones the entry block's
    /// list starts with, after an instruction was folded: a queued constant
    /// goes behind them, as [`Draft::add_constant`] would put it.
    fn extend_queued_run(&mut self) {
        let entry = &self.blocks[Self::entry().index()].insts;
        while entry
            .get(self.queued_run)
            .is_some_and(|&inst| self.is_added_constant(inst))
        {
            self.queued_run += 1;
        }
    }

    /// Makes the instruction [`Draft::add_constant`] would add, without
    /// putting it into the entry block: the pass places it itself, where
    /// `add_constant` would have. For a pass that adds so many instructions
    /// that inserting each into a block's list would cost the block's length
    /// every time.
    pub(super) fn new_constant(&mut self, constant: Constant) -> (Inst, Value) {
        let ty = match constant {
            | Constant::Int(ty, _) | Constant::Poison(ty) => ty,
        };
        let (inst, result) = self.new_inst(
            InstData::Nullary {
                opcode: Opcode::Poison,
                ty,
            },
            Some(ty),
        );
        self.folded[inst.index()] = Some(constant);
        (inst, result.expect("a constant defines a value"))
    }

    /// Makes the instruction [`Draft::add_inst`] would add, with the debug
    /// location `location`, without putting it into a block: the pass places
    /// it itself. `add_inst` gives an instruction the location of the one it
    /// is placed before, or of the terminator at the end of a block.
    pub(super) fn new_unplaced_inst(
        &mut self,
        data: InstData,
        result_type: Option<Type>,
        location: Option<DebugLoc>,
    ) -> (Inst, Option<Value>) {
        let (inst, result) = self.new_inst(data, result_type);
        if !self.locations.is_empty() {
            self.set_location(inst, location);
        }
        (inst, result)
    }

    fn add_value(&mut self, data: ValueData) -> Value {
        let value = Value::new(self.value_count());
        self.added_values.push(data);
        self.replacements.push(value);
        value
    }

    /// The constant a value is, if it is the result of an integer constant or
    /// of an instruction folded to one, or poison. Floats are not tracked.
    pub(super) fn constant(&self, value: Value) -> Option<Constant> {
        match self.value_def(self.resolve(value)) {
            | ValueDef::Result(inst) => self.inst_constant(inst),
            | ValueDef::Param(..) => None,
        }
    }

    /// The constant an instruction defines, as written or as folded.
    pub(super) fn inst_constant(&self, inst: Inst) -> Option<Constant> {
        if let Some(constant) = self.folded[inst.index()] {
            return Some(constant);
        }
        match *self.inst(inst) {
            | InstData::Const {
                opcode: Opcode::Iconst,
                ty,
                ..
            }
            | InstData::WideConst {
                opcode: Opcode::Iconst,
                ty,
                ..
            } => self
                .const_bits(inst)
                .map(|bits| Constant::Int(ty, bits & ty.mask())),
            | InstData::Nullary {
                opcode: Opcode::Poison,
                ty,
            } => Some(Constant::Poison(ty)),
            | _ => None,
        }
    }

    /// Makes `inst`, which must define a value of the constant's type, define
    /// the constant instead. The result value stays.
    pub(super) fn set_constant(&mut self, inst: Inst, constant: Constant) {
        self.folded[inst.index()] = Some(constant);
        if !self.queued_constants.is_empty() {
            self.extend_queued_run();
        }
    }

    // Instructions

    /// The current record, including general rewrites and added instructions.
    /// For a folded instruction use [`Draft::inst_constant`] first.
    pub(super) fn inst(&self, inst: Inst) -> &InstData {
        self.edited[inst.index()]
            .as_ref()
            .unwrap_or_else(|| self.body.inst(inst))
    }

    /// Inserts a general non-terminator at `position`. Calls need their
    /// signature's result type; pass `None` for instructions without a result.
    /// Pool handles in `data` refer to the original body. Use `set_call_args`
    /// for new call operand lists, and `add_constant` for new wide integers.
    pub(super) fn add_inst(
        &mut self,
        block: Block,
        position: usize,
        data: InstData,
        result_type: Option<Type>,
    ) -> Option<Value> {
        debug_assert!(
            self.queued_constants.is_empty()
                || block != Self::entry()
                || position >= self.queued_run,
            "an instruction is not inserted among the constants while some are queued"
        );
        let (inst, result) = self.new_inst(data, result_type);
        if !self.locations.is_empty() {
            let next = self.block(block).insts.get(position).copied();
            let location = next.map_or(self.block(block).term_location, |next| self.location(next));
            self.set_location(inst, location);
        }
        self.block_mut(block).insts.insert(position, inst);
        result
    }

    /// The location of an instruction copied from a callee, whose location
    /// there is `callee`, for the call at `call`. An instruction of a call
    /// without a location, as compiler-generated calls are, has none: its
    /// scope could not lead back to this function.
    pub(super) fn inlined_location(
        &mut self,
        callee: Option<DebugLoc>,
        call: Option<DebugLoc>,
    ) -> Option<DebugLoc> {
        let index = self.inlined_locations.len();
        self.inlined_locations.push((callee?, call?));
        Some(DebugLoc::new(PROVISIONAL_LOCATIONS + index))
    }

    /// The final ids of the provisional locations, by provisional index.
    pub(super) fn resolve_inlined_locations(
        &self,
        debug: &mut DebugInfo<'_>,
    ) -> ArenaVec<'s, Option<DebugLoc>> {
        let mut resolved: ArenaVec<'s, Option<DebugLoc>> =
            ArenaVec::with_capacity_in(self.inlined_locations.len(), self.scratch);
        for &(callee, call) in &self.inlined_locations {
            // A provisional call location comes from an earlier expansion.
            let call = if call.index() >= PROVISIONAL_LOCATIONS {
                resolved[call.index() - PROVISIONAL_LOCATIONS]
            } else {
                Some(call)
            };
            resolved.push(call.and_then(|call| debug.inlined(callee, call)));
        }
        resolved
    }

    /// Records where a variable of an inlined callee lives in this copy of
    /// its body.
    pub(super) fn add_variable(&mut self, variable: DeclaredVariable) {
        self.variables.push(variable);
    }

    /// Where the function keeps its described variables.
    pub(super) fn variables(&self) -> &[DeclaredVariable] {
        &self.variables
    }

    /// The debug location of `inst`, if it has one.
    pub(super) fn location(&self, inst: Inst) -> Option<DebugLoc> {
        self.locations.get(inst.index()).copied().flatten()
    }

    /// Gives `inst` the debug location `location`.
    pub(super) fn set_location(&mut self, inst: Inst, location: Option<DebugLoc>) {
        if inst.index() >= self.locations.len() {
            if location.is_none() {
                return;
            }
            self.locations.resize(inst.index() + 1, None);
        }
        self.locations[inst.index()] = location;
    }

    /// Rewrites a non-terminator while preserving its result and type.
    /// Clears a previous fold and any owned call operand list.
    pub(super) fn replace_inst(&mut self, inst: Inst, data: InstData) {
        assert!(!data.is_terminator(), "terminators belong in Term");
        debug_assert!(
            self.queued_constants.is_empty() || !self.is_added_constant(inst),
            "an added constant is not rewritten while constants are queued"
        );
        self.edited[inst.index()] = Some(data);
        self.folded[inst.index()] = None;
        self.call_args[inst.index()] = None;
        self.constant_bits[inst.index()] = None;
    }

    /// Moves an instruction without changing its result identity. Its operands
    /// must dominate the new position, which must dominate all its uses.
    pub(super) fn move_inst(&mut self, inst: Inst, from: Block, to: Block) {
        let position = self
            .block(from)
            .insts
            .iter()
            .position(|&id| id == inst)
            .expect("the source block contains the instruction");
        _ = self.block_mut(from).insts.remove(position);
        self.block_mut(to).insts.push(inst);
        if from != to {
            self.set_location(inst, None);
        }
    }

    /// Copies call or atomic variable-length operands into the draft's arena.
    pub(super) fn set_call_args(&mut self, inst: Inst, args: &[Value]) {
        assert!(
            matches!(
                self.inst(inst),
                InstData::Atomic { .. }
                    | InstData::Call { .. }
                    | InstData::CallIndirect { .. }
                    | InstData::InlineAsm { .. }
                    | InstData::Intrinsic { .. }
            ),
            "owned operand lists belong only to calls, inline assembly, intrinsics and atomics"
        );
        self.call_args[inst.index()] = Some(self.scratch.alloc_slice_copy(args));
    }

    pub(super) fn call_diagnostic(&self, inst: Inst) -> Option<u32> {
        self.call_diagnostics.get(&inst).copied()
    }

    pub(super) fn set_call_diagnostic(&mut self, inst: Inst, diagnostic: u32) {
        _ = self.call_diagnostics.insert(inst, diagnostic);
    }

    pub(super) fn call_operands(&self, inst: Inst, list: crate::ir::ValueList) -> &[Value] {
        self.call_args[inst.index()].unwrap_or_else(|| self.body.value_list(list))
    }

    fn new_inst(&mut self, data: InstData, result_type: Option<Type>) -> (Inst, Option<Value>) {
        assert!(!data.is_terminator(), "terminators belong in Term");
        let inst = Inst::new(self.inst_count());
        let result = result_type.map(|ty| {
            self.add_value(ValueData {
                ty,
                def: ValueDef::Result(inst),
            })
        });
        self.added_insts.push(result);
        self.folded.push(None);
        self.removed.push(false);
        self.edited.push(Some(data));
        self.call_args.push(None);
        self.constant_bits.push(None);
        (inst, result)
    }

    /// Owns a foreign constant's bits independently of its pool handle.
    pub(super) fn set_const_bits(&mut self, inst: Inst, bits: u128) {
        self.constant_bits[inst.index()] = Some(bits);
    }

    pub(super) fn const_bits(&self, inst: Inst) -> Option<u128> {
        self.constant_bits[inst.index()].or_else(|| self.body.const_bits(self.inst(inst)))
    }

    /// Adds an independent frame object for one inlined call site.
    pub(super) fn add_stack_slot(&mut self, data: StackSlotData) -> StackSlot {
        let slot = StackSlot::new(self.stack_slot_count());
        self.added_slots.push(data);
        self.slot_scopes.push(SlotScope::TEMPORARY);
        self.removed_slots.push(false);
        slot
    }

    /// Adds a copy of each stack slot of `body` for one inlined call site,
    /// in order. The copies' scopes are numbered after this body's and are
    /// one level deeper ([`SlotScope::inlined`]).
    pub(super) fn add_inlined_slots(&mut self, body: &Body<'_>) -> ArenaVec<'s, StackSlot> {
        let extent = self.scope_extent;
        self.scope_extent += body.scope_extent();
        let mut slots = ArenaVec::with_capacity_in(body.stack_slot_count(), self.scratch);
        for (slot, data) in body.stack_slots() {
            let copy = self.add_stack_slot(data);
            self.slot_scopes[copy.index()] = body.slot_scope(slot).inlined(extent);
            slots.push(copy);
        }
        slots
    }

    /// How many scopes the slots' scopes number.
    pub(super) const fn scope_extent(&self) -> u32 {
        self.scope_extent
    }

    /// Where the object in `slot` is in scope.
    pub(super) fn slot_scope(&self, slot: StackSlot) -> SlotScope {
        self.slot_scopes[slot.index()]
    }

    pub(super) fn stack_slot_count(&self) -> usize {
        self.body.stack_slot_count() + self.added_slots.len()
    }

    pub(super) fn stack_slot(&self, slot: StackSlot) -> StackSlotData {
        match slot.index().checked_sub(self.body.stack_slot_count()) {
            | Some(index) => self.added_slots[index],
            | None => self.body.stack_slot(slot),
        }
    }

    /// Gives `inst`, a `Binary` instruction, the flags `flags`. Passes only
    /// weaken flags, which makes the result poison in fewer cases.
    pub(super) fn set_flags(&mut self, inst: Inst, flags: InstFlags) {
        let InstData::Binary {
            opcode, ty, args, ..
        } = *self.inst(inst)
        else {
            panic!("only a binary instruction has flags a pass may change");
        };
        self.edited[inst.index()] = Some(InstData::Binary {
            opcode,
            ty,
            flags,
            args,
        });
    }

    pub(super) fn inst_result(&self, inst: Inst) -> Option<Value> {
        match inst.index().checked_sub(self.body.inst_count()) {
            | Some(added) => self.added_insts[added],
            | None => self.body.inst_result(inst),
        }
    }

    /// How many instructions the draft has: the body's, then the added ones.
    pub(super) fn inst_count(&self) -> usize {
        self.body.inst_count() + self.added_insts.len()
    }

    /// Calls `visit` with each value the instruction uses, after
    /// replacement. A folded instruction, an added one included, uses
    /// nothing.
    pub(super) fn for_each_operand(&self, inst: Inst, mut visit: impl FnMut(Value)) {
        if self.folded[inst.index()].is_none() {
            let mut operand = |value| visit(self.resolve(value));
            match *self.inst(inst) {
                | InstData::Binary { args, .. }
                | InstData::IntCompare { args, .. }
                | InstData::FloatCompare { args, .. }
                | InstData::Store { args, .. } => args.into_iter().for_each(operand),
                | InstData::Select { args, .. }
                | InstData::MemoryRange { args, .. }
                | InstData::Apply { args } => args.into_iter().for_each(operand),
                | InstData::Unary { arg, .. }
                | InstData::VaArgAggregate { list: arg, .. }
                | InstData::DynAlloca { size: arg, .. }
                | InstData::ObjectSize { ptr: arg, .. }
                | InstData::IsConstant { arg } => operand(arg),
                | InstData::Load { addr, .. } => operand(addr),
                | InstData::Atomic { args, .. }
                | InstData::Call { args, .. }
                | InstData::CallIndirect { args, .. }
                | InstData::InlineAsm { args, .. }
                | InstData::Intrinsic { args, .. } => self
                    .call_operands(inst, args)
                    .iter()
                    .copied()
                    .for_each(operand),
                | _ => {},
            }
        }
    }

    /// Marks an instruction for removal by [`Draft::sweep`]. The pass must
    /// have redirected or dropped every use of its result.
    pub(super) fn remove_inst(&mut self, inst: Inst) {
        self.removed[inst.index()] = true;
    }

    pub(super) fn is_removed(&self, inst: Inst) -> bool {
        self.removed[inst.index()]
    }

    /// Drops the instructions marked for removal from their blocks.
    pub(super) fn sweep(&mut self) {
        self.place_queued_constants();
        let removed = &self.removed;
        for block in &mut self.blocks {
            block.insts.retain(|inst| !removed[inst.index()]);
        }
    }

    // Stack slots

    /// Drops a stack slot from the function. The pass must have removed every
    /// `stack_addr` of it.
    pub(super) fn remove_stack_slot(&mut self, slot: StackSlot) {
        self.removed_slots[slot.index()] = true;
    }

    pub(super) fn is_stack_slot_removed(&self, slot: StackSlot) -> bool {
        self.removed_slots[slot.index()]
    }

    // Blocks

    pub(super) fn block(&self, block: Block) -> &DraftBlock<'s> {
        &self.blocks[block.index()]
    }

    pub(super) fn block_mut(&mut self, block: Block) -> &mut DraftBlock<'s> {
        &mut self.blocks[block.index()]
    }

    pub(super) fn entry() -> Block {
        Block::new(0)
    }

    /// Whether a label names `block`, so its identity must survive.
    pub(super) fn is_labeled(&self, block: Block) -> bool {
        self.labeled.get(block.index()).copied().unwrap_or(false)
    }

    /// The block each label names, in label order.
    pub(super) fn labels(&self) -> &[Block] {
        self.labels
    }

    /// Takes an unreachable block out of the function: removes it, or, for a
    /// labeled block, whose address must stay valid, empties it to an
    /// `unreachable` stub. Nothing reaches it, so no `indirect_br` lists it
    /// on an executed path and the stub never runs. Returns whether the block
    /// changed.
    pub(super) fn retire_block(&mut self, block: Block) -> bool {
        let labeled = self.is_labeled(block);
        let data = self.block_mut(block);
        if !labeled {
            let changed = data.alive;
            data.alive = false;
            return changed;
        }
        if data.insts.is_empty() && matches!(data.term, Term::Unreachable) {
            return false;
        }
        data.insts.clear();
        data.term = Term::Unreachable;
        true
    }

    /// Appends an empty block that ends in `unreachable`; lowering lays it
    /// out after the body's blocks. The pass gives it a terminator and the
    /// edges into it.
    pub(super) fn add_block(&mut self) -> Block {
        let block = Block::new(self.blocks.len());
        self.labeled.push(false);
        self.blocks.push(DraftBlock {
            alive:         true,
            params:        ArenaVec::new_in(self.scratch),
            insts:         ArenaVec::new_in(self.scratch),
            term:          Term::Unreachable,
            term_location: None,
        });
        block
    }

    /// How many blocks the draft has had, retired ones among them: the
    /// index of the block [`Self::add_block`] appends next.
    pub(super) fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// The blocks still part of the function, in layout order.
    pub(super) fn alive_blocks(&self) -> impl Iterator<Item = Block> {
        self.blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| block.alive)
            .map(|(index, _)| Block::new(index))
    }

    /// The blocks from the `first` on that are still part of the function, in
    /// layout order.
    pub(super) fn alive_blocks_from(&self, first: usize) -> impl Iterator<Item = Block> {
        self.blocks
            .iter()
            .enumerate()
            .skip(first)
            .filter(|(_, block)| block.alive)
            .map(|(index, _)| Block::new(index))
    }

    /// The call a block's `try` guards: the last instruction before it, if
    /// the block ends in `try` and that instruction is a call still there.
    pub(super) fn guarded_call(&self, block: Block) -> Option<Inst> {
        let data = self.block(block);
        if !matches!(data.term, Term::Try { .. }) {
            return None;
        }
        data.insts
            .iter()
            .rev()
            .copied()
            .find(|&inst| !self.is_removed(inst))
            .filter(|&inst| {
                matches!(
                    self.inst(inst),
                    InstData::Call { .. } | InstData::CallIndirect { .. }
                )
            })
    }

    /// Whether `block` is a landing block: whether its first instruction
    /// is `landing_pad`.
    pub(super) fn is_landing(&self, block: Block) -> bool {
        self.block(block)
            .insts
            .iter()
            .find(|&&inst| !self.is_removed(inst))
            .is_some_and(|&inst| matches!(self.inst(inst), InstData::LandingPad))
    }

    /// Whether two edges go to one block with the same arguments, after
    /// replacement.
    pub(super) fn same_edge(&self, a: &Edge<'_>, b: &Edge<'_>) -> bool {
        a.target == b.target
            && a.args.len() == b.args.len()
            && a.args
                .iter()
                .zip(&b.args)
                .all(|(&x, &y)| self.resolve(x) == self.resolve(y))
    }
}

impl<'s> Term<'s> {
    /// The terminator's edges: a `brif`'s in order, a `switch`'s default and
    /// then its cases, an `indirect_br`'s listed edges, or a `try`'s normal
    /// edge and then its unwind edge.
    pub(super) fn edges(&self) -> impl Iterator<Item = &Edge<'s>> {
        type Cases<'a, 's> = &'a [(u128, Edge<'s>)];
        type Listed<'a, 's> = &'a [Edge<'s>];
        let (first, second, rest, listed): (
            Option<&Edge<'s>>,
            Option<&Edge<'s>>,
            Cases<'_, 's>,
            Listed<'_, 's>,
        ) = match self {
            | Self::Jump(edge) => (Some(edge), None, &[], &[]),
            | Self::Brif {
                then, otherwise, ..
            } => (Some(then), Some(otherwise), &[], &[]),
            | Self::Switch { default, cases, .. } => (Some(default), None, cases, &[]),
            | Self::IndirectBr { dests, .. } => (None, None, &[], dests),
            | Self::Try { normal, unwind } => (Some(normal), Some(unwind), &[], &[]),
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) => (None, None, &[], &[]),
        };
        first
            .into_iter()
            .chain(second)
            .chain(rest.iter().map(|(_, edge)| edge))
            .chain(listed)
    }

    /// The edge at `index` in [`Term::edges`] order, in constant time: a
    /// large `switch` would otherwise make every lookup linear.
    pub(super) fn edge(&self, index: usize) -> Option<&Edge<'s>> {
        match self {
            | Self::Jump(edge) => (index == 0).then_some(edge),
            | Self::Brif {
                then, otherwise, ..
            } => [then, otherwise].get(index).copied(),
            | Self::Switch { default, cases, .. } => match index.checked_sub(1) {
                | None => Some(default),
                | Some(case) => cases.get(case).map(|(_, edge)| edge),
            },
            | Self::IndirectBr { dests, .. } => dests.get(index),
            | Self::Try { normal, unwind } => [normal, unwind].get(index).copied(),
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) => None,
        }
    }

    /// Like [`Term::edge`], mutably.
    pub(super) fn edge_mut(&mut self, index: usize) -> Option<&mut Edge<'s>> {
        match self {
            | Self::Jump(edge) => (index == 0).then_some(edge),
            | Self::Brif {
                then, otherwise, ..
            } => [then, otherwise].into_iter().nth(index),
            | Self::Switch { default, cases, .. } => match index.checked_sub(1) {
                | None => Some(default),
                | Some(case) => cases.get_mut(case).map(|(_, edge)| edge),
            },
            | Self::IndirectBr { dests, .. } => dests.get_mut(index),
            | Self::Try { normal, unwind } => [normal, unwind].into_iter().nth(index),
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) => None,
        }
    }

    /// Like [`Term::edges`], mutably.
    pub(super) fn edges_mut(&mut self) -> impl Iterator<Item = &mut Edge<'s>> {
        type Cases<'a, 's> = &'a mut [(u128, Edge<'s>)];
        type Listed<'a, 's> = &'a mut [Edge<'s>];
        let (first, second, rest, listed): (
            Option<&mut Edge<'s>>,
            Option<&mut Edge<'s>>,
            Cases<'_, 's>,
            Listed<'_, 's>,
        ) = match self {
            | Self::Jump(edge) => (Some(edge), None, &mut [], &mut []),
            | Self::Brif {
                then, otherwise, ..
            } => (Some(then), Some(otherwise), &mut [], &mut []),
            | Self::Switch { default, cases, .. } => (Some(default), None, cases, &mut []),
            | Self::IndirectBr { dests, .. } => (None, None, &mut [], dests),
            | Self::Try { normal, unwind } => (Some(normal), Some(unwind), &mut [], &mut []),
            | Self::Return(_) | Self::Unreachable | Self::Resume(_) =>
                (None, None, &mut [], &mut []),
        };
        first
            .into_iter()
            .chain(second)
            .chain(rest.iter_mut().map(|(_, edge)| edge))
            .chain(listed.iter_mut())
    }

    /// Calls `visit` with the values the terminator uses that are not edge
    /// arguments: a branch condition, a switch value, an indirect branch's
    /// address or a returned value.
    pub(super) fn for_each_control_operand(&self, mut visit: impl FnMut(Value)) {
        match *self {
            | Self::Brif { cond: value, .. }
            | Self::Switch { value, .. }
            | Self::IndirectBr { addr: value, .. }
            | Self::Resume(value)
            | Self::Return(Some(value)) => visit(value),
            | Self::Jump(_) | Self::Return(None) | Self::Unreachable | Self::Try { .. } => {},
        }
    }
}

fn lift_edge<'s>(body: &Body<'_>, call: crate::ir::BlockCall, scratch: &'s Bump) -> Edge<'s> {
    let (target, args) = body.block_call(call);
    let mut copied = ArenaVec::with_capacity_in(args.len(), scratch);
    copied.extend_from_slice(args);
    Edge {
        target,
        args: copied,
    }
}

fn lift_terminator<'s>(body: &Body<'_>, terminator: Inst, scratch: &'s Bump) -> Term<'s> {
    match *body.inst(terminator) {
        | InstData::Jump { dest } => Term::Jump(lift_edge(body, dest, scratch)),
        | InstData::Brif {
            cond,
            dests: [then, otherwise],
        } => Term::Brif {
            cond,
            then: lift_edge(body, then, scratch),
            otherwise: lift_edge(body, otherwise, scratch),
        },
        | InstData::Switch {
            value,
            default,
            cases,
        } => {
            let mut lifted = ArenaVec::new_in(scratch);
            for (bits, dest) in body.switch_cases(cases) {
                lifted.push((bits, lift_edge(body, dest, scratch)));
            }
            Term::Switch {
                value,
                default: lift_edge(body, default, scratch),
                cases: lifted,
            }
        },
        | InstData::Return { value } => Term::Return(value),
        | InstData::IndirectBr { addr, dests } => {
            let mut lifted = ArenaVec::new_in(scratch);
            for dest in body.block_list(dests) {
                lifted.push(lift_edge(body, dest, scratch));
            }
            Term::IndirectBr {
                addr,
                dests: lifted,
            }
        },
        | InstData::Unreachable => Term::Unreachable,
        | InstData::Try {
            dests: [normal, unwind],
        } => Term::Try {
            normal: lift_edge(body, normal, scratch),
            unwind: lift_edge(body, unwind, scratch),
        },
        | InstData::Resume { exception } => Term::Resume(exception),
        | _ => unreachable!("a block's last instruction is a terminator"),
    }
}
