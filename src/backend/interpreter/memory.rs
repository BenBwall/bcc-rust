//! Byte-addressed memory with provenance.
//!
//! Memory is a set of objects: stack slots, globals, heap allocations,
//! functions (size zero, so a function's address is unique), each function's
//! labels (one byte per label, holding no data) and `va_list` cursors. Each
//! object has a fresh base address, a size and its bytes, with backing
//! capacity rounded up to a power of two for reuse. Logical bounds remain the
//! requested size. Each byte has a tag: whether it was ever written with a
//! defined value, and, for the eight bytes of a stored pointer, which fragment
//! of the pointer it is; the pointer's provenance is kept for each fragment
//! in a third array, which an object gets only once it holds a pointer with
//! provenance, so a byte of data costs two bytes. Loading a pointer whose
//! eight bytes are the fragments of one pointer in order gives that pointer
//! back with its provenance; loading it from other bytes treats them as an
//! integer address, as `inttoptr` does. Unresolved globals retain their
//! declared bounds for pointer arithmetic, but have no backing bytes; any data
//! access reports the missing symbol.
//!
//! A [`Pointer`] is an address with an optional [`ObjectRef`]. An access
//! through it checks, in order: that it has provenance (null and wild
//! addresses have none), that the object is still live, that the object
//! holds data, that the access lies within the object, that the address is
//! aligned, and for writes that the object is not a constant global.
//!
//! `inttoptr` maps an address back to the live object whose range
//! `[base, base + size]` contains it, if any; the ranges are separated by
//! gaps, so the mapping is unambiguous. This is a deterministic stand-in for
//! a full provenance model: a pointer made from an integer may access the
//! object its address falls in, even if the integer was not derived from
//! that object's address.
//!
//! Freed object records and their bytes are reused for later allocations of
//! the same size, with the record's generation advanced, so a long-running
//! program's memory stays bounded by its peak use.

use std::num::NonZeroU32;

use super::{
    host::LibraryObject,
    trap::{
        Fault,
        UbKind,
        Unsupported,
    },
    value::{
        ObjectRef,
        Pointer,
        RuntimeValue,
    },
};
use crate::{
    ir::{
        Align,
        FuncId,
        GlobalId,
        TRAMPOLINE_SIZE,
        Type,
    },
    util::bump::{
        ArenaMap,
        ArenaVec,
        Bump,
    },
    x87::X87,
};

/// The interpreter's memory: every object a program can address.
pub(crate) struct Memory<'a> {
    arena:            &'a Bump,
    objects:          ArenaVec<'a, Object<'a>>,
    /// The base address and index of every live object, sorted by address.
    live:             ArenaVec<'a, (u64, u32)>,
    /// For each power-of-two capacity, the first freed object; the rest
    /// are chained through [`Object::next_free`].
    free:             ArenaMap<'a, usize, u32>,
    next_address:     u64,
    max_object_size:  u64,
    /// The `FILE` objects of `stdin`, `stdout` and `stderr`, once made.
    standard_streams: [Option<Pointer>; 3],
    /// The C library's other objects the program declares, by
    /// [`LibraryObject`].
    library_objects:  [Option<Pointer>; 1],
    /// The function and static chain of each `trampoline` made, by the
    /// object and address of its storage; a call through that address
    /// calls the function with the chain.
    trampolines:      ArenaMap<'a, (ObjectRef, u64), (FuncId, RuntimeValue)>,
}

/// One object of memory.
struct Object<'a> {
    base:       u64,
    generation: u32,
    kind:       ObjectKind,
    /// Logical bounds, independent of the reusable backing capacity.
    size:       usize,
    /// The bytes, as many as the backing capacity.
    bytes:      &'a mut [u8],
    /// Each byte's [`Tag`].
    tags:       &'a mut [u8],
    /// For a pointer fragment, the provenance of the stored pointer: empty
    /// until the object first holds a pointer with provenance, then as long
    /// as `bytes`. Only a fragment's entry means anything.
    provenance: &'a mut [Option<ObjectRef>],
    next_free:  Option<NonZeroU32>,
    /// The state of a [`ObjectKind::VaCursor`]; unused for other kinds.
    cursor:     VaCursor,
}

/// What an object is, which decides how a program may use it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ObjectKind {
    /// A freed record waiting for reuse.
    Free,
    /// A function's stack slot, freed when it returns.
    Stack,
    /// A global that the program may write.
    Global,
    /// A declared object with no definition. Its address has provenance,
    /// but it has no backing bytes and every data access faults.
    UnresolvedGlobal(GlobalId),
    /// A `constant` global, such as a string literal; writing it is
    /// undefined.
    ConstantGlobal,
    /// A `malloc` or `calloc` allocation.
    Heap,
    /// A function, whose address `func_addr` takes. It holds no data.
    Function(FuncId),
    /// The addresses of a function's labels: label `n` is the object's
    /// byte `n`, so label differences are small offsets and a label address
    /// plus a difference names another label. It holds no data.
    /// GNU extension: GCC "Labels as Values".
    Labels(FuncId),
    /// A `va_list` cursor, which `va_start` and `va_copy` create. Its state
    /// is the object's [`VaCursor`].
    VaCursor,
    /// A C library stream, the `FILE` a `FILE *` points to, numbered for the
    /// host; it holds no data the program may access. Streams 0, 1 and 2 are
    /// `stdin`, `stdout` and `stderr`.
    /// C99: §7.19.3 paragraphs 1 and 7, pp. 264-265; PDF pp. 276-277.
    Stream(u32),
}

