//! The uses of every stack slot, gathered in one scan, and the components
//! that can be split, with their fields. Read [`Uses::plans`] first, then
//! [`Component::plan`].
//!
//! The scan files every use under its slot's component, so that planning and
//! rewriting a component read only its own uses: a function with many small
//! aggregates is scanned once, not once per aggregate.

use super::{
    MAX_FIELDS,
    Move,
    MoveKind,
    Plan,
    SlotPlan,
};
use crate::{
    ir::{
        Entity,
        Inst,
        InstData,
        InstFlags,
        Opcode,
        StackSlot,
        Type,
        Value,
        ValueDef,
    },
    optimizer::{
        addresses::Addresses,
        draft::{
            Constant,
            Draft,
        },
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// How the slots of one function are used.
pub(super) struct Uses<'s> {
    /// Union-find parents joining the slots that `copy`s connect. A parent
    /// has the lower index, so a component's root is its first slot.
    parent:    ArenaVec<'s, u32>,
    escaped:   ArenaVec<'s, bool>,
    /// Where every address comes from, for the scan.
    origins:   Addresses<'s>,
    /// The slots, by component.
    members:   Grouped<'s, StackSlot>,
    /// Every load and store of a slot, by component and in program order.
    accesses:  Grouped<'s, Access>,
    /// Every `copy` and `fill` that touches a slot, likewise.
    moves:     Grouped<'s, Move>,
    /// Every `stack_addr` of a slot and `ptr_add` from one, with the slot,
    /// likewise.
    addresses: Grouped<'s, (StackSlot, Inst)>,
}

impl<'s> Uses<'s> {
    /// Scans the live blocks, unreachable ones included.
    pub(super) fn collect(draft: &Draft<'_, 's>) -> Self {
        let scratch = draft.scratch;
        let slots = draft.stack_slot_count();
        let mut uses = Self {
            parent:    ArenaVec::with_capacity_in(slots, scratch),
            escaped:   ArenaVec::with_capacity_in(slots, scratch),
            origins:   Addresses::new(draft, false, scratch),
            members:   Grouped::new(scratch),
            accesses:  Grouped::new(scratch),
            moves:     Grouped::new(scratch),
            addresses: Grouped::new(scratch),
        };
        uses.parent
            .extend((0..slots).map(|index| u32::try_from(index).expect("fewer than 2^32 slots")));
        uses.escaped
            .extend((0..slots).map(|index| draft.is_stack_slot_removed(StackSlot::new(index))));
        for block in draft.alive_blocks() {
            let data = draft.block(block);
            for &inst in &data.insts {
                if draft.is_removed(inst) || draft.inst_constant(inst).is_some() {
                    continue;
                }
                uses.scan(draft, inst);
            }
            data.term
                .for_each_control_operand(|value| uses.escape(draft, value));
            for edge in data.term.edges() {
                for &arg in &edge.args {
                    uses.escape(draft, arg);
                }
            }
        }
        // A parent has the lower index and is already a root here.
        for index in 0..slots {
            uses.parent[index] = uses.parent[uses.parent[index] as usize];
        }
        uses.members.rows.extend((0..slots).map(StackSlot::new));
        uses.members.group(&uses.parent, |&slot| slot, scratch);
        uses.accesses
            .group(&uses.parent, |access| access.slot, scratch);
        uses.moves.group(&uses.parent, |mv| mv.kind.slot(), scratch);
        uses.addresses
            .group(&uses.parent, |&(slot, _)| slot, scratch);
        uses
    }

    /// Records what one instruction does with slot addresses.
    fn scan(&mut self, draft: &Draft<'_, 's>, inst: Inst) {
        match *draft.inst(inst) {
            // A derived address is judged where it is used; a variable
            // offset makes those uses escape.
            | InstData::StackAddr { slot } => self.addresses.rows.push((slot, inst)),
            // An object-size hint is a derived address too.
            | InstData::Binary {
                opcode: Opcode::PtrAdd | Opcode::Subobject | Opcode::Allocated,
                args: [base, _],
                ..
            } =>
                if let Some((slot, _)) = self.derive(draft, base) {
                    self.addresses.rows.push((slot, inst));
                },
            | InstData::Load {
                ty, flags, addr, ..
            } => self.access(draft, inst, ty, flags, addr, true),
            | InstData::Store {
                ty,
                flags,
                args: [value, addr],
                ..
            } => {
                self.escape(draft, value);
                self.access(draft, inst, ty, flags, addr, false);
            },
            | InstData::MemoryRange {
                opcode: opcode @ (Opcode::Copy | Opcode::Fill),
                flags,
                args,
                ..
            } => self.range(draft, inst, opcode, flags, args),
            | _ => draft.for_each_operand(inst, |value| self.escape(draft, value)),
        }
    }

    /// Records a load or store through `addr`.
    fn access(
        &mut self,
        draft: &Draft<'_, 's>,
        inst: Inst,
        ty: Type,
        flags: InstFlags,
        addr: Value,
        load: bool,
    ) {
        let Some(derived) = self.derive(draft, addr) else {
            return;
        };
        match inside(draft, derived, ty.bytes()) {
            | Some((slot, offset)) if !flags.contains(InstFlags::VOLATILE) && ty != Type::I1 =>
                self.accesses.rows.push(Access {
                    slot,
                    offset,
                    ty,
                    load,
                    inst,
                }),
            | _ => self.escaped[derived.0.index()] = true,
        }
    }

    /// Records a `copy` or `fill` of a constant range inside slots.
    fn range(
        &mut self,
        draft: &Draft<'_, 's>,
        inst: Inst,
        opcode: Opcode,
        flags: InstFlags,
        [destination, source, size]: [Value; 3],
    ) {
        let size = match draft.constant(size) {
            | Some(Constant::Int(_, bits)) => u32::try_from(bits).ok().filter(|&size| size > 0),
            | _ => None,
        }
        .filter(|_| !flags.contains(InstFlags::VOLATILE));
        let inside = |derived: Option<(StackSlot, Option<i64>)>| {
            size.and_then(|size| inside(draft, derived?, size))
        };
        let push = |uses: &mut Self, kind| {
            uses.moves.rows.push(Move {
                inst,
                size: size.expect("a recorded move has a size"),
                kind,
            });
        };
        let to = self.derive(draft, destination);
        if opcode == Opcode::Fill {
            match (inside(to), draft.constant(source)) {
                | (Some(to), Some(Constant::Int(_, byte))) => push(
                    self,
                    MoveKind::Fill {
                        to,
                        byte: u8::try_from(byte & 0xFF).expect("masked to a byte"),
                    },
                ),
                | _ => self.escape(draft, destination),
            }
            return;
        }
        let from = self.derive(draft, source);
        match (to, from) {
            | (None, None) => {},
            | (Some(_), Some(_)) => match (inside(to), inside(from)) {
                | (Some(to), Some(from)) => {
                    self.union(to.0, from.0);
                    push(self, MoveKind::Copy { to, from });
                },
                | _ => {
                    self.escape(draft, destination);
                    self.escape(draft, source);
                },
            },
            | (Some(_), None) => match inside(to) {
                | Some(to) => push(self, MoveKind::CopyIn { to }),
                | None => self.escape(draft, destination),
            },
            | (None, Some(_)) => match inside(from) {
                | Some(from) => push(self, MoveKind::CopyOut { from }),
                | None => self.escape(draft, source),
            },
        }
    }

    /// Marks the slot `value` points into, if any, as escaped.
    fn escape(&mut self, draft: &Draft<'_, 's>, value: Value) {
        if draft.value_type(draft.resolve(value)) == Type::Ptr
            && let Some((slot, _)) = self.derive(draft, value)
        {
            self.escaped[slot.index()] = true;
        }
    }

    /// The slot and constant offset `addr` points to, following `ptr_add`s
    /// back to a `stack_addr`; the offset is `None` if one is not constant.
    fn derive(&mut self, draft: &Draft<'_, '_>, addr: Value) -> Option<(StackSlot, Option<i64>)> {
        let origin = self.origins.origin(draft, addr);
        let ValueDef::Result(inst) = draft.value_def(origin.root) else {
            return None;
        };
        if draft.inst_constant(inst).is_some() {
            return None;
        }
        match *draft.inst(inst) {
            | InstData::StackAddr { slot } => Some((slot, origin.offset())),
            | _ => None,
        }
    }

    /// The root of a slot's component, halving the path to it.
    fn find(&mut self, slot: StackSlot) -> StackSlot {
        let mut index = slot.index();
        while self.parent[index] as usize != index {
            let above = self.parent[self.parent[index] as usize];
            self.parent[index] = above;
            index = above as usize;
        }
        StackSlot::new(index)
    }

    fn union(&mut self, a: StackSlot, b: StackSlot) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            let (low, high) = if a.index() < b.index() {
                (a, b)
            } else {
                (b, a)
            };
            self.parent[high.index()] = u32::try_from(low.index()).expect("fewer than 2^32 slots");
        }
    }

    /// The components worth splitting, with their fields.
    pub(super) fn plans(&self, draft: &Draft<'_, 's>) -> ArenaVec<'s, Plan<'s>> {
        let scratch = draft.scratch;
        let slots = self.parent.len();
        let mut broken = ArenaVec::with_capacity_in(slots, scratch);
        broken.resize(slots, false);
        for index in 0..slots {
            broken[self.parent[index] as usize] |= self.escaped[index];
        }
        let mut local = ArenaVec::with_capacity_in(slots, scratch);
        local.resize(slots, u32::MAX);
        let mut plans = ArenaVec::new_in(scratch);
        for index in 0..slots {
            let root = StackSlot::new(index);
            if self.parent[index] as usize != index || broken[index] {
                continue;
            }
            let members = self.members.of(root);
            for (position, &slot) in members.iter().enumerate() {
                local[slot.index()] = u32::try_from(position).expect("fewer than 2^32 slots");
            }
            let component = Component {
                draft,
                local: &local,
                root,
                members,
                accesses: self.accesses.of(root),
                moves: self.moves.of(root),
            };
            if let Some(plan) = component.plan(scratch) {
                plans.push(plan);
            }
        }
        plans
    }

    /// The loads and stores of the component whose root is `root`, in
    /// program order.
    pub(super) fn accesses(&self, root: StackSlot) -> &[Access] {
        self.accesses.of(root)
    }

    /// Its `copy`s and `fill`s, in program order.
    pub(super) fn moves(&self, root: StackSlot) -> &[Move] {
        self.moves.of(root)
    }

    /// The `stack_addr`s of its slots and the `ptr_add`s from them.
    pub(super) fn addresses(&self, root: StackSlot) -> &[(StackSlot, Inst)] {
        self.addresses.of(root)
    }
}

