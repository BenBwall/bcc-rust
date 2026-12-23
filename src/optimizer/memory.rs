//! Scoped memory facts for GVN. Read `MemoryFacts::number` first, then the
//! rollback protocol and `AliasCheck`. All storage comes from draft scratch.
//!
//! A generation is the length of the current path's write log, like
//! `EarlyCSE`'s memory counter with an alias refinement: a fact from an older
//! generation survives only if every intervening write is provably disjoint. A
//! full barrier is a write of unknown extent. At a join or loop header GVN logs
//! the writes of every block on a path from the immediate dominator instead,
//! or a full barrier when that region is too large to scan.
//! The scoped table restores overwritten facts as well as removing new ones,
//! and truncates the log on leaving a subtree, so siblings see the same input.
//!
//! Whether a write since a fact's generation may alias a location is not
//! answered by reading the log from there, which would cost its length for
//! every load: [`WriteLog`] keeps, for each kind of write and for each byte
//! of each object written, the last write of it, and the alias rules of
//! [`AliasCheck::may_alias`] say which of those a location has to ask for.
//! Only a load with a fact to check asks, so the index is built when the
//! first one does, and a function without loads keeps no facts at all.
//! This is an IR transformation; no C type-based alias assumptions are used.

use rustc_hash::FxBuildHasher;

use super::{
    addresses::{
        Addresses,
        Origin,
    },
    draft::{
        Constant,
        Draft,
    },
    report::OptimizationReport,
};
use crate::{
    ir::{
        Bits64,
        Block,
        Entity,
        GlobalId,
        GlobalInit,
        Inst,
        InstData,
        InstFlags,
        Module,
        Opcode,
        StackSlot,
        Type,
        Value,
        ValueDef,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
};

/// Available loads and stored values on the current dominator path.
pub(super) struct MemoryFacts<'s, 'm, 'ir> {
    table:   ArenaMap<'s, Key, Available>,
    undo:    ArenaVec<'s, (Key, Option<Available>)>,
    writes:  WriteLog<'s>,
    aliases: AliasCheck<'s, 'm, 'ir>,
    /// Where the addresses of the instructions numbered so far come from.
    /// GVN replaces a value and folds a load only as it numbers them, and an
    /// instruction is numbered after everything its address is computed from,
    /// so what is remembered for a numbered instruction's address stays true.
    origins: Addresses<'s>,
    /// Whether the function has a non-volatile load. Only such a load reads
    /// a fact or the write log, so without one nothing is recorded.
    reads:   bool,
}

impl<'s, 'm, 'ir> MemoryFacts<'s, 'm, 'ir> {
    /// Reuses one non-volatile load, or records the instruction's memory
    /// effect. Every removed load consumes exactly one `allow()` rewrite.
    pub(super) fn number(
        &mut self,
        draft: &mut Draft<'_, '_>,
        inst: Inst,
        report: &mut OptimizationReport,
    ) -> bool {
        if !self.reads {
            return false;
        }
        let data = *draft.inst(inst);
        let write = memory_write(draft, data, |addr| self.origins.origin(draft, addr));
        self.log(write);
        if data.flags().contains(InstFlags::VOLATILE) {
            return false;
        }
        match data {
            | InstData::Load { addr, ty, .. } => {
                let key = Key {
                    addr: draft.resolve(addr),
                    ty,
                };
                let result = draft.inst_result(inst).expect("a load defines a value");
                let location = location(draft, self.origins.origin(draft, key.addr), ty);
                if let Some(bits) = self.aliases.initial_value(location, ty)
                    && report.allow()
                {
                    match ty {
                        | Type::F32 | Type::F64 => draft.replace_inst(
                            inst,
                            InstData::Const {
                                opcode: Opcode::Fconst,
                                ty,
                                bits: Bits64::new(
                                    u64::try_from(bits).expect("the value has at most 64 bits"),
                                ),
                            },
                        ),
                        | _ => draft.set_constant(inst, Constant::Int(ty, bits)),
                    }
                    return true;
                }
                let available = self.table.get(&key).copied().filter(|fact| {
                    !self
                        .writes
                        .written_since(fact.generation, location, &self.aliases)
                });
                if let Some(fact) = available
                    && report.allow()
                {
                    draft.replace(result, fact.value);
                    draft.remove_inst(inst);
                    self.remember(key, draft.resolve(fact.value));
                    return true;
                }
                self.remember(key, result);
            },
            | InstData::Store {
                args: [value, addr],
                ty,
                ..
            } => self.remember(
                Key {
                    addr: draft.resolve(addr),
                    ty,
                },
                draft.resolve(value),
            ),
            | _ => {},
        }
        false
    }