/// The state of a `va_list`: the variadic arguments of one activation of a
/// function, and how many `va_arg` has taken.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct VaCursor {
    /// The depth of the frame whose arguments these are.
    pub(crate) depth:      u32,
    /// That frame's activation number, which no other call reuses.
    pub(crate) activation: u64,
    /// How many arguments `va_arg` has taken.
    pub(crate) position:   u32,
}

/// What a byte of an object holds: [`Tag::POISON`], [`Tag::DATA`], or
/// [`Tag::FRAGMENT`] plus the fragment's index in its pointer.
struct Tag;

impl Tag {
    /// A defined byte of data.
    const DATA: u8 = 1;
    /// The first byte of a stored pointer; the others follow in order.
    const FRAGMENT: u8 = 2;
    /// A byte never written, or written with poison; its value is 0.
    const POISON: u8 = 0;
}

impl<'a> Object<'a> {
    /// The provenance of the pointer whose fragment is byte `offset`.
    fn provenance_at(&self, offset: usize) -> Option<ObjectRef> {
        self.provenance.get(offset).copied().flatten()
    }

    /// The provenance array, made the first time it is needed.
    fn provenance_mut(&mut self, arena: &'a Bump) -> Result<&mut [Option<ObjectRef>], Fault> {
        #[cfg(test)]
        if self.provenance.len() != self.bytes.len()
            && self.bytes.len() > failures::PROVENANCE_LIMIT.get()
        {
            return Err(Fault::Unsupported(Unsupported::ObjectSize));
        }
        if self.provenance.len() != self.bytes.len() {
            self.provenance = filled(arena, self.bytes.len(), None)?.leak();
        }
        Ok(self.provenance)
    }

    /// Whether bytes `range` hold a fragment of a pointer with provenance,
    /// which a copy of them must carry over.
    fn carries_provenance(&self, range: std::ops::Range<usize>) -> bool {
        !self.provenance.is_empty()
            && range
                .into_iter()
                .any(|place| self.tags[place] >= Tag::FRAGMENT && self.provenance[place].is_some())
    }
}

/// An arena vector of `len` copies of `value`, or a fault if the arena
/// cannot hold it. Dropping it before it is leaked returns its memory.
fn filled<T: Copy>(arena: &Bump, len: usize, value: T) -> Result<ArenaVec<'_, T>, Fault> {
    #[cfg(test)]
    if failures::FILLS_LEFT.get() == Some(0) {
        return Err(Fault::Unsupported(Unsupported::ObjectSize));
    } else if let Some(left) = failures::FILLS_LEFT.get() {
        failures::FILLS_LEFT.set(Some(left - 1));
    }
    let mut items = ArenaVec::new_in(arena);
    items
        .try_reserve_exact(len)
        .map_err(|_| Fault::Unsupported(Unsupported::ObjectSize))?;
    items.resize(len, value);
    Ok(items)
}

/// The gap left after every object, so one object's one-past-the-end address
/// is never another's base.
const OBJECT_GAP: u64 = 16;
/// The least alignment of a base address.
const BASE_ALIGN: u64 = 16;
/// The first base address; lower addresses, null among them, name nothing.
const FIRST_ADDRESS: u64 = 0x1_0000;
/// The address every object, function and label lies below. The addresses
/// from here up belong to the machine, which makes return addresses of them
/// (`Machine::return_address`): no pointer to an object, to its end or to a
/// frame can equal one.
pub(super) const ADDRESS_LIMIT: u64 = 1 << 63;

impl<'a> Memory<'a> {
    /// Loads a value of type `ty` from `address`.
    pub(crate) fn load(
        &self,
        ty: Type,
        address: RuntimeValue,
        align: Align,
    ) -> Result<RuntimeValue, Fault> {
        let (index, offset, size) = self.place_to_load(ty, address, align)?;
        if self.objects[index].tags[offset..offset + size].contains(&Tag::POISON) {
            return Ok(RuntimeValue::Poison);
        }
        Ok(self.loaded_value(ty, index, offset, size))
    }

    /// Loads a value of type `ty` from `address` as a `volatile` load does:
    /// it reads the bytes as they are in memory, so a byte never written is
    /// arbitrary, here zero as `freeze` makes it, and the others keep their
    /// values. Never poison; `middle-end.md` gives the rule.
    pub(crate) fn load_volatile(
        &self,
        ty: Type,
        address: RuntimeValue,
        align: Align,
    ) -> Result<RuntimeValue, Fault> {
        let (index, offset, size) = self.place_to_load(ty, address, align)?;
        Ok(match self.loaded_value(ty, index, offset, size) {
            | RuntimeValue::Poison =>
                RuntimeValue::Int(u128::from(self.objects[index].bytes[offset] & 1)),
            | value => value,
        })
    }