/// A load or store of a slot at a constant offset.
#[derive(Clone, Copy, Debug)]
pub(super) struct Access {
    pub(super) slot:   StackSlot,
    pub(super) offset: u32,
    pub(super) ty:     Type,
    pub(super) load:   bool,
    pub(super) inst:   Inst,
}

/// Rows filed under the root slot of their component, in the order they were
/// added.
struct Grouped<'s, T> {
    /// The rows as added, until [`Grouped::group`] sorts them by root.
    rows:   ArenaVec<'s, T>,
    /// Each root's first row, by slot index, and the row count last.
    starts: ArenaVec<'s, u32>,
}

impl<'s, T: Copy> Grouped<'s, T> {
    fn new(scratch: &'s Bump) -> Self {
        Self {
            rows:   ArenaVec::new_in(scratch),
            starts: ArenaVec::new_in(scratch),
        }
    }

    /// Sorts the rows by the root of the slot `slot_of` gives, keeping their
    /// order under one root (a counting sort).
    fn group(&mut self, parent: &[u32], slot_of: impl Fn(&T) -> StackSlot, scratch: &'s Bump) {
        let root = |row: &T| parent[slot_of(row).index()] as usize;
        let mut starts = ArenaVec::with_capacity_in(parent.len() + 1, scratch);
        starts.resize(parent.len() + 1, 0_u32);
        for row in &self.rows {
            starts[root(row) + 1] += 1;
        }
        for index in 1..starts.len() {
            starts[index] += starts[index - 1];
        }
        let mut cursors = ArenaVec::with_capacity_in(parent.len(), scratch);
        cursors.extend_from_slice(&starts[..parent.len()]);
        let mut sorted = ArenaVec::with_capacity_in(self.rows.len(), scratch);
        sorted.extend_from_slice(&self.rows);
        for row in &self.rows {
            let cursor = &mut cursors[root(row)];
            sorted[*cursor as usize] = *row;
            *cursor += 1;
        }
        self.rows = sorted;
        self.starts = starts;
    }