    pub(super) fn scope(&self) -> MemoryScope {
        MemoryScope {
            undo:       self.undo.len(),
            generation: self.writes.len(),
        }
    }

    pub(super) fn restore(&mut self, scope: MemoryScope) {
        while self.undo.len() > scope.undo {
            let (key, previous) = self.undo.pop().expect("the scope has an undo entry");
            if let Some(previous) = previous {
                _ = self.table.insert(key, previous);
            } else {
                _ = self.table.remove(&key);
            }
        }
        self.writes.truncate(scope.generation);
    }

    pub(super) fn barrier(&mut self) {
        self.writes.push(None, &self.aliases);
    }

    fn log(&mut self, write: MemoryWrite) {
        match write {
            | MemoryWrite::None => {},
            | MemoryWrite::At(location) => self.writes.push(Some(location), &self.aliases),
            | MemoryWrite::Unknown => self.barrier(),
        }
    }

    /// Enters a join or loop header: logs every write of `region`, the
    /// blocks on some path from its immediate dominator to it, or a full
    /// barrier when the region is unknown. A fact from the dominator then
    /// survives exactly when no write on any incoming path may alias it.
    pub(super) fn join(&mut self, draft: &Draft<'_, '_>, region: Option<&[Block]>) {
        if !self.reads {
            return;
        }
        let Some(region) = region else {
            self.barrier();
            return;
        };
        for &block in region {
            for &inst in &draft.block(block).insts {
                if !draft.is_removed(inst) {
                    // The region's blocks may be numbered later, when their
                    // addresses may have changed: an origin is remembered
                    // for this scan only, in which the draft stays as it is,
                    // so that a pointer the region steps `n` times is not
                    // followed back from each of its `n` stores.
                    let write = memory_write(draft, *draft.inst(inst), |addr| {
                        self.origins.origin_in_scan(draft, addr)
                    });
                    self.log(write);
                }
            }
        }
        self.origins.end_scan();
    }

    fn remember(&mut self, key: Key, value: Value) {
        let previous = self.table.insert(
            key,
            Available {
                value,
                generation: self.writes.len(),
            },
        );
        self.undo.push((key, previous));
    }

    pub(super) fn new(draft: &Draft<'_, 's>, module: &'m Module<'ir>) -> Self {
        Self {
            table:   ArenaMap::with_hasher_in(FxBuildHasher, draft.scratch),
            undo:    ArenaVec::new_in(draft.scratch),
            writes:  WriteLog::new(draft.scratch),
            aliases: AliasCheck::compute(draft, module),
            origins: Addresses::new(draft, true, draft.scratch),
            reads:   has_loads(draft),
        }
    }
}

/// Whether a live block of the function has a non-volatile load, the only
/// instruction [`MemoryFacts::number`] reads a fact for.
fn has_loads(draft: &Draft<'_, '_>) -> bool {
    draft.alive_blocks().any(|block| {
        draft.block(block).insts.iter().any(|&inst| {
            !draft.is_removed(inst)
                && matches!(draft.inst(inst), InstData::Load { .. })
                && !draft.inst(inst).flags().contains(InstFlags::VOLATILE)
        })
    })
}

/// What one instruction may write, as GVN sees it.
#[derive(Clone, Copy)]
enum MemoryWrite {
    /// Nothing; a non-volatile load or a pure instruction.
    None,
    /// Exactly the bytes of one store.
    At(Location),
    /// Anything: a full barrier.
    Unknown,
}