    /// The object, offset and size of the bytes a load of `ty` from
    /// `address` reads.
    fn place_to_load(
        &self,
        ty: Type,
        address: RuntimeValue,
        align: Align,
    ) -> Result<(usize, usize, usize), Fault> {
        let size = ty.bytes();
        let (index, offset) = self.resolve(address, u64::from(size), align, false)?;
        Ok((index, offset, size as usize))
    }

    /// The value of type `ty` that bytes `offset..offset + size` of object
    /// `index` hold.
    fn loaded_value(&self, ty: Type, index: usize, offset: usize, size: usize) -> RuntimeValue {
        let object = &self.objects[index];
        let bits = object.bytes[offset..offset + size]
            .iter()
            .rev()
            .fold(0_u128, |bits, &byte| (bits << 8) | u128::from(byte));
        match ty {
            | Type::I1 if bits > 1 => RuntimeValue::Poison,
            | Type::F16 | Type::BF16 => RuntimeValue::half(ty, truncate_u16(bits)),
            | Type::F32 => RuntimeValue::F32(f32::from_bits(truncate_u32(bits))),
            | Type::F64 => RuntimeValue::F64(f64::from_bits(truncate_u64(bits))),
            | Type::F80 => RuntimeValue::F80(X87::from_bits(bits)),
            | Type::F128 => RuntimeValue::F128(bits),
            | Type::Ptr => {
                let provenance = object.provenance_at(offset);
                let whole = (0..size).all(|position| {
                    usize::from(object.tags[offset + position])
                        == usize::from(Tag::FRAGMENT) + position
                        && object.provenance_at(offset + position) == provenance
                });
                let address = truncate_u64(bits);
                RuntimeValue::Ptr(if whole && provenance.is_some() {
                    Pointer {
                        address,
                        provenance,
                    }
                } else {
                    self.pointer_from_address(address)
                })
            },
            | _ => RuntimeValue::Int(bits),
        }
    }

    /// Stores `value` of type `ty` at `address`. Storing poison makes the
    /// bytes poison.
    pub(crate) fn store(
        &mut self,
        ty: Type,
        value: RuntimeValue,
        address: RuntimeValue,
        align: Align,
    ) -> Result<(), Fault> {
        let size = ty.bytes() as usize;
        let (index, offset) = self.resolve(address, size as u64, align, true)?;
        let arena = self.arena;
        let object = &mut self.objects[index];
        let (bits, provenance) = match value {
            | RuntimeValue::Poison => {
                object.bytes[offset..offset + size].fill(0);
                object.tags[offset..offset + size].fill(Tag::POISON);
                return Ok(());
            },
            | RuntimeValue::Int(bits) | RuntimeValue::F128(bits) => (bits, None),
            | RuntimeValue::F16(bits) | RuntimeValue::BF16(bits) => (u128::from(bits), None),
            | RuntimeValue::F32(value) => (u128::from(value.to_bits()), None),
            | RuntimeValue::F64(value) => (u128::from(value.to_bits()), None),
            | RuntimeValue::F80(value) => (value.to_bits(), None),
            | RuntimeValue::Ptr(pointer) => (u128::from(pointer.address), Some(pointer)),
        };
        for position in 0..size {
            object.bytes[offset + position] = truncate_u8(bits >> (8 * position));
            object.tags[offset + position] = match provenance {
                | Some(_) => Tag::FRAGMENT + truncate_u8(position as u128),
                | None => Tag::DATA,
            };
        }
        if let Some(pointer) = provenance
            && (pointer.provenance.is_some() || !object.provenance.is_empty())
        {
            object.provenance_mut(arena)?[offset..offset + size].fill(pointer.provenance);
        }
        Ok(())
    }