    /// The rows of the component whose root is `root`.
    fn of(&self, root: StackSlot) -> &[T] {
        let index = root.index();
        &self.rows[self.starts[index] as usize..self.starts[index + 1] as usize]
    }
}

impl MoveKind {
    /// A slot the move touches; both of a copy's slots are in one component.
    pub(super) const fn slot(self) -> StackSlot {
        match self {
            | Self::Copy { to, .. } | Self::CopyIn { to } | Self::Fill { to, .. } => to.0,
            | Self::CopyOut { from } => from.0,
        }
    }
}

/// One component's uses while its fields are worked out.
struct Component<'a, 'b, 's> {
    draft:    &'a Draft<'b, 's>,
    /// Each member's position in `members`, by slot index.
    local:    &'a [u32],
    root:     StackSlot,
    /// The slots, in slot order.
    members:  &'a [StackSlot],
    accesses: &'a [Access],
    moves:    &'a [Move],
}

/// Two fields overlap, or one straddles a moved range: the component stays.
struct Conflict;

impl<'s> Component<'_, '_, 's> {
    /// The fields of every member, or `None` if the component stays whole or
    /// gains nothing from a split.
    fn plan(&self, scratch: &'s Bump) -> Option<Plan<'s>> {
        let count = self.members.len();
        let mut fields: ArenaVec<'s, ArenaVec<'s, (u32, Type)>> =
            ArenaVec::with_capacity_in(count, scratch);
        fields.extend((0..count).map(|_| ArenaVec::new_in(scratch)));
        for access in self.accesses {
            let list = &mut fields[self.at(access.slot)];
            _ = insert_field(list, access.offset, access.ty).ok()?;
            // Fields are only added, so the slot is past splitting already.
            if list.len() > MAX_FIELDS {
                return None;
            }
        }
        let copies = Copies::of(self, scratch);
        let (copied_in, copied_out) = self.reach(&copies, scratch);
        self.spread(&mut fields, &copies, scratch).ok()?;
        for (position, &slot) in self.members.iter().enumerate() {
            if copied_out[position] {
                fill_gaps(&mut fields[position], self.draft.stack_slot(slot).size);
            }
        }
        self.spread(&mut fields, &copies, scratch).ok()?;
        if fields.iter().any(|list| list.len() > MAX_FIELDS) {
            return None;
        }
        let retained = |position: usize| copied_in[position] && copied_out[position];
        for &mv in self.moves {
            let (slot, start) = match mv.kind {
                | MoveKind::Copy { to, from } => {
                    // Storing a split slot's fields into a retained slot's
                    // memory needs every byte of the range.
                    if retained(self.at(to.0))
                        && !retained(self.at(from.0))
                        && !covers(&fields[self.at(from.0)], from.1, mv.size)
                    {
                        return None;
                    }
                    continue;
                },
                | MoveKind::CopyIn { to } => to,
                | MoveKind::CopyOut { from } => {
                    if !retained(self.at(from.0))
                        && !covers(&fields[self.at(from.0)], from.1, mv.size)
                    {
                        return None;
                    }
                    from
                },
                | MoveKind::Fill { to, byte } => {
                    let list = &fields[self.at(to.0)];
                    if within(list, to.1, mv.size).any(|(_, ty)| !fillable(ty, byte)) {
                        return None;
                    }
                    to
                },
            };
            if straddles(&fields[self.at(slot)], start, mv.size) {
                return None;
            }
        }
        if !self.worth_splitting(&fields, &retained) {
            return None;
        }
        let mut slots = ArenaVec::with_capacity_in(count, scratch);
        for (position, (&slot, fields)) in self.members.iter().zip(fields).enumerate() {
            slots.push(SlotPlan {
                slot,
                retained: retained(position),
                fields,
            });
        }
        Some(Plan {
            root: self.root,
            slots,
        })
    }

    /// Which members other memory's bytes can reach through copies, and
    /// which can reach other memory.
    fn reach(
        &self,
        copies: &Copies<'s>,
        scratch: &'s Bump,
    ) -> (ArenaVec<'s, bool>, ArenaVec<'s, bool>) {
        let count = self.members.len();
        let mut copied_in = ArenaVec::with_capacity_in(count, scratch);
        copied_in.resize(count, false);
        let mut copied_out = ArenaVec::with_capacity_in(count, scratch);
        copied_out.resize(count, false);
        let mut reached_in = ArenaVec::new_in(scratch);
        let mut reached_out = ArenaVec::new_in(scratch);
        for &mv in self.moves {
            match mv.kind {
                | MoveKind::CopyIn { to } => {
                    let to = self.at(to.0);
                    if !copied_in[to] {
                        copied_in[to] = true;
                        reached_in.push(to);
                    }
                },
                | MoveKind::CopyOut { from } => {
                    let from = self.at(from.0);
                    if !copied_out[from] {
                        copied_out[from] = true;
                        reached_out.push(from);
                    }
                },
                | MoveKind::Copy { .. } | MoveKind::Fill { .. } => {},
            }
        }
        // Bytes copied in follow the copies; a copy out is reached against
        // them.
        while let Some(member) = reached_in.pop() {
            for &index in copies.touching(member) {
                if let MoveKind::Copy { to, from } = self.moves[index as usize].kind
                    && self.at(from.0) == member
                    && !copied_in[self.at(to.0)]
                {
                    copied_in[self.at(to.0)] = true;
                    reached_in.push(self.at(to.0));
                }
            }
        }
        while let Some(member) = reached_out.pop() {
            for &index in copies.touching(member) {
                if let MoveKind::Copy { to, from } = self.moves[index as usize].kind
                    && self.at(to.0) == member
                    && !copied_out[self.at(from.0)]
                {
                    copied_out[self.at(from.0)] = true;
                    reached_out.push(self.at(from.0));
                }
            }
        }
        (copied_in, copied_out)
    }

    /// Spreads the fields inside each copied range to the other side until
    /// no copy adds one. A copy is looked at again whenever one of its two
    /// slots gained a field, so a long chain of copies costs its length, not
    /// its square. The fields found, and whether they conflict, do not depend
    /// on the order: fields are only added, and a conflict between two
    /// fields is found whichever arrives second.
    fn spread(
        &self,
        fields: &mut ArenaVec<'s, ArenaVec<'s, (u32, Type)>>,
        copies: &Copies<'s>,
        scratch: &'s Bump,
    ) -> Result<(), Conflict> {
        let mut moved = ArenaVec::new_in(scratch);
        let mut queued = ArenaVec::with_capacity_in(self.moves.len(), scratch);
        queued.resize(self.moves.len(), false);
        let mut queue = ArenaVec::new_in(scratch);
        for (index, mv) in self.moves.iter().enumerate().rev() {
            if matches!(mv.kind, MoveKind::Copy { .. }) {
                queued[index] = true;
                queue.push(u32::try_from(index).expect("fewer than 2^32 moves"));
            }
        }
        while let Some(index) = queue.pop() {
            queued[index as usize] = false;
            let mv = self.moves[index as usize];
            let MoveKind::Copy { to, from } = mv.kind else {
                unreachable!("only copies are queued");
            };
            for (source, target) in [(from, to), (to, from)] {
                moved.clear();
                let list = &fields[self.at(source.0)];
                if straddles(list, source.1, mv.size) {
                    return Err(Conflict);
                }
                moved.extend(within(list, source.1, mv.size));
                let mut grew = false;
                for &(offset, ty) in &moved {
                    let shifted = offset - source.1 + target.1;
                    grew |= insert_field(&mut fields[self.at(target.0)], shifted, ty)?;
                }
                if fields[self.at(target.0)].len() > MAX_FIELDS {
                    return Err(Conflict);
                }
                if grew {
                    for &other in copies.touching(self.at(target.0)) {
                        if !queued[other as usize] {
                            queued[other as usize] = true;
                            queue.push(other);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether the split removes anything: a lone scalar slot is
    /// `promote`'s, and retained slots that nothing loads stay as they are.
    fn worth_splitting(
        &self,
        fields: &[ArenaVec<'s, (u32, Type)>],
        retained: &dyn Fn(usize) -> bool,
    ) -> bool {
        if self.members.len() == 1 && self.moves.is_empty() {
            let size = self.draft.stack_slot(self.members[0]).size;
            return match fields[0].as_slice() {
                | [] => false,
                | [(_, ty)] => ty.bytes() != size,
                | _ => true,
            };
        }
        (0..self.members.len()).any(|position| !retained(position))
            || self.accesses.iter().any(|access| access.load)
    }

    fn at(&self, slot: StackSlot) -> usize {
        self.local[slot.index()] as usize
    }
}

/// The `copy`s between slots of a component, by the members they touch.
struct Copies<'s> {
    /// Each member's first entry in `rows`, and the entry count last.
    starts: ArenaVec<'s, u32>,
    /// Indexes into the component's moves.
    rows:   ArenaVec<'s, u32>,
}

impl<'s> Copies<'s> {
    fn of(component: &Component<'_, '_, 's>, scratch: &'s Bump) -> Self {
        let count = component.members.len();
        let ends = |mv: &Move| match mv.kind {
            | MoveKind::Copy { to, from } => {
                let (to, from) = (component.at(to.0), component.at(from.0));
                [Some(to), (from != to).then_some(from)]
            },
            | _ => [None, None],
        };
        let mut starts = ArenaVec::with_capacity_in(count + 1, scratch);
        starts.resize(count + 1, 0_u32);
        for mv in component.moves {
            for member in ends(mv).into_iter().flatten() {
                starts[member + 1] += 1;
            }
        }
        for index in 1..starts.len() {
            starts[index] += starts[index - 1];
        }
        let mut cursors = ArenaVec::with_capacity_in(count, scratch);
        cursors.extend_from_slice(&starts[..count]);
        let mut rows = ArenaVec::with_capacity_in(starts[count] as usize, scratch);
        rows.resize(starts[count] as usize, 0_u32);
        for (index, mv) in component.moves.iter().enumerate() {
            for member in ends(mv).into_iter().flatten() {
                let cursor = &mut cursors[member];
                rows[*cursor as usize] = u32::try_from(index).expect("fewer than 2^32 moves");
                *cursor += 1;
            }
        }
        Self { starts, rows }
    }

    /// The copies from or to the member at `position`.
    fn touching(&self, position: usize) -> &[u32] {
        &self.rows[self.starts[position] as usize..self.starts[position + 1] as usize]
    }
}

/// Adds the field `(offset, ty)` to a sorted list; returns whether it was
/// new.
fn insert_field(
    list: &mut ArenaVec<'_, (u32, Type)>,
    offset: u32,
    ty: Type,
) -> Result<bool, Conflict> {
    let position = list.partition_point(|&(start, _)| start < offset);
    if let Some(&(start, existing)) = list.get(position)
        && start == offset
    {
        return if existing == ty {
            Ok(false)
        } else {
            Err(Conflict)
        };
    }
    let end = offset + ty.bytes();
    let overlaps_previous = position
        .checked_sub(1)
        .is_some_and(|previous| list[previous].0 + list[previous].1.bytes() > offset);
    let overlaps_next = list.get(position).is_some_and(|&(start, _)| start < end);
    if overlaps_previous || overlaps_next {
        return Err(Conflict);
    }
    list.insert(position, (offset, ty));
    Ok(true)
}

/// The fields that start inside `start..start + size`.
fn within(list: &[(u32, Type)], start: u32, size: u32) -> impl Iterator<Item = (u32, Type)> + '_ {
    let first = list.partition_point(|&(offset, _)| offset < start);
    list[first..]
        .iter()
        .copied()
        .take_while(move |&(offset, _)| offset < start + size)
}

/// Whether a field crosses either end of `start..start + size`.
fn straddles(list: &[(u32, Type)], start: u32, size: u32) -> bool {
    let end = start + size;
    list.iter().any(|&(offset, ty)| {
        let field_end = offset + ty.bytes();
        (offset < start && field_end > start) || (offset < end && field_end > end)
    })
}

/// Whether the fields cover every byte of `start..start + size`.
fn covers(list: &[(u32, Type)], start: u32, size: u32) -> bool {
    let mut next = start;
    for (offset, ty) in within(list, start, size) {
        if offset != next {
            return false;
        }
        next = offset + ty.bytes();
    }
    next >= start + size
}

/// Covers the bytes of `0..size` that no field covers with aligned integer
/// fields of at most eight bytes.
fn fill_gaps(list: &mut ArenaVec<'_, (u32, Type)>, size: u32) {
    let mut start = 0;
    let mut position = 0;
    while start < size {
        let end = list.get(position).map_or(size, |&(offset, _)| offset);
        while start < end {
            let ty = [Type::I64, Type::I32, Type::I16, Type::I8]
                .into_iter()
                .find(|ty| start.is_multiple_of(ty.bytes()) && start + ty.bytes() <= end)
                .expect("an i8 always fits");
            list.insert(position, (start, ty));
            position += 1;
            start += ty.bytes();
        }
        if let Some(&(offset, ty)) = list.get(position) {
            start = offset + ty.bytes();
            position += 1;
        }
    }
}

/// Whether a `fill` with `byte` can be stored into a field of type `ty` as a
/// constant.
const fn fillable(ty: Type, byte: u8) -> bool {
    match ty {
        | Type::Ptr => byte == 0,
        | Type::F80 | Type::F128 => false,
        | _ => true,
    }
}

/// The slot and offset of `derived` if the `size` bytes there lie inside
/// the slot.
fn inside(
    draft: &Draft<'_, '_>,
    (slot, offset): (StackSlot, Option<i64>),
    size: u32,
) -> Option<(StackSlot, u32)> {
    let offset = u32::try_from(offset?).ok()?;
    (u64::from(offset) + u64::from(size) <= u64::from(draft.stack_slot(slot).size))
        .then_some((slot, offset))
}