/// The only classifier of memory writes for GVN: both numbering a block and
/// scanning a join's region log what it returns, so an instruction that
/// writes cannot be missed by one of them. A volatile access, a call, a range
/// operation, an atomic (including relaxed loads and fences), or a `va_*`
/// operation, breakpoint, cycle-counter observation, builtin non-local
/// jump (`sjlj_setjmp`, `sjlj_longjmp`) or untyped call or return (`apply`,
/// `apply_return`) is a full barrier.
/// A new instruction that
/// may write memory or synchronize must be added here.
fn memory_write(
    draft: &Draft<'_, '_>,
    data: InstData,
    origin: impl FnOnce(Value) -> Origin,
) -> MemoryWrite {
    if data.flags().contains(InstFlags::VOLATILE) {
        return MemoryWrite::Unknown;
    }
    match data {
        | InstData::Store {
            args: [_, addr],
            ty,
            ..
        } => MemoryWrite::At(location(draft, origin(addr), ty)),
        | InstData::Nullary {
            opcode:
                Opcode::DebugTrap
                | Opcode::ReadTimestamp
                | Opcode::GetRounding
                | Opcode::SaveRounding
                | Opcode::DenormalsAreZero,
            ..
        }
        | InstData::Atomic { .. }
        | InstData::Apply { .. }
        | InstData::Call { .. }
        | InstData::CallIndirect { .. }
        | InstData::InlineAsm { .. }
        | InstData::Intrinsic { .. }
        | InstData::VaArgAggregate { .. }
        | InstData::MemoryRange { .. }
        | InstData::Unary {
            opcode:
                Opcode::VaStart
                | Opcode::VaArg
                | Opcode::VaEnd
                | Opcode::StackRestore
                | Opcode::SetRounding
                | Opcode::RestoreRounding
                | Opcode::SjljSetjmp
                | Opcode::SjljLongjmp
                | Opcode::ApplyReturn,
            ..
        }
        | InstData::Binary {
            opcode: Opcode::VaCopy,
            ..
        } => MemoryWrite::Unknown,
        | _ => MemoryWrite::None,
    }
}

/// The writes on the current dominator path, oldest first, with an index
/// that finds the last write that may alias a location without reading the
/// log.
///
/// [`AliasCheck::may_alias`] makes a location alias a write for one of three
/// reasons, and the index keeps the last write of each kind:
///
/// - the write is a full barrier, or the two objects differ and one of them may
///   be reached through the other's pointer (an opaque pointer against a
///   global, an escaped slot or another opaque pointer): [`Summary`], kept for
///   every prefix of the log, so truncating the log restores it;
/// - both are in one object and share a byte: `last` maps each byte of each
///   object to the last write that covers it;
/// - both are in one object and the extent of either is unknown: `last` also
///   maps each object to its last write and to its last write of unknown
///   extent.
///
/// `last` has an entry for every byte written, which for a function of many
/// wide stores is several times the log. It is filled when the first
/// question is asked ([`WriteLog::written_since`]) and kept up from then on:
/// a log nothing asks about, or a path left before anything does, costs the
/// log alone.
struct WriteLog<'s> {
    writes:    ArenaVec<'s, Option<Location>>,
    /// The summary of the log up to and including each write.
    summaries: ArenaVec<'s, Summary>,
    /// One more than the index of the last write of each extent.
    last:      ArenaMap<'s, Extent, usize>,
    /// What `last` held before each change, newest last, and the length of
    /// this list before each write.
    undo:      ArenaVec<'s, (Extent, Option<usize>)>,
    marks:     ArenaVec<'s, usize>,
    /// Whether `last`, `undo` and `marks` cover the log; they are empty
    /// until then.
    indexed:   bool,
}

/// One more than the index of the last write of each kind in a prefix of
/// the log; zero where there is none.
#[derive(Clone, Copy, Default)]
struct Summary {
    barrier:         usize,
    global:          usize,
    escaped_slot:    usize,
    /// The last write through an opaque pointer, and that pointer.
    opaque:          usize,
    opaque_base:     Option<Value>,
    /// The last write through an opaque pointer other than `opaque_base`.
    opaque_distinct: usize,
}