    /// Copies `size` bytes from `source` to `destination`, keeping poison
    /// and pointer provenance. Overlap is undefined unless `may_overlap`.
    pub(crate) fn copy(
        &mut self,
        destination: RuntimeValue,
        source: RuntimeValue,
        size: RuntimeValue,
        align: Align,
        may_overlap: bool,
    ) -> Result<(), Fault> {
        let size = defined_size(size)?;
        if size == 0 {
            return Ok(());
        }
        let (from, from_offset) = self.resolve(source, size, align, false)?;
        let (to, to_offset) = self.resolve(destination, size, align, true)?;
        let len = usize::try_from(size).map_err(|_| UbKind::OutOfBounds)?;
        let arena = self.arena;
        if from == to {
            if !may_overlap && from_offset < to_offset + len && to_offset < from_offset + len {
                return Err(UbKind::OverlappingCopy.into());
            }
            let object = &mut self.objects[to];
            let range = from_offset..from_offset + len;
            object.bytes.copy_within(range.clone(), to_offset);
            object.tags.copy_within(range.clone(), to_offset);
            if !object.provenance.is_empty() {
                object.provenance.copy_within(range, to_offset);
            }
        } else {
            let [source, destination] = self
                .objects
                .get_disjoint_mut([from, to])
                .expect("distinct objects are disjoint");
            let (range, place) = (from_offset..from_offset + len, to_offset..to_offset + len);
            destination.bytes[place.clone()].copy_from_slice(&source.bytes[range.clone()]);
            destination.tags[place.clone()].copy_from_slice(&source.tags[range.clone()]);
            // Only fragments of pointers with provenance need the
            // destination's provenance array; any other fragment copied has
            // none.
            if source.carries_provenance(range.clone()) {
                destination.provenance_mut(arena)?[place]
                    .copy_from_slice(&source.provenance[range]);
            } else if !destination.provenance.is_empty() {
                destination.provenance[place].fill(None);
            }
        }
        Ok(())
    }

    /// Prepares a [`Self::copy`] of `size` bytes from `source` to the
    /// fresh `destination` so that it cannot fail for want of memory: makes
    /// the destination's provenance array if the bytes copied hold a
    /// pointer with provenance. `false` if the array cannot be had, which
    /// an allocator that copies (`realloc`, `strdup`) reports as its own
    /// failure, as when its allocation fails.
    pub(crate) fn reserve_copy(
        &mut self,
        destination: RuntimeValue,
        source: RuntimeValue,
        size: u64,
    ) -> Result<bool, Fault> {
        if size == 0 {
            return Ok(true);
        }
        let (from, from_offset) = self.resolve(source, size, Align::BYTE, false)?;
        let (to, _) = self.resolve(destination, size, Align::BYTE, true)?;
        let len = usize::try_from(size).map_err(|_| UbKind::OutOfBounds)?;
        if from == to || !self.objects[from].carries_provenance(from_offset..from_offset + len) {
            return Ok(true);
        }
        let arena = self.arena;
        Ok(self.objects[to].provenance_mut(arena).is_ok())
    }

    /// Sets `size` bytes at `destination` to `byte`, or to poison if `byte`
    /// is poison.
    pub(crate) fn fill(
        &mut self,
        destination: RuntimeValue,
        byte: RuntimeValue,
        size: RuntimeValue,
        align: Align,
    ) -> Result<(), Fault> {
        let size = defined_size(size)?;
        if size == 0 {
            return Ok(());
        }
        let (index, offset) = self.resolve(destination, size, align, true)?;
        let (value, tag) = match byte {
            | RuntimeValue::Int(bits) => (truncate_u8(bits), Tag::DATA),
            | _ => (0, Tag::POISON),
        };
        let len = usize::try_from(size).map_err(|_| UbKind::OutOfBounds)?;
        let object = &mut self.objects[index];
        object.bytes[offset..offset + len].fill(value);
        object.tags[offset..offset + len].fill(tag);
        Ok(())
    }

    /// Executes one libatomic buffer operation as one interpreter step. The
    /// interpreter is single-threaded; its trace is a sequentially consistent
    /// execution admitted by every source ordering.
    pub(super) fn atomic_bytes(
        &mut self,
        op: crate::ir::AtomicOp,
        args: &[RuntimeValue],
    ) -> Result<RuntimeValue, Fault> {
        use crate::ir::AtomicOp as A;
        let size = *args.last().expect("verified byte atomic size");
        let count = defined_size(size)?;
        let align = Align::BYTE;
        let copy = |this: &mut Self, to, from| this.copy(to, from, size, align, true);
        match op {
            | A::LoadBytes => copy(self, args[1], args[0])?,
            | A::StoreBytes => copy(self, args[0], args[1])?,
            | A::ExchangeBytes => {
                let temp = self.allocate(ObjectKind::Heap, count, align)?;
                let temp_value = RuntimeValue::Ptr(temp);
                copy(self, temp_value, args[0])?;
                copy(self, args[0], args[1])?;
                copy(self, args[2], temp_value)?;
                self.free(temp.provenance.expect("temporary"));
            },
            | A::CompareExchangeBytes => {
                let (object, object_offset) = self.resolve(args[0], count, align, false)?;
                let (expected, expected_offset) = self.resolve(args[1], count, align, false)?;
                let count = usize::try_from(count).map_err(|_| UbKind::OutOfBounds)?;
                let equal = self.objects[object].bytes[object_offset..object_offset + count]
                    == self.objects[expected].bytes[expected_offset..expected_offset + count];
                if equal {
                    copy(self, args[0], args[2])?;
                } else {
                    copy(self, args[1], args[0])?;
                }
                return Ok(RuntimeValue::Int(u128::from(equal)));
            },
            | _ => unreachable!("byte atomic operation"),
        }
        Ok(RuntimeValue::Poison)
    }