/// What a write covers in one object, as the index files it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Extent {
    /// Any part of the object.
    Any(Base),
    /// A part of the object whose offsets are unknown.
    Unknown(Base),
    /// The byte of the object at an offset.
    Byte(Base, i64),
}

impl<'s> WriteLog<'s> {
    fn new(scratch: &'s Bump) -> Self {
        Self {
            writes:    ArenaVec::new_in(scratch),
            summaries: ArenaVec::new_in(scratch),
            last:      ArenaMap::with_hasher_in(FxBuildHasher, scratch),
            undo:      ArenaVec::new_in(scratch),
            marks:     ArenaVec::new_in(scratch),
            indexed:   false,
        }
    }

    fn len(&self) -> usize {
        self.writes.len()
    }

    /// Whether a write logged at `generation` or later is a barrier or may
    /// alias `location`. The first call files the log so far in the index.
    fn written_since(
        &mut self,
        generation: usize,
        location: Location,
        aliases: &AliasCheck<'_, '_, '_>,
    ) -> bool {
        if !self.indexed {
            self.indexed = true;
            for index in 0..self.writes.len() {
                self.index(self.writes[index], index + 1, aliases);
            }
        }
        let written = self.last_alias(location, aliases) > generation;
        // The index must agree with the alias rules it restates; a short
        // stretch of the log is cheap to read as well.
        debug_assert!(
            self.writes.len() - generation > 64
                || written
                    != self.writes[generation..]
                        .iter()
                        .all(|write| write.is_some_and(|write| !aliases.may_alias(location, write))),
            "the write index disagrees with the alias check"
        );
        written
    }

    /// One more than the index of the last barrier or write that may alias
    /// `location`; zero if there is none.
    fn last_alias(&self, location: Location, aliases: &AliasCheck<'_, '_, '_>) -> usize {
        let Some(summary) = self.summaries.last() else {
            return 0;
        };
        let location = aliases.canonical(location);
        let other_objects = match location.base {
            | Base::Stack(slot) if aliases.escaped[slot.index()] => summary.opaque,
            | Base::Stack(_) => 0,
            | Base::Global(_) => summary.opaque,
            | Base::Other(pointer) => {
                let opaque = if summary.opaque_base == Some(pointer) {
                    summary.opaque_distinct
                } else {
                    summary.opaque
                };
                opaque.max(summary.global).max(summary.escaped_slot)
            },
        };
        let last = |extent| self.last.get(&extent).copied().unwrap_or(0);
        let same_object = match location.bytes() {
            | Some(bytes) => bytes
                .map(|offset| last(Extent::Byte(location.base, offset)))
                .fold(last(Extent::Unknown(location.base)), usize::max),
            | None => last(Extent::Any(location.base)),
        };
        summary.barrier.max(other_objects).max(same_object)
    }

    /// Logs a write of `location`, or a full barrier.
    fn push(&mut self, write: Option<Location>, aliases: &AliasCheck<'_, '_, '_>) {
        let end = self.writes.len() + 1;
        let mut summary = self.summaries.last().copied().unwrap_or_default();
        match write.map(|location| aliases.canonical(location)) {
            | None => summary.barrier = end,
            | Some(location) => match location.base {
                | Base::Stack(slot) =>
                    if aliases.escaped[slot.index()] {
                        summary.escaped_slot = end;
                    },
                | Base::Global(_) => summary.global = end,
                | Base::Other(pointer) => {
                    if summary.opaque_base != Some(pointer) {
                        summary.opaque_distinct = summary.opaque;
                        summary.opaque_base = Some(pointer);
                    }
                    summary.opaque = end;
                },
            },
        }
        if self.indexed {
            self.index(write, end, aliases);
        }
        self.writes.push(write);
        self.summaries.push(summary);
    }

    /// Files the write that is number `end` of the log, counted from one,
    /// in `last`. The writes are filed in the order of the log.
    fn index(&mut self, write: Option<Location>, end: usize, aliases: &AliasCheck<'_, '_, '_>) {
        debug_assert_eq!(self.marks.len() + 1, end, "the writes before are filed");
        self.marks.push(self.undo.len());
        let Some(location) = write.map(|location| aliases.canonical(location)) else {
            return;
        };
        self.set_last(Extent::Any(location.base), end);
        match location.bytes() {
            | Some(bytes) =>
                for offset in bytes {
                    self.set_last(Extent::Byte(location.base, offset), end);
                },
            | None => self.set_last(Extent::Unknown(location.base), end),
        }
    }

    fn set_last(&mut self, extent: Extent, end: usize) {
        let previous = self.last.insert(extent, end);
        self.undo.push((extent, previous));
    }

    /// Forgets the writes from `generation` on.
    fn truncate(&mut self, generation: usize) {
        if let Some(&mark) = self.marks.get(generation) {
            while self.undo.len() > mark {
                let (extent, previous) = self.undo.pop().expect("the write has an undo entry");
                if let Some(previous) = previous {
                    _ = self.last.insert(extent, previous);
                } else {
                    _ = self.last.remove(&extent);
                }
            }
            self.marks.truncate(generation);
        }
        self.writes.truncate(generation);
        self.summaries.truncate(generation);
    }
}

/// Both the fact table and the memory counter are scoped, not function-wide.
#[derive(Clone, Copy, Debug)]
pub(super) struct MemoryScope {
    undo:       usize,
    generation: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    addr: Value,
    ty:   Type,
}

#[derive(Clone, Copy)]
struct Available {
    value:      Value,
    generation: usize,
}

/// A conservative escape analysis and byte-range alias oracle. Passing a
/// derived slot address through any unsupported operation (including block
/// parameters) counts as escape. Only address derivation and direct memory
/// accesses are whitelisted; this also catches stored, returned, call and
/// integer-converted addresses, even when the escape occurs later in the CFG.
///
/// An alias global names its target's storage, so global identities compare
/// after following the alias (GNU extension: GCC manual, "Common Variable
/// Attributes", alias).
struct AliasCheck<'s, 'm, 'ir> {
    escaped: ArenaVec<'s, bool>,
    module:  &'m Module<'ir>,
}

impl<'s, 'm, 'ir> AliasCheck<'s, 'm, 'ir> {
    fn may_alias(&self, a: Location, b: Location) -> bool {
        let (a, b) = (self.canonical(a), self.canonical(b));
        match (a.base, b.base) {
            | (Base::Stack(a), Base::Stack(b)) if a != b => return false,
            | (Base::Global(a), Base::Global(b)) if a != b => return false,
            | (Base::Stack(_), Base::Global(_)) | (Base::Global(_), Base::Stack(_)) =>
                return false,
            | (Base::Stack(slot), Base::Other(_)) | (Base::Other(_), Base::Stack(slot))
                if !self.escaped[slot.index()] =>
                return false,
            | _ => {},
        }
        if a.base == b.base
            && let (Some(a_start), Some(b_start)) = (a.offset, b.offset)
            && let (Some(a_end), Some(b_end)) = (
                a_start.checked_add(i64::from(a.size)),
                b_start.checked_add(i64::from(b.size)),
            )
        {
            return a_start < b_end && b_start < a_end;
        }
        true
    }