    /// `ptr_add`: offsets `base` by `offset` bytes. With `inbounds`, the
    /// result is poison unless the base and the result both lie within one
    /// live object, at most one past its end, or the offset is zero.
    ///
    /// C99: §6.5.6 paragraph 8, p. 83; PDF p. 95.
    pub(crate) fn ptr_add(
        &self,
        base: RuntimeValue,
        offset: RuntimeValue,
        inbounds: bool,
    ) -> RuntimeValue {
        let (RuntimeValue::Ptr(pointer), RuntimeValue::Int(offset)) = (base, offset) else {
            return RuntimeValue::Poison;
        };
        let offset = truncate_u64(offset) as i64;
        let address = pointer.address.wrapping_add_signed(offset);
        let result = RuntimeValue::Ptr(Pointer {
            address,
            provenance: pointer.provenance,
        });
        if !inbounds || offset == 0 {
            return result;
        }
        let Some(object) = pointer
            .provenance
            .and_then(|provenance| self.live_object(provenance))
        else {
            return RuntimeValue::Poison;
        };
        let end = object.base + object.size as u64;
        let within = |address: u64| (object.base..=end).contains(&address);
        if within(pointer.address)
            && within(address)
            && pointer.address.checked_add_signed(offset).is_some()
        {
            result
        } else {
            RuntimeValue::Poison
        }
    }

    /// The pointer `inttoptr` makes from `address`: with the provenance of
    /// the live object whose range contains it, or none.
    pub(crate) fn pointer_from_address(&self, address: u64) -> Pointer {
        let after = self.live.partition_point(|&(base, _)| base <= address);
        let provenance = after.checked_sub(1).and_then(|position| {
            let (base, index) = self.live[position];
            let object = &self.objects[index as usize];
            (address - base <= object.size as u64)
                .then(|| ObjectRef::new(index as usize, object.generation))
        });
        Pointer {
            address,
            provenance,
        }
    }

    /// Checks an access of `size` bytes through `address` and returns the
    /// object's index and the offset in it.
    fn resolve(
        &self,
        address: RuntimeValue,
        size: u64,
        align: Align,
        write: bool,
    ) -> Result<(usize, usize), Fault> {
        let RuntimeValue::Ptr(pointer) = address else {
            return Err(UbKind::PoisonAddress.into());
        };
        let Some(provenance) = pointer.provenance else {
            return Err(if pointer.address == 0 {
                UbKind::NullDereference
            } else {
                UbKind::NoProvenance
            }
            .into());
        };
        let object = self
            .live_object(provenance)
            .ok_or(UbKind::DanglingPointer)?;
        match object.kind {
            | ObjectKind::UnresolvedGlobal(global) => return Err(Fault::UnknownGlobal(global)),
            | ObjectKind::Function(_)
            | ObjectKind::Labels(_)
            | ObjectKind::VaCursor
            | ObjectKind::Stream(_) => return Err(UbKind::NotData.into()),
            | ObjectKind::ConstantGlobal if write => return Err(UbKind::WriteToConstant.into()),
            | _ => {},
        }
        let offset = pointer.address.wrapping_sub(object.base);
        let len = object.size as u64;
        if offset > len || size > len - offset {
            return Err(UbKind::OutOfBounds.into());
        }
        if !pointer.address.is_multiple_of(align.bytes()) {
            return Err(UbKind::MisalignedAccess.into());
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The offset lies within an object, whose cells are addressable."
        )]
        Ok((provenance.index(), offset as usize))
    }

    /// The object `provenance` names, if that allocation is still live.
    fn live_object(&self, provenance: ObjectRef) -> Option<&Object<'a>> {
        self.objects.get(provenance.index()).filter(|object| {
            object.generation == provenance.generation && object.kind != ObjectKind::Free
        })
    }

    /// The state of the live `va_list` cursor `provenance` names.
    pub(crate) fn cursor(&self, provenance: ObjectRef) -> Option<VaCursor> {
        self.live_object(provenance)
            .filter(|object| object.kind == ObjectKind::VaCursor)
            .map(|object| object.cursor)
    }

    /// Replaces the state of a live `va_list` cursor, to advance it.
    pub(crate) fn set_cursor(&mut self, provenance: ObjectRef, cursor: VaCursor) {
        let object = &mut self.objects[provenance.index()];
        debug_assert!(
            object.kind == ObjectKind::VaCursor,
            "only cursors have cursor state"
        );
        object.cursor = cursor;
    }

    /// Makes the trampoline at `storage`, whose [`TRAMPOLINE_SIZE`] bytes
    /// it overwrites, as the code that calls `func` with `chain` would.
    /// GNU extension: GCC manual, "Nested Functions".
    pub(crate) fn make_trampoline(
        &mut self,
        storage: RuntimeValue,
        func: RuntimeValue,
        chain: RuntimeValue,
    ) -> Result<(), Fault> {
        let func = self.function_at(func)?;
        let size = RuntimeValue::Int(u128::from(TRAMPOLINE_SIZE));
        self.fill(storage, RuntimeValue::Int(0), size, Align::TRAMPOLINE)?;
        let RuntimeValue::Ptr(Pointer {
            address,
            provenance: Some(object),
        }) = storage
        else {
            return Err(UbKind::OutOfBounds.into());
        };
        _ = self.trampolines.insert((object, address), (func, chain));
        Ok(())
    }

    /// The function and static chain of the live trampoline `callee`
    /// addresses, if it addresses one.
    pub(crate) fn trampoline_at(&self, callee: RuntimeValue) -> Option<(FuncId, RuntimeValue)> {
        let RuntimeValue::Ptr(Pointer {
            address,
            provenance: Some(object),
        }) = callee
        else {
            return None;
        };
        _ = self.live_object(object)?;
        self.trampolines.get(&(object, address)).copied()
    }

    /// The function a pointer is the address of.
    pub(crate) fn function_at(&self, callee: RuntimeValue) -> Result<FuncId, Fault> {
        let RuntimeValue::Ptr(pointer) = callee else {
            return Err(UbKind::CallThroughNonFunction.into());
        };
        let object = pointer
            .provenance
            .and_then(|provenance| self.live_object(provenance));
        match object {
            | Some(&Object {
                base,
                kind: ObjectKind::Function(func),
                ..
            }) if base == pointer.address => Ok(func),
            | _ => Err(UbKind::CallThroughNonFunction.into()),
        }
    }

    /// The index of the label of `func` that `target` addresses, if it
    /// addresses one: an `indirect_br` may only continue at such a label.
    pub(crate) fn label_at(&self, target: RuntimeValue, func: FuncId) -> Result<usize, Fault> {
        let RuntimeValue::Ptr(pointer) = target else {
            return Err(UbKind::BranchOnPoison.into());
        };
        let object = pointer
            .provenance
            .and_then(|provenance| self.live_object(provenance));
        match object {
            | Some(&Object {
                base,
                size,
                kind: ObjectKind::Labels(owner),
                ..
            }) if owner == func
                && pointer
                    .address
                    .checked_sub(base)
                    .is_some_and(|offset| offset < size as u64) =>
                usize::try_from(pointer.address - base).map_err(|_| UbKind::IndirectBranch.into()),
            | _ => Err(UbKind::IndirectBranch.into()),
        }
    }
}

impl Memory<'_> {
    #[cfg(test)]
    pub(super) fn backing_cells(&self) -> usize {
        self.objects.iter().map(|object| object.bytes.len()).sum()
    }

    /// Allocates an object of `size` poison bytes and returns a pointer to
    /// its start. Freed storage is reused by capacity class, while logical
    /// bounds, addresses and generations describe this allocation alone.
    /// Unresolved globals reserve only an address range and object record.
    /// C99: §7.20.3.3 paragraph 2, p. 314; PDF p. 326 (indeterminate bytes);
    /// §6.2.4 paragraph 2, p. 32; PDF p. 44 (object lifetime).
    pub(crate) fn allocate(
        &mut self,
        kind: ObjectKind,
        size: u64,
        align: Align,
    ) -> Result<Pointer, Fault> {
        if size > self.max_object_size {
            return Err(Fault::Unsupported(Unsupported::ObjectSize));
        }
        let len = usize::try_from(size).map_err(|_| Fault::Unsupported(Unsupported::ObjectSize))?;
        let capacity = if len == 0 || matches!(kind, ObjectKind::UnresolvedGlobal(_)) {
            0
        } else {
            len.checked_next_power_of_two()
                .ok_or(Fault::Unsupported(Unsupported::ObjectSize))?
        };
        let alignment = align.bytes().max(BASE_ALIGN);
        let base = self
            .next_address
            .checked_next_multiple_of(alignment)
            .ok_or(Fault::Unsupported(Unsupported::AddressSpace))?;
        // Checked before the allocator's state changes, so a refused object
        // leaves the addresses it would have taken unused.
        self.next_address = base
            .checked_add(size)
            .and_then(|end| end.checked_add(OBJECT_GAP))
            .filter(|&next| next < ADDRESS_LIMIT)
            .ok_or(Fault::Unsupported(Unsupported::AddressSpace))?;
        let index = if let Some(&head) = self.free.get(&capacity) {
            let index = head as usize;
            let object = &mut self.objects[index];
            match object.next_free {
                | Some(next) => _ = self.free.insert(capacity, next.get() - 1),
                | None => _ = self.free.remove(&capacity),
            }
            object.base = base;
            object.kind = kind;
            object.size = len;
            object.next_free = None;
            object.bytes.fill(0);
            object.tags.fill(Tag::POISON);
            index
        } else {
            if self.objects.len() >= u32::MAX as usize - 1 {
                return Err(Fault::Unsupported(Unsupported::AddressSpace));
            }
            // A failure to get the tags drops the bytes, which returns them.
            let bytes = filled(self.arena, capacity, 0)?;
            let tags = filled(self.arena, capacity, Tag::POISON)?;
            self.objects.push(Object {
                base,
                generation: 0,
                kind,
                size: len,
                bytes: bytes.leak(),
                tags: tags.leak(),
                provenance: &mut [],
                next_free: None,
                cursor: VaCursor::default(),
            });
            self.objects.len() - 1
        };
        #[expect(
            clippy::cast_possible_truncation,
            reason = "The object count was checked against u32::MAX above."
        )]
        self.live.push((base, index as u32));
        Ok(Pointer {
            address:    base,
            provenance: Some(ObjectRef::new(index, self.objects[index].generation)),
        })
    }

    /// The address the next allocation starts from. Addresses only grow, so
    /// it separates every object allocated so far from every later one. It
    /// is below [`ADDRESS_LIMIT`].
    pub(crate) const fn next_address(&self) -> u64 {
        self.next_address
    }

    /// Frees the live object `provenance` names, so every pointer to it
    /// dangles.
    pub(crate) fn free(&mut self, provenance: ObjectRef) {
        let index = provenance.index();
        let object = &mut self.objects[index];
        debug_assert!(
            object.generation == provenance.generation && object.kind != ObjectKind::Free,
            "only live objects are freed"
        );
        object.generation = object.generation.wrapping_add(1);
        object.kind = ObjectKind::Free;
        let len = object.bytes.len();
        let base = object.base;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Object indices fit in u32; `allocate` checks."
        )]
        let raw = index as u32;
        object.next_free = self
            .free
            .insert(len, raw)
            .map(|next| NonZeroU32::new(next + 1).expect("an index plus one is nonzero"));
        if let Ok(position) = self.live.binary_search_by_key(&base, |&(base, _)| base) {
            _ = self.live.remove(position);
        }
    }

    /// The number of the live stream `pointer` points to the start of.
    pub(crate) fn stream_at(&self, pointer: RuntimeValue) -> Option<u32> {
        let pointer = pointer.as_pointer()?;
        match self.live_object(pointer.provenance?)? {
            | &Object {
                base,
                kind: ObjectKind::Stream(stream),
                ..
            } if base == pointer.address => Some(stream),
            | _ => None,
        }
    }

    /// Records the program's object for the C library's `object`.
    pub(crate) fn set_library_object(&mut self, object: LibraryObject, pointer: Pointer) {
        self.library_objects[object as usize] = Some(pointer);
    }

    /// The program's object for the C library's `object`, if it declares
    /// one.
    pub(crate) fn library_object(&self, object: LibraryObject) -> Option<Pointer> {
        self.library_objects[object as usize]
    }

    /// The `FILE` object of standard stream `stream` (0 to 2), made the
    /// first time anything asks for it.
    pub(crate) fn standard_stream(&mut self, stream: u32) -> Result<Pointer, Fault> {
        let slot = usize::try_from(stream).map_err(|_| UbKind::InvalidStream)?;
        if let Some(Some(pointer)) = self.standard_streams.get(slot) {
            return Ok(*pointer);
        }
        let pointer = self.allocate(ObjectKind::Stream(stream), 0, Align::BYTE)?;
        *self
            .standard_streams
            .get_mut(slot)
            .ok_or(UbKind::InvalidStream)? = Some(pointer);
        Ok(pointer)
    }

    /// `free`: releases a heap allocation. Freeing null does nothing;
    /// freeing anything but the start of a live heap object is undefined.
    ///
    /// C99: §7.20.3.2 paragraph 2, pp. 313-314; PDF pp. 325-326.
    pub(crate) fn free_heap(&mut self, pointer: RuntimeValue) -> Result<(), Fault> {
        let RuntimeValue::Ptr(pointer) = pointer else {
            return Err(UbKind::PoisonInHostCall.into());
        };
        if pointer == Pointer::NULL {
            return Ok(());
        }
        let provenance = pointer.provenance.ok_or(UbKind::InvalidFree)?;
        match self.live_object(provenance) {
            | Some(object) if object.kind == ObjectKind::Heap && object.base == pointer.address => {
                self.free(provenance);
                Ok(())
            },
            | _ => Err(UbKind::InvalidFree.into()),
        }
    }

    /// The size of the live heap allocation `pointer` points to the start
    /// of, as `realloc` needs it; anything else is undefined, as for `free`.
    ///
    /// C99: §7.20.3.4 paragraphs 2-3, p. 314; PDF p. 326.
    pub(crate) fn heap_size(&self, pointer: RuntimeValue) -> Result<u64, Fault> {
        let RuntimeValue::Ptr(pointer) = pointer else {
            return Err(UbKind::PoisonInHostCall.into());
        };
        let provenance = pointer.provenance.ok_or(UbKind::InvalidFree)?;
        match self.live_object(provenance) {
            | Some(object) if object.kind == ObjectKind::Heap && object.base == pointer.address =>
                Ok(object.size as u64),
            | _ => Err(UbKind::InvalidFree.into()),
        }
    }

    /// Writes `bytes` at the start of a fresh object and zeros after them,
    /// as a global's initializer does.
    pub(crate) fn initialize(&mut self, pointer: Pointer, bytes: &[u8]) {
        let index = pointer.provenance.expect("a fresh object").index();
        let object = &mut self.objects[index];
        let size = object.size;
        let written = bytes.len().min(size);
        object.bytes[..written].copy_from_slice(&bytes[..written]);
        object.bytes[written..size].fill(0);
        object.tags[..size].fill(Tag::DATA);
    }

    /// Writes a pointer into a fresh object at `offset`, as a relocation
    /// does, ignoring alignment and constness.
    pub(crate) fn relocate(
        &mut self,
        object: Pointer,
        offset: u64,
        value: Pointer,
    ) -> Result<(), Fault> {
        let index = object.provenance.expect("a fresh object").index();
        let arena = self.arena;
        let object = &mut self.objects[index];
        let size = object.size;
        let place = |position: u64| {
            usize::try_from(offset + position)
                .ok()
                .filter(|&place| place < size)
        };
        if value.provenance.is_some() || !object.provenance.is_empty() {
            let provenance = object.provenance_mut(arena)?;
            for place in (0..8).filter_map(place) {
                provenance[place] = value.provenance;
            }
        }
        for position in 0..8 {
            if let Some(place) = place(position) {
                object.bytes[place] = truncate_u8(u128::from(value.address >> (8 * position)));
                object.tags[place] = Tag::FRAGMENT + truncate_u8(u128::from(position));
            }
        }
        Ok(())
    }

    /// Writes defined bytes into a fresh object at `offset`, as a label
    /// difference relocation does, ignoring alignment and constness.
    pub(crate) fn initialize_bytes(&mut self, object: Pointer, offset: u64, bytes: &[u8]) {
        let index = object.provenance.expect("a fresh object").index();
        let object = &mut self.objects[index];
        for (position, &byte) in bytes.iter().enumerate() {
            if let Some(place) = usize::try_from(offset + position as u64)
                .ok()
                .filter(|&place| place < object.size)
            {
                object.bytes[place] = byte;
                object.tags[place] = Tag::DATA;
            }
        }
    }

    /// Appends the bytes of the C string at `pointer` to `out`, without its
    /// terminating null.
    ///
    /// C99: §7.1.1 paragraph 1, p. 164; PDF p. 176.
    pub(crate) fn read_c_string(
        &self,
        pointer: RuntimeValue,
        out: &mut ArenaVec<'_, u8>,
    ) -> Result<(), Fault> {
        let (index, offset) = self.resolve(pointer, 0, Align::BYTE, false)?;
        let object = &self.objects[index];
        for place in offset..object.size {
            if object.tags[place] == Tag::POISON {
                return Err(UbKind::PoisonInHostCall.into());
            }
            let byte = object.bytes[place];
            if byte == 0 {
                return Ok(());
            }
            out.push(byte);
        }
        Err(UbKind::OutOfBounds.into())
    }
}