    /// The value a load of `ty` at `location` reads when the location lies
    /// in a constant global whose initializer this module has for certain:
    /// the little-endian bytes of that initializer. A `constant` global is
    /// never written (lowering marks the objects C makes it undefined to
    /// modify), so the initializer is its value throughout the program.
    /// The symbol the address names decides, not the storage an alias of it
    /// leads to: a weak alias, a weak or common definition, or a
    /// default-visibility one in code for a shared library may be bound to
    /// another module's object, which holds other bytes
    /// ([`Module::definitive_initializer`]). Only bytes no relocation
    /// patches are read. Integer types of whole bytes and `f32`/`f64` are
    /// read; other types are left to the load.
    /// C99: §6.7.3 paragraph 5, p. 109; PDF p. 121.
    fn initial_value(&self, location: Location, ty: Type) -> Option<u128> {
        let Location {
            base: Base::Global(global),
            offset: Some(offset),
            size,
        } = location
        else {
            return None;
        };
        let foldable = matches!(
            ty,
            Type::I8 | Type::I16 | Type::I32 | Type::I64 | Type::I128 | Type::F32 | Type::F64
        );
        if !foldable {
            return None;
        }
        let data = self.module.definitive_initializer(global)?;
        if !data.constant {
            return None;
        }
        let start = u64::try_from(offset).ok()?;
        let end = start.checked_add(u64::from(size))?;
        if end > data.size {
            return None;
        }
        let init = data.init?;
        if init.relocated(start, end, self.module.pointer_bytes()) {
            return None;
        }
        match init {
            | GlobalInit::Zero => Some(0),
            | GlobalInit::Bytes { bytes, .. } => {
                let bytes = bytes.get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)?;
                Some(
                    bytes
                        .iter()
                        .rev()
                        .fold(0, |bits, &byte| (bits << 8) | u128::from(byte)),
                )
            },
        }
    }

    /// The location with an alias global replaced by its target.
    fn canonical(&self, mut location: Location) -> Location {
        if let Base::Global(global) = location.base {
            location.base = Base::Global(self.module.global_definition(global));
        }
        location
    }

    fn compute(draft: &Draft<'_, 's>, module: &'m Module<'ir>) -> Self {
        let mut escaped = ArenaVec::new_in(draft.scratch);
        escaped.resize(draft.stack_slot_count(), false);
        // The draft does not change during this scan.
        let mut origins = Addresses::new(draft, true, draft.scratch);
        let mut escape = |value| {
            if draft.value_type(value) == Type::Ptr
                && let Base::Stack(slot) =
                    location(draft, origins.origin(draft, value), Type::Ptr).base
            {
                escaped[slot.index()] = true;
            }
        };
        for block in &draft.blocks {
            if !block.alive {
                continue;
            }
            for &inst in &block.insts {
                if draft.is_removed(inst) {
                    continue;
                }
                match *draft.inst(inst) {
                    | InstData::Load { .. }
                    | InstData::Binary {
                        opcode: Opcode::PtrAdd | Opcode::Subobject | Opcode::Allocated,
                        ..
                    } => {},
                    | InstData::Store {
                        args: [value, _], ..
                    } => escape(draft.resolve(value)),
                    | _ => draft.for_each_operand(inst, &mut escape),
                }
            }
            block
                .term
                .for_each_control_operand(|value| escape(draft.resolve(value)));
            for edge in block.term.edges() {
                for &value in &edge.args {
                    escape(draft.resolve(value));
                }
            }
        }
        Self { escaped, module }
    }
}

#[derive(Clone, Copy)]
struct Location {
    base:   Base,
    offset: Option<i64>,
    size:   u32,
}

impl Location {
    /// The offsets of the bytes the location covers, or `None` if its offset
    /// is unknown or its end is past the range of `i64`: then it may share a
    /// byte with anything in its object.
    fn bytes(self) -> Option<std::ops::Range<i64>> {
        let start = self.offset?;
        Some(start..start.checked_add(i64::from(self.size))?)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Base {
    Stack(StackSlot),
    Global(GlobalId),
    Other(Value),
}

/// The object and offset a pointer with the origin `origin` addresses.
/// Variable or overflowing offsets retain the object identity but prevent
/// range proofs. Unsupported pointer producers are opaque; their operand
/// uses make any source slots escape.
fn location(draft: &Draft<'_, '_>, origin: Origin, ty: Type) -> Location {
    let base = match draft.value_def(origin.root) {
        | ValueDef::Result(inst) => match *draft.inst(inst) {
            | InstData::StackAddr { slot } => Base::Stack(slot),
            | InstData::GlobalAddr { global } => Base::Global(global),
            | _ => Base::Other(origin.root),
        },
        | ValueDef::Param(..) => Base::Other(origin.root),
    };
    Location {
        base,
        offset: origin.offset(),
        size: ty.bytes(),
    }
}