/// The size operand of a `copy` or `fill`.
fn defined_size(size: RuntimeValue) -> Result<u64, Fault> {
    match size {
        | RuntimeValue::Int(bits) => Ok(truncate_u64(bits)),
        | _ => Err(UbKind::PoisonAddress.into()),
    }
}

#[expect(clippy::cast_possible_truncation, reason = "Truncation is the intent.")]
const fn truncate_u8(bits: u128) -> u8 {
    bits as u8
}

#[expect(clippy::cast_possible_truncation, reason = "Truncation is the intent.")]
pub(super) const fn truncate_u16(bits: u128) -> u16 {
    bits as u16
}

#[expect(clippy::cast_possible_truncation, reason = "Truncation is the intent.")]
const fn truncate_u32(bits: u128) -> u32 {
    bits as u32
}

#[expect(clippy::cast_possible_truncation, reason = "Truncation is the intent.")]
pub(super) const fn truncate_u64(bits: u128) -> u64 {
    bits as u64
}

impl<'a> Memory<'a> {
    /// Empty memory whose objects live in `arena`.
    pub(crate) fn new(arena: &'a Bump, max_object_size: u64) -> Self {
        Self {
            arena,
            objects: ArenaVec::new_in(arena),
            live: ArenaVec::new_in(arena),
            free: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, arena),
            next_address: FIRST_ADDRESS,
            max_object_size,
            standard_streams: [None; 3],
            library_objects: [None; 1],
            trampolines: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, arena),
        }
    }
}

/// Allocation failures the tests inject on their own thread.
#[cfg(test)]
pub(super) mod failures {
    use std::cell::Cell;

    thread_local! {
        /// The largest object that may get a provenance array.
        pub(in crate::backend::interpreter) static PROVENANCE_LIMIT: Cell<usize> =
            const { Cell::new(usize::MAX) };
        /// How many more byte or tag arrays may be had, if limited.
        pub(in crate::backend::interpreter) static FILLS_LEFT: Cell<Option<usize>> =
            const { Cell::new(None) };
    }
}
