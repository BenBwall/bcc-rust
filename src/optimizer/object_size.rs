//! Object-size queries answered after inlining, as GCC's object-size pass
//! and LLVM's `llvm.objectsize` answer them. Read [`resolve_object_sizes`],
//! then [`walk`] and [`runtime_plan`].
//!
//! Semantic analysis answers `__builtin_object_size (p, mode)` and
//! `__builtin_dynamic_object_size` itself when the C expression names its
//! object; otherwise, in a function, lowering emits an `object_size` of the
//! pointer value. Fortify wrappers such as glibc's `memcpy` ask about their
//! parameter, whose object only expanding the `always_inline` call reveals.
//! Lowering also passes each pointer argument of an `always_inline` call
//! through a `subobject` that records the closest surrounding subobject the
//! argument names, which the IR's addresses do not record and modes 1 and 3
//! need. The hint closest to a query decides: an argument that is the
//! caller's own parameter offset by pointer arithmetic gets none, so its
//! caller's hint still answers, and any other argument whose subobject
//! semantic analysis cannot size gets one saying it is unknown, so that no
//! hint from further out answers across a member access that narrowed it.
//! A mode 1 or 3 query of anything but such a parameter is answered as
//! unknown in lowering.
//!
//! [`resolve_object_sizes`] runs after the always-inline expansion, for
//! every back end and at every optimization level. It walks each query's
//! pointer back through `ptr_add`, `subobject`, `select` and block
//! parameters to the objects it may point into, and answers from their
//! sizes; an `allocated` hint, which lowering passes the result of a GNU
//! `alloc_size` function through, names an object of its size. Then it
//! drops the hints and folds the code that tested the answers. A query it
//! cannot answer gets the answer for an unknown object: `(size_t) -1` for
//! modes 0 and 1, and 0 for modes 2 and 3. No answer exceeds the bytes the
//! pointer has left in its object (or, for modes 1 and 3, in its subobject), so
//! a checked call never accepts a write the object cannot hold.
//!
//! For `char a[4]` and a wrapper `w (char *p)` returning
//! `__builtin_object_size (p + 1, 1)`, the expanded call is
//!
//! ```text
//! v0 = stack_addr slot0             ; a, 4 bytes
//! v1 = iconst.i64 4
//! v2 = subobject v0, v1             ; the argument `a` names a 4-byte object
//! v3 = iconst.i64 1
//! v4 = ptr_add inbounds v2, v3
//! v5 = object_size.i64 v4, 1        ; becomes iconst.i64 3
//! ```
//!
//! GNU extension: GCC manual, "Object Size Checking".

mod placement;
mod shadows;

use super::{
    MAX_ROUNDS,
    OptimizationReport,
    always_inline,
    dce,
    draft::{
        Constant,
        Draft,
    },
    fold,
    simplify_cfg,
};
use crate::{
    ir::{
        Block,
        Body,
        Entity,
        FuncId,
        Inst,
        InstData,
        InstFlags,
        IntCC,
        Linkage,
        Module,
        ObjectSizeQuery,
        Opcode,
        Type,
        Value,
        ValueDef,
    },
    util::bump::{
        ArenaVec,
        Bump,
    },
};

/// The size a `subobject` hint gives when the closest subobject is not
/// known: the hints further out, which a member access may have narrowed,
/// no longer answer for the pointer.
const UNKNOWN_SUBOBJECT: u64 = ObjectSizeQuery::UNKNOWN_SUBOBJECT;

/// The size a `subobject` hint gives when the complete object stands in for
/// the closest subobject (GCC's flexible array members, `[]`).
const WHOLE_SUBOBJECT: u64 = ObjectSizeQuery::WHOLE_SUBOBJECT;

/// What a `subobject` hint's size says about the closest subobject.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hint {
    /// A subobject of this many bytes from the hinted pointer on.
    Bytes(u64),
    /// A trailing array of this many declared bytes that may run past its
    /// bound: the complete object bounds the most bytes, and the declared
    /// array the fewest, as the object may hold more structures after it.
    Widened(u64),
    /// The complete object (a flexible array member's).
    Whole,
    /// Not known.
    Unknown,
}

impl Hint {
    fn of(size: u64) -> Self {
        match size {
            | UNKNOWN_SUBOBJECT => Self::Unknown,
            | WHOLE_SUBOBJECT => Self::Whole,
            | _ if size & ObjectSizeQuery::WIDENED_SUBOBJECT != 0 =>
                Self::Widened(size & !ObjectSizeQuery::WIDENED_SUBOBJECT),
            | _ => Self::Bytes(size),
        }
    }

    /// The subobject's declared bytes a query in `query`'s mode bounds the
    /// pointer by, `Ok(None)` when the complete object alone does, and
    /// `Err(())` when nothing is known.
    fn bytes(self, query: ObjectSizeQuery) -> Result<Option<u64>, ()> {
        match self {
            | Self::Bytes(bytes) => Ok(Some(bytes)),
            | Self::Widened(bytes) if query.minimum() => Ok(Some(bytes)),
            | Self::Widened(_) | Self::Whole => Ok(None),
            | Self::Unknown => Err(()),
        }
    }
}

/// How many values one query's walk visits before it gives up and answers
/// as for an unknown object; loops reach it through their block parameters.
const WALK_LIMIT: usize = 64;

/// Answers every `object_size` in `module` and removes every `subobject`.
///
/// First the calls of `always_inline` functions that ask (or call one that
/// asks) are expanded where the LLVM back end would otherwise leave them
/// to LLVM ([`always_inline::expand_object_size_wrappers`]); the other back
/// ends had them expanded already. Each function is then answered in
/// rounds: a query whose walk meets only constant offsets is answered, and
/// `fold` makes the offsets computed from answered queries constant for
/// the next round (a wrapper may offset its pointer by another query's
/// answer). The queries left are answered with runtime arithmetic when
/// dynamic, else as for an unknown object.
pub(crate) fn resolve_object_sizes(
    module: &mut Module<'_>,
    library: bool,
    gcc: bool,
    scratch: &Bump,
) {
    if !module
        .functions()
        .any(|(_, function)| function.body.as_ref().is_some_and(has_size_facts))
    {
        return;
    }
    always_inline::expand_object_size_wrappers(module, scratch);
    let strlen = library_strlen(module, library);
    let functions = scratch.alloc_slice_fill_iter(
        module
            .functions()
            .filter(|(_, function)| function.body.as_ref().is_some_and(has_size_facts))
            .map(|(func, _)| func),
    );
    let mut function_scratch = Bump::new();
    for &func in &*functions {
        resolve_function(module, func, library, gcc, strlen, &function_scratch);
        function_scratch.reset();
    }
}

/// The C library's `strlen`, declared as `size_t strlen (const char *)` if
/// the unit has no such name, when a hosted unit's function both copies a
/// string with `strdup` and asks a dynamic query, which may need its
/// length at run time; `None` otherwise, or when the name is taken by
/// anything else. Its identifier is reserved with external linkage.
/// `size_t` has the width of a pointer: 32 bits on wasm32, where an `i64`
/// result made the module invalid.
/// C99: §7.21.6.3, p. 334; PDF p. 346; §7.1.3p1, p. 166; PDF p. 178.
fn library_strlen(module: &mut Module<'_>, library: bool) -> Option<FuncId> {
    let copies = module.functions().any(|(_, function)| {
        function.body.as_ref().is_some_and(|body| {
            body.blocks().any(|block| {
                body.block_insts(block)
                    .iter()
                    .any(|&inst| match *body.inst(inst) {
                        | InstData::ObjectSize { query, .. } => query.dynamic(),
                        | _ => false,
                    })
            })
        })
    }) && module
        .functions()
        .any(|(_, function)| function.name == "strdup" && function.body.is_none());
    if !library || !copies {
        return None;
    }
    let size = if module.pointer_bytes() == 4 {
        Type::I32
    } else {
        Type::I64
    };
    let wanted = module.intern(crate::ir::Signature {
        params:           &[Type::Ptr],
        result:           Some(size),
        variadic:         false,
        variadic_fixed:   None,
        aggregates:       &[],
        extensions:       &[],
        result_extension: None,
        noundef:          &[],
        result_noundef:   false,
        variadic_noundef: false,
        chain:            false,
    });
    match module.symbol("strlen") {
        | None => Some(module.declare_function("strlen", wanted, Linkage::External)),
        | Some(crate::ir::Symbol::Function(func))
            if module.function(func).linkage == Linkage::External
                && module.function(func).body.is_none()
                && module.function_signature(func).params == [Type::Ptr]
                && module.function_signature(func).result == Some(size) =>
            Some(func),
        | Some(_) => None,
    }
}

/// Whether `body` has an `object_size` or a size hint.
pub(super) fn has_size_facts(body: &Body<'_>) -> bool {
    body.blocks().any(|block| {
        body.block_insts(block).iter().any(|&inst| {
            matches!(
                body.inst(inst).opcode(),
                Opcode::ObjectSize | Opcode::Subobject | Opcode::Allocated
            )
        })
    })
}

/// Whether `body` asks an `object_size`.
pub(super) fn has_queries(body: &Body<'_>) -> bool {
    body.blocks().any(|block| {
        body.block_insts(block)
            .iter()
            .any(|&inst| body.inst(inst).opcode() == Opcode::ObjectSize)
    })
}

/// Answers the queries of one function, drops its hints, and folds what
/// the answers decide. These rewrites are not counted against
/// `--opt-bisect-limit`, as the answers are part of the program's meaning.
fn resolve_function(
    module: &mut Module<'_>,
    func: FuncId,
    library: bool,
    gcc: bool,
    strlen: Option<FuncId>,
    scratch: &Bump,
) {
    let Some(body) = module.function_mut(func).body.take() else {
        return;
    };
    let signature = module.function_signature(func);
    let mut draft = Draft::lift(&body, scratch);
    draft.adopt_floating_rules(module);
    let mut report = OptimizationReport::new(None);
    let objects = Objects {
        module,
        library,
        duplicates: true,
        gcc,
        strlen,
        edges: &[],
    };
    for _ in 0..MAX_ROUNDS {
        if !answer_queries(&mut draft, objects, false)
            || !fold::run(&mut draft, signature, &mut report)
        {
            break;
        }
    }
    _ = answer_queries(&mut draft, objects, true);
    remove_subobjects(&mut draft);
    for _ in 0..MAX_ROUNDS {
        let round = fold::run(&mut draft, signature, &mut report)
            | simplify_cfg::run(&mut draft, &mut report)
            | dce::run(&mut draft, &mut report);
        if !round {
            break;
        }
    }
    draft.sweep();
    draft.lower(module, func);
}

/// Answers the queries [`walk`] can answer with a constant; with `last`,
/// every other query too. Returns whether it answered any.
fn answer_queries(draft: &mut Draft<'_, '_>, objects: Objects<'_, '_>, last: bool) -> bool {
    let scratch = draft.scratch;
    let mut edges = ArenaVec::new_in(scratch);
    for from in draft.alive_blocks() {
        for (number, edge) in draft.block(from).term.edges().enumerate() {
            edges.push((
                edge.target,
                from,
                u32::try_from(number).expect("a block has fewer than 2^32 edges"),
            ));
        }
    }
    edges.sort_by_key(|&(target, ..)| target.index());
    let objects = Objects {
        edges: &edges,
        ..objects
    };
    let mut placement = placement::Placement::new(scratch);
    let answered = answer_each(draft, objects, &mut placement, last);
    placement.apply(draft);
    answered
}

/// [`answer_queries`] once its edge index and placement are made.
fn answer_each(
    draft: &mut Draft<'_, '_>,
    objects: Objects<'_, '_>,
    placement: &mut placement::Placement<'_>,
    last: bool,
) -> bool {
    let mut queries = ArenaVec::new_in(draft.scratch);
    for block in draft.alive_blocks() {
        for &inst in &draft.block(block).insts {
            if !draft.is_removed(inst)
                && draft.inst_constant(inst).is_none()
                && let InstData::ObjectSize { ty, query, ptr } = *draft.inst(inst)
            {
                queries.push((inst, ty, query, ptr));
            }
        }
    }
    let mut answered = false;
    for (inst, ty, query, ptr) in queries {
        let answer = match walk(draft, objects, ptr, query, last) {
            | Walk::Known(bytes) => u128::from(bytes),
            | _ if !last => continue,
            | Walk::Variable { branched: false } if query.dynamic() && ty == Type::I64 => {
                if let Some(plan) = runtime_plan(draft, objects, ptr, query) {
                    emit_runtime(draft, placement, inst, query, &plan);
                    answered = true;
                    continue;
                }
                if shadows::traceable(draft, objects, ptr, query) {
                    shadows::emit(draft, objects, placement, inst, ptr, query);
                    answered = true;
                    continue;
                }
                query.unknown(ty)
            },
            // A dynamic query of a pointer into one of several objects,
            // or into one at an offset a loop steps, answers for the one
            // the pointer reaches at run time.
            | Walk::Unknown | Walk::Variable { .. }
                if query.dynamic()
                    && ty == Type::I64
                    && shadows::traceable(draft, objects, ptr, query) =>
            {
                shadows::emit(draft, objects, placement, inst, ptr, query);
                answered = true;
                continue;
            },
            | Walk::Unknown | Walk::Variable { .. } => query.unknown(ty),
        };
        draft.set_constant(inst, Constant::Int(ty, answer.min(ty.mask())));
        answered = true;
    }
    answered
}

/// What [`walk`] found.
#[expect(
    variant_size_differences,
    reason = "A walk's result is returned once per query, never stored."
)]
enum Walk {
    /// Every object the pointer may point into, and the offset into it,
    /// is known: the combined answer.
    Known(u64),
    /// Some object is not known, or the walk gave up.
    Unknown,
    /// Some offset or size is a runtime value: a dynamic query of a single
    /// path (not `branched` through a `select` or a block parameter) can
    /// compute its answer ([`runtime_plan`]).
    Variable { branched: bool },
}

/// One pointer the walk still has to follow: `value`, which the queried
/// pointer lies `offset` bytes past, and the closest subobject a
/// `subobject` hint met on the way names (its size, and the queried
/// pointer's offset from the hinted one).
#[derive(Clone, Copy, PartialEq, Eq)]
struct Path {
    value:     Value,
    offset:    i128,
    subobject: Option<(u64, i128)>,
    /// A runtime offset lies between the hinted subobject and the object:
    /// `offset` no longer locates the pointer in the object, only in the
    /// subobject ([`left`]).
    adrift:    bool,
    /// The runtime offsets a static query met on the way, on top of
    /// `offset` ([`Drift`]).
    drift:     Drift,
}

/// Runtime offsets a static query's walk passed, which it bounds instead of
/// computing: `forward` when one may be positive (a pointer only moved
/// forward has no more bytes left than at `offset`), `backward` when a
/// loop steps it back (a pointer still in its object has no more bytes
/// left than the whole object), `lost` when an offset of unknown sign
/// moves it, which GCC answers as unknown in modes 0 and 1. C99 §6.5.6p8:
/// pointer arithmetic stays within the array object (or one past it), so
/// no bound is exceeded by a program whose behavior is defined.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Drift {
    forward:  bool,
    backward: bool,
    lost:     bool,
}

/// Follows `ptr` back to the objects it may point into, with constant
/// offsets, and combines the bytes left in each: the most for modes 0 and
/// 1, the fewest for 2 and 3, as GCC combines the arms of a conditional for
/// `__builtin_object_size`. A dynamic query whose alternatives differ is
/// not answered here: it answers for the object the pointer reaches at run
/// time ([`shadows`]), and no single constant is right for every one.
/// An explicit stack replaces recursion through `select` operands and the
/// arguments block parameters receive.
///
/// In the `last` round a static query bounds the runtime offsets and loops
/// it meets ([`Drift`]); earlier rounds wait, as `fold` may yet make an
/// offset constant.
fn walk(
    draft: &Draft<'_, '_>,
    objects: Objects<'_, '_>,
    ptr: Value,
    query: ObjectSizeQuery,
    last: bool,
) -> Walk {
    let bounds = last && !query.dynamic() && objects.gcc;
    let mut stack = ArenaVec::new_in(draft.scratch);
    stack.push(Path {
        value:     ptr,
        offset:    0,
        subobject: None,
        adrift:    false,
        drift:     Drift::default(),
    });
    // The block parameter paths already followed, with the offset first
    // seen: one reached again at the same offset (a loop that passes its
    // pointer on unchanged) adds no object, and at another (a loop that
    // steps it) moves every pointer the loop reaches forward or back.
    let mut visited: ArenaVec<'_, (Path, i128)> = ArenaVec::new_in(draft.scratch);
    let mut looped = Drift::default();
    // The objects reached, answered once every loop is known.
    let mut reached = ArenaVec::new_in(draft.scratch);
    let mut combined: Option<u64> = None;
    // A dynamic query answers for the object the pointer points into at run
    // time; the most or fewest of different objects' bytes would overstate
    // or understate it, so differing alternatives leave it unknown.
    let mut differ = false;
    let mut unknown = false;
    let mut variable = false;
    let mut branched = false;
    let mut steps = 0;
    while let Some(path) = stack.pop() {
        steps += 1;
        if steps > WALK_LIMIT {
            return Walk::Unknown;
        }
        let value = draft.resolve(path.value);
        let object = match draft.value_def(value) {
            | ValueDef::Param(block, index) if block != Draft::entry() => {
                branched = true;
                let path = Path { value, ..path };
                // Paths that differ only in their offset take the same
                // edges; a loop steps the offset each time round.
                let key = Path {
                    offset: 0,
                    subobject: path.subobject.map(|(size, _)| (size, 0)),
                    drift: Drift::default(),
                    ..path
                };
                if let Some(&(_, first)) = visited.iter().find(|(seen, _)| *seen == key) {
                    let step = path.offset - first;
                    if step != 0 || path.drift != Drift::default() {
                        if bounds {
                            looped.forward |= step > 0 || path.drift.forward;
                            looped.backward |= step < 0 || path.drift.backward;
                            looped.lost |= path.drift.lost;
                        } else {
                            variable = true;
                        }
                    }
                    continue;
                }
                visited.push((key, path.offset));
                let before = stack.len();
                for (from, number) in incoming(objects, block) {
                    if let Some(arg) = edge_arg(draft, from, number, index) {
                        stack.push(Path { value: arg, ..path });
                    }
                }
                if stack.len() != before {
                    continue;
                }
                Object::Unknown
            },
            | ValueDef::Param(..) => Object::Unknown,
            | ValueDef::Result(inst) if draft.inst_constant(inst).is_some() => Object::Unknown,
            | ValueDef::Result(inst) => match *draft.inst(inst) {
                | InstData::Binary {
                    opcode: Opcode::PtrAdd,
                    args: [base, delta],
                    ..
                } => {
                    match draft
                        .constant(delta)
                        .and_then(signed)
                        .and_then(|delta| path.offset.checked_add(delta))
                    {
                        | Some(offset) => stack.push(Path {
                            value: base,
                            offset,
                            ..path
                        }),
                        // Past the closest subobject's hint a runtime offset
                        // moves the subobject within its object, not the
                        // pointer within the subobject.
                        | None if query.subobject() && hinted(path) => stack.push(Path {
                            value: base,
                            adrift: true,
                            ..path
                        }),
                        // A static query bounds a runtime offset.
                        | None if bounds => stack.push(Path {
                            value: base,
                            drift: Drift {
                                forward: true,
                                lost: path.drift.lost || !non_negative(draft, delta),
                                ..path.drift
                            },
                            ..path
                        }),
                        | None => variable = true,
                    }
                    continue;
                },
                | InstData::Binary {
                    opcode: Opcode::Subobject,
                    args: [base, size],
                    ..
                } => {
                    let subobject = path.subobject.or_else(|| match draft.constant(size) {
                        | Some(Constant::Int(_, bytes)) =>
                            u64::try_from(bytes).ok().map(|bytes| (bytes, path.offset)),
                        | _ => None,
                    });
                    stack.push(Path {
                        value: base,
                        subobject,
                        ..path
                    });
                    continue;
                },
                | InstData::Select {
                    args: [_, yes, no], ..
                } => {
                    branched = true;
                    stack.push(Path { value: yes, ..path });
                    stack.push(Path { value: no, ..path });
                    continue;
                },
                | InstData::Call { .. } if let Some((arg, step)) = returned(draft, objects, inst) =>
                {
                    match step.and_then(|step| path.offset.checked_add(step)) {
                        | Some(offset) => stack.push(Path {
                            value: arg,
                            offset,
                            ..path
                        }),
                        // An unknown count of bytes past the destination.
                        | None if bounds => stack.push(Path {
                            value: arg,
                            drift: Drift {
                                forward: true,
                                ..path.drift
                            },
                            ..path
                        }),
                        | None => variable = true,
                    }
                    continue;
                },
                | _ => allocation(draft, objects, inst, last).for_query(query),
            },
        };
        // A copy of an unknown string is sized at run time
        // ([`shadows::emit`]).
        if matches!(object, Object::Range { most: None, .. })
            && query.dynamic()
            && objects.strlen.is_some()
        {
            variable = true;
            continue;
        }
        if matches!(object, Object::Runtime(_)) && !path.adrift {
            // A static subobject query answers from the hinted subobject,
            // as for an object it does not know (an element of a variable
            // length array exists if the program indexes it).
            if bounds && query.subobject() && hinted(path) {
                reached.push((Object::Unknown, path));
            } else {
                variable = true;
            }
            continue;
        }
        reached.push((object, path));
    }
    for &(object, path) in &reached {
        let path = Path {
            drift: Drift {
                forward:  path.drift.forward || looped.forward,
                backward: path.drift.backward || looped.backward,
                lost:     path.drift.lost || looped.lost,
            },
            ..path
        };
        let bytes = match object {
            | Object::Bytes(size) => left(query, size, path),
            | Object::Runtime(_) => left(query, u64::MAX, path),
            | Object::Range { least, .. } if query.minimum() => left(query, least, path),
            | Object::Range {
                most: Some(most), ..
            } => left(query, most, path),
            | Object::Range { most: None, .. } | Object::Unknown => subobject_left(query, path),
        };
        match bytes {
            | Some(bytes) => {
                differ |= combined.is_some_and(|other| other != bytes);
                combined = Some(combined.map_or(bytes, |other| {
                    if query.minimum() {
                        other.min(bytes)
                    } else {
                        other.max(bytes)
                    }
                }));
            },
            | None => unknown = true,
        }
    }
    if variable {
        Walk::Variable { branched }
    } else if unknown || (differ && query.dynamic()) {
        Walk::Unknown
    } else {
        combined.map_or(Walk::Unknown, Walk::Known)
    }
}

/// The bytes a path that reached an object of `size` bytes has left, or
/// `None` if the query needs a subobject no hint named. A path that met no
/// hint, or one for the complete object, designates the complete object:
/// lowering hints every address that narrows its object, under GCC's rules
/// in a unit that asks in modes 1 and 3, and under Clang's every pointer
/// argument of the wrappers that ask (whose own parameters pass their
/// callers' hints on).
///
/// A pointer outside its hinted subobject (before its start, or more than
/// one past its end) designates its complete object for the most bytes,
/// as `container_of` computes the structure from a member's address: the
/// hint is dropped. The fewest bytes of the subobject are then none.
///
/// A path `adrift` lies at an unknown position in the object, inside its
/// hinted subobject (an element at a runtime index): the subobject's bytes
/// answer both modes, as for an object the walk does not know, since an
/// element the program indexes exists whole.
fn left(query: ObjectSizeQuery, size: u64, path: Path) -> Option<u64> {
    if path.adrift {
        return subobject_left(query, path);
    }
    let whole = bounded(query, size, path.offset, path.drift);
    if !query.subobject() {
        return whole;
    }
    let Some((hint, offset)) = path.subobject else {
        return whole;
    };
    match Hint::of(hint).bytes(query) {
        | Err(()) => None,
        | Ok(None) => whole,
        | Ok(Some(bytes)) if query.minimum() =>
            Some(bounded(query, bytes, offset, path.drift)?.min(whole?)),
        | Ok(Some(bytes)) => match bounded(query, bytes, offset, path.drift) {
            | Some(sub) if within(bytes, offset, path.drift) =>
                Some(whole.map_or(sub, |whole| sub.min(whole))),
            | _ => whole,
        },
    }
}

/// Whether a pointer `offset` bytes into `bytes` lies within them or one
/// past their end: the known part of its offset must, as runtime offsets
/// that stay within the subobject cannot move a pointer that starts
/// outside it back in (C99 §6.5.6p8); one of unknown sign may.
fn within(bytes: u64, offset: i128, drift: Drift) -> bool {
    !drift.lost && (0..=i128::from(bytes)).contains(&offset)
}

/// Whether a hint on `path` names its closest subobject (not the complete
/// object).
fn hinted(path: Path) -> bool {
    path.subobject
        .is_some_and(|(hint, _)| Hint::of(hint) != Hint::Whole)
}

/// The bytes left in the closest subobject a hint on the path named, for
/// modes 1 and 3 of an object the walk does not know; the hint closest to
/// the query names it. One that names none, or the complete object, or a
/// position outside the subobject (more than one past its end, or before
/// its start, as `container_of` computes) leaves the most bytes unknown and
/// the fewest none.
fn subobject_left(query: ObjectSizeQuery, path: Path) -> Option<u64> {
    let (hint, offset) = path.subobject.filter(|_| query.subobject())?;
    // A widened trailing array of an object not known may hold fewer than
    // its declared bytes (an allocation shorter than the structure).
    if matches!(Hint::of(hint), Hint::Widened(_)) {
        return None;
    }
    let bytes = Hint::of(hint).bytes(query).ok()??;
    if !query.minimum() && !within(bytes, offset, path.drift) {
        return None;
    }
    bounded(query, bytes, offset, path.drift)
}

/// The bytes left from `offset` in `size` bytes, bounded over the runtime
/// offsets `drift` adds: the most at `offset` when the pointer only moved
/// forward, the whole `size` when a loop may have moved it back (it stays
/// in the object, C99 §6.5.6p8, p. 83; PDF p. 95), and none known after an
/// offset of unknown sign; the fewest at `offset` when it only moved back,
/// and none once it may have moved forward. A pointer known to lie before
/// the start leaves the most unknown (the analysis may have mis-modeled
/// the arithmetic that put it there) and the fewest none; one past the end
/// leaves none, and more than one past it none only at an exactly known
/// offset (a range there leaves the most unknown, for the same reason).
fn bounded(query: ObjectSizeQuery, size: u64, offset: i128, drift: Drift) -> Option<u64> {
    Some(match (query.minimum(), drift) {
        | (false, Drift { lost: true, .. }) => return None,
        | (false, Drift { backward: true, .. }) => size,
        // More than one past the end, the pointer has none of the object
        // left only at an offset known exactly; a range of offsets may be
        // the walk's mis-model of the arithmetic, as before the start.
        | (false, Drift { forward: true, .. }) if offset > i128::from(size) => return None,
        // Moved forward from before the start, the pointer is in the
        // object by now.
        | (false, Drift { forward: true, .. }) => remaining(size, offset.max(0)),
        | (false, _) if offset < 0 => return None,
        // Moved forward by an unknown count, the pointer may be at the end.
        | (true, Drift { forward: true, .. }) => 0,
        // Moved only back, it has at least the bytes it had.
        | _ => remaining(size, offset),
    })
}

/// Whether the `i64` offset `value` is never negative: a constant that is
/// not, a zero extension, or arithmetic on such values that cannot wrap as
/// a signed value (`nsw`; `nuw` alone allows a sum with the sign bit set)
/// or that keeps them small (`and` with a non-negative mask, a logical
/// shift right, an unsigned remainder by a small divisor).
fn non_negative(draft: &Draft<'_, '_>, value: Value) -> bool {
    let mut work = [value; 8];
    let mut pending = 1;
    let mut steps = 0;
    while pending > 0 {
        pending -= 1;
        steps += 1;
        if steps > 16 {
            return false;
        }
        let value = draft.resolve(work[pending]);
        if let Some(constant) = draft.constant(value) {
            if signed(constant).is_none_or(|bits| bits < 0) {
                return false;
            }
            continue;
        }
        let ValueDef::Result(inst) = draft.value_def(value) else {
            return false;
        };
        let small = |operand: Value| {
            draft
                .constant(operand)
                .and_then(signed)
                .is_some_and(|bits| bits > 0)
        };
        match *draft.inst(inst) {
            | InstData::Unary {
                opcode: Opcode::Zext,
                ..
            } => {},
            | InstData::Binary {
                opcode: Opcode::And | Opcode::Urem,
                args: [_, mask],
                ..
            } if small(mask) => {},
            | InstData::Binary {
                opcode: Opcode::Lshr,
                args: [_, shift],
                ..
            } if small(shift) => {},
            | InstData::Binary {
                opcode: Opcode::Iadd | Opcode::Imul | Opcode::Shl,
                flags,
                args: [a, b],
                ..
            } if flags.contains(InstFlags::NSW) && pending + 2 <= work.len() => {
                work[pending] = a;
                work[pending + 1] = b;
                pending += 2;
            },
            | _ => return false,
        }
    }
    true
}

/// The bytes from a signed `offset` to the end of a `size`-byte object; a
/// position before the object or past its end leaves none.
fn remaining(size: u64, offset: i128) -> u64 {
    u64::try_from(offset).map_or(0, |offset| size.saturating_sub(offset))
}

/// A constant `ptr_add` offset as a signed byte count.
fn signed(constant: Constant) -> Option<i128> {
    match constant {
        | Constant::Int(Type::I64, bits) => {
            let bits = u64::try_from(bits).ok()?;
            Some(i128::from(i64::from_ne_bytes(bits.to_ne_bytes())))
        },
        | _ => None,
    }
}

/// What the walks read besides the function: the module's globals and
/// declarations, and whether the C library's allocation functions have
/// their library meaning, as in a hosted implementation; a freestanding
/// one may define `malloc` as anything (C99 §5.1.2.1p1, p. 11; PDF p. 23).
#[derive(Clone, Copy)]
struct Objects<'m, 'ir> {
    module:     &'m Module<'ir>,
    library:    bool,
    /// Whether `strdup` and `strndup` results are sized ([`duplicate`]);
    /// not within the walk of one's source.
    duplicates: bool,
    /// Whether GCC's rules hold: static queries bound runtime offsets and
    /// loops ([`Drift`]) and a copy of an unknown string has at least its
    /// terminator, where Clang (LLVM's `llvm.objectsize`) answers unknown.
    gcc:        bool,
    /// The C library's `strlen`, with which a dynamic query sizes a
    /// `strdup` copy of a string that is not constant at run time.
    strlen:     Option<FuncId>,
    /// Every edge of the function as (target, source block, the edge's
    /// number among the source's), sorted by target: the incoming edges of
    /// a block parameter, found without scanning every block
    /// ([`incoming`]). Rebuilt for each round.
    edges:      &'m [(Block, Block, u32)],
}

/// The edges into `block`, as (source block, the edge's number among its
/// edges).
fn incoming<'e>(
    objects: Objects<'e, '_>,
    block: Block,
) -> impl Iterator<Item = (Block, u32)> + use<'e> {
    let edges = objects.edges;
    let start = edges.partition_point(|&(target, ..)| target.index() < block.index());
    edges[start..]
        .iter()
        .take_while(move |&&(target, ..)| target == block)
        .map(|&(_, from, number)| (from, number))
}

/// The argument edge `number` of `from` passes for parameter `index` of
/// its target.
fn edge_arg(draft: &Draft<'_, '_>, from: Block, number: u32, index: u32) -> Option<Value> {
    draft
        .block(from)
        .term
        .edges()
        .nth(number as usize)?
        .args
        .get(index as usize)
        .copied()
}

/// What a pointer that is not derived from another one points to.
#[derive(Clone, Copy)]
enum Object {
    /// An object of this many bytes.
    Bytes(u64),
    /// An object of at least `least` bytes and at most `most` (when known):
    /// a copy of a string whose length is not known.
    Range {
        most:  Option<u64>,
        least: u64,
    },
    /// An object whose size is known at run time.
    Runtime(RuntimeSize),
    Unknown,
}

/// The size of an object known at run time.
#[derive(Clone, Copy)]
enum RuntimeSize {
    /// This `i64` value.
    Exact(Value),
    /// This `i64` value, which says nothing above `PTRDIFF_MAX`: an
    /// `allocated` hint's, all ones where its product overflowed.
    Checked(Value),
    /// The product of these `i64` values, as `calloc` allocates it, which
    /// says nothing where it overflows.
    Product(Value, Value),
    /// A `strndup` copy of at most `count` bytes of a string, with its
    /// terminator, and of at most `most` bytes when the source bounds it:
    /// the most bytes it may have, as GCC's dynamic pass answers (its
    /// fewest are its terminator, [`Object::for_query`]).
    Copy { count: Value, most: Option<u64> },
}

impl RuntimeSize {
    /// The size as an `i64` value for `query`, computed by `emit`: an
    /// overflowing product is all ones, and a size that says nothing is all
    /// ones for the most bytes and none for the fewest, so that no answer
    /// exceeds the bytes the object has (C99 §7.20.3.1p2: `calloc` of a
    /// product that does not fit allocates nothing).
    fn value(
        self,
        draft: &mut Draft<'_, '_>,
        query: ObjectSizeQuery,
        emit: &mut dyn FnMut(&mut Draft<'_, '_>, InstData, Type) -> Value,
    ) -> Value {
        let checked = match self {
            | Self::Exact(size) => return size,
            | Self::Copy { count, most } => {
                let one = placement::Placement::constant(draft, 1);
                if query.minimum() {
                    return one;
                }
                // `count + 1`, but all ones for a count of all ones, whose
                // sum would wrap to none.
                let all = placement::Placement::constant(draft, i128::from(u64::MAX));
                let unbounded = emit(
                    draft,
                    InstData::IntCompare {
                        cond: IntCC::Eq,
                        ty:   Type::I64,
                        args: [count, all],
                    },
                    Type::I1,
                );
                let next = emit(
                    draft,
                    InstData::Binary {
                        opcode: Opcode::Iadd,
                        ty:     Type::I64,
                        flags:  InstFlags::empty(),
                        args:   [count, one],
                    },
                    Type::I64,
                );
                let bytes = emit(
                    draft,
                    InstData::Select {
                        ty:   Type::I64,
                        args: [unbounded, all, next],
                    },
                    Type::I64,
                );
                let Some(most) = most else {
                    return bytes;
                };
                let most = placement::Placement::constant(draft, i128::from(most));
                let fewer = emit(
                    draft,
                    InstData::IntCompare {
                        cond: IntCC::Ult,
                        ty:   Type::I64,
                        args: [bytes, most],
                    },
                    Type::I1,
                );
                return emit(
                    draft,
                    InstData::Select {
                        ty:   Type::I64,
                        args: [fewer, bytes, most],
                    },
                    Type::I64,
                );
            },
            | Self::Checked(size) => size,
            | Self::Product(count, size) => {
                let overflow = emit(
                    draft,
                    InstData::Binary {
                        opcode: Opcode::UmulOverflow,
                        ty:     Type::I64,
                        flags:  InstFlags::empty(),
                        args:   [count, size],
                    },
                    Type::I1,
                );
                let product = emit(
                    draft,
                    InstData::Binary {
                        opcode: Opcode::Imul,
                        ty:     Type::I64,
                        flags:  InstFlags::empty(),
                        args:   [count, size],
                    },
                    Type::I64,
                );
                let unknown = placement::Placement::constant(draft, i128::from(u64::MAX));
                emit(
                    draft,
                    InstData::Select {
                        ty:   Type::I64,
                        args: [overflow, unknown, product],
                    },
                    Type::I64,
                )
            },
        };
        if !query.minimum() {
            return checked;
        }
        let limit = placement::Placement::constant(draft, i128::from(i64::MAX));
        let meaningless = emit(
            draft,
            InstData::IntCompare {
                cond: IntCC::Ugt,
                ty:   Type::I64,
                args: [checked, limit],
            },
            Type::I1,
        );
        let zero = placement::Placement::constant(draft, 0);
        emit(
            draft,
            InstData::Select {
                ty:   Type::I64,
                args: [meaningless, zero, checked],
            },
            Type::I64,
        )
    }
}

impl Object {
    /// The object as `query` reads it: a `strndup` copy of a runtime count
    /// of bytes is sized at run time only for the most bytes of a dynamic
    /// query; otherwise it has at least its terminator and at most what its
    /// source bounds.
    fn for_query(self, query: ObjectSizeQuery) -> Self {
        match self {
            | Self::Runtime(RuntimeSize::Copy { most, .. })
                if !query.dynamic() || query.minimum() =>
                Self::Range { most, least: 1 },
            | object => object,
        }
    }
}

/// The object `inst` creates or names: a stack slot, a defined global no
/// other unit can replace, a dynamic allocation, or, in a hosted unit, the
/// result of a call of the C library's allocation functions, which GCC
/// knows as built-ins unless `-ffreestanding`.
/// Their identifiers are reserved with external linkage, so a declaration
/// of one names the library's function.
/// C99: §7.20.3, pp. 313-314; PDF pp. 325-326 (`malloc`, `calloc`,
/// `realloc`); §7.1.3p1, p. 166; PDF p. 178 (reserved identifiers).
/// C11: §7.22.3.1, p. 347; PDF p. 365 (`aligned_alloc`).
fn allocation(draft: &Draft<'_, '_>, objects: Objects<'_, '_>, inst: Inst, last: bool) -> Object {
    let module = objects.module;
    let bytes = |size: Value| match draft.constant(size) {
        | Some(Constant::Int(_, bytes)) =>
            u64::try_from(bytes).map_or(Object::Unknown, Object::Bytes),
        | None if draft.value_type(size) == Type::I64 =>
            Object::Runtime(RuntimeSize::Exact(draft.resolve(size))),
        | Some(Constant::Poison(_)) | None => Object::Unknown,
    };
    match *draft.inst(inst) {
        | InstData::StackAddr { slot } => Object::Bytes(u64::from(draft.stack_slot(slot).size)),
        | InstData::GlobalAddr { global } => {
            let symbol = crate::ir::Symbol::Global(global);
            let global = module.global(global);
            if global.init.is_some()
                && global.attributes.alias.is_none()
                // The linker may keep another unit's larger definition of a
                // weak or common object, and in a shared library another
                // module's of a default-visibility one.
                && !module.is_interposable(symbol)
            {
                Object::Bytes(global.size)
            } else {
                Object::Unknown
            }
        },
        | InstData::DynAlloca { size, .. } => bytes(size),
        // GNU `alloc_size`: a size above `PTRDIFF_MAX` says nothing.
        | InstData::Binary {
            opcode: Opcode::Allocated,
            args: [_, size],
            ..
        } => match draft.constant(size) {
            | Some(Constant::Int(_, bytes)) => u64::try_from(bytes)
                .ok()
                .filter(|&bytes| bytes <= i64::MAX.cast_unsigned())
                .map_or(Object::Unknown, Object::Bytes),
            | None if draft.value_type(size) == Type::I64 =>
                Object::Runtime(RuntimeSize::Checked(draft.resolve(size))),
            | Some(Constant::Poison(_)) | None => Object::Unknown,
        },
        | InstData::Call { func, args, .. } => {
            let function = module.function(func);
            if !objects.library || function.body.is_some() || function.linkage != Linkage::External
            {
                return Object::Unknown;
            }
            let args = draft.call_operands(inst, args);
            match (function.name, args) {
                | ("malloc", &[size]) | ("realloc" | "aligned_alloc", &[_, size]) => bytes(size),
                | ("calloc", &[count, size]) => match (draft.constant(count), draft.constant(size))
                {
                    | (Some(Constant::Int(_, count)), Some(Constant::Int(_, size))) => count
                        .checked_mul(size)
                        .and_then(|bytes| u64::try_from(bytes).ok())
                        .filter(|&bytes| bytes <= i64::MAX.cast_unsigned())
                        .map_or(Object::Unknown, Object::Bytes),
                    | (Some(Constant::Poison(_)), _) | (_, Some(Constant::Poison(_))) =>
                        Object::Unknown,
                    | _ if draft.value_type(count) == Type::I64
                        && draft.value_type(size) == Type::I64 =>
                        Object::Runtime(RuntimeSize::Product(
                            draft.resolve(count),
                            draft.resolve(size),
                        )),
                    | _ => Object::Unknown,
                },
                | ("strdup", &[source]) if objects.duplicates =>
                    duplicate(draft, objects, source, None, last),
                | ("strndup", &[source, count]) if objects.duplicates =>
                    duplicate(draft, objects, source, Some(count), last),
                | _ => Object::Unknown,
            }
        },
        | _ => Object::Unknown,
    }
}

/// The object `strdup (source)` or `strndup (source, count)` allocates:
/// the string's length plus its terminator when `source` is a constant
/// string (at most `count` of its bytes), and otherwise at least the
/// terminator and at most `count + 1` bytes or the bytes `source` has left
/// in its object, whichever is fewer (GCC's `strdup_object_size`).
/// C23: §7.26.2.6-7, pp. 368-369 (`strdup`, `strndup`).
fn duplicate(
    draft: &Draft<'_, '_>,
    objects: Objects<'_, '_>,
    source: Value,
    count: Option<Value>,
    last: bool,
) -> Object {
    let count = match count.map(|count| (count, draft.constant(count))) {
        | None => None,
        | Some((_, Some(Constant::Int(_, count)))) =>
            Some(u64::try_from(count).unwrap_or(u64::MAX)),
        // A runtime count: at most `count + 1` bytes, and no more than the
        // source's bytes left plus one, as below.
        | Some((count, None)) if objects.gcc && draft.value_type(count) == Type::I64 => {
            let query = ObjectSizeQuery::new(0, false).expect("mode 0 is a query");
            let most = walk_source(draft, objects, source, query, last)
                .map(|bytes| bytes.saturating_add(1));
            return Object::Runtime(RuntimeSize::Copy {
                count: draft.resolve(count),
                most,
            });
        },
        | Some(_) if objects.gcc =>
            return Object::Range {
                most:  None,
                least: 1,
            },
        | Some(_) => return Object::Unknown,
    };
    let limit = |bytes: u64| count.map_or(bytes, |count| bytes.min(count.saturating_add(1)));
    if let Some(length) = string_length(draft, objects.module, source) {
        return Object::Bytes(limit(length.saturating_add(1)));
    }
    if !objects.gcc {
        return Object::Unknown;
    }
    // `strndup` copies at most `count` bytes of the source and adds a
    // terminator; a source without one within its object (a fixed-width
    // field) must hold all `count` bytes, so the copy has at most the
    // source's bytes left plus one. GCC 13 and 14 answer one fewer, which
    // is less than such a copy holds; bcc does not copy that. `strdup` of
    // an unknown string has no bound here, as in GCC (its source is
    // terminated within its object, so the source's bytes would bound it).
    let most = count.map(|count| {
        let query = ObjectSizeQuery::new(0, false).expect("mode 0 is a query");
        match walk_source(draft, objects, source, query, last) {
            | Some(bytes) => limit(bytes.saturating_add(1)),
            | None => count.saturating_add(1),
        }
    });
    Object::Range { most, least: 1 }
}

/// The bytes `source` has left, for [`duplicate`]: a walk that does not
/// follow another duplication, so walks never nest deeper than one.
fn walk_source(
    draft: &Draft<'_, '_>,
    objects: Objects<'_, '_>,
    source: Value,
    query: ObjectSizeQuery,
    last: bool,
) -> Option<u64> {
    let nested = Objects {
        duplicates: false,
        ..objects
    };
    match walk(draft, nested, source, query, last) {
        | Walk::Known(bytes) => Some(bytes),
        | _ => None,
    }
}

/// The length of the constant string `ptr` points to: a constant global
/// no other unit can replace, at a constant offset, with a terminator.
fn string_length(draft: &Draft<'_, '_>, module: &Module<'_>, ptr: Value) -> Option<u64> {
    let mut value = ptr;
    let mut offset = 0_i128;
    for _ in 0..WALK_LIMIT {
        value = draft.resolve(value);
        let ValueDef::Result(inst) = draft.value_def(value) else {
            return None;
        };
        match *draft.inst(inst) {
            | InstData::Binary {
                opcode: Opcode::PtrAdd | Opcode::Subobject,
                args: [base, delta],
                ..
            } => {
                if draft.inst(inst).opcode() == Opcode::PtrAdd {
                    offset = offset.checked_add(draft.constant(delta).and_then(signed)?)?;
                }
                value = base;
            },
            | InstData::GlobalAddr { global } => {
                let data = module.definitive_initializer(global)?;
                if !data.constant {
                    return None;
                }
                let crate::ir::GlobalInit::Bytes { bytes, .. } = data.init? else {
                    return None;
                };
                let start = usize::try_from(offset).ok()?;
                let tail = bytes.get(start..)?;
                let length = tail.iter().position(|&byte| byte == 0)?;
                return u64::try_from(length).ok();
            },
            | _ => return None,
        }
    }
    None
}

/// The argument a call of a C library function returns, and how far past
/// it (`None`: an unknown count of bytes, never negative): the destination
/// of `memcpy`, `memmove`, `memset`, `strcpy`, `strcat`, `strncpy` and
/// `strncat` and of their glibc `_chk` forms, which return it, and of
/// `mempcpy` and `stpcpy`, which return a pointer that many bytes past it.
/// Only a hosted unit's library functions (declared, external) have their
/// library meaning, as for [`allocation`].
/// C99: §7.21.2.1-§7.21.3.4, pp. 325-328; PDF pp. 337-340; §7.21.6.1,
/// p. 333; PDF p. 345 (`memset`). GNU extension: glibc manual, "Copying
/// Strings and Arrays" (`mempcpy`, `stpcpy`), "Source Fortification".
fn returned(
    draft: &Draft<'_, '_>,
    objects: Objects<'_, '_>,
    inst: Inst,
) -> Option<(Value, Option<i128>)> {
    let InstData::Call { func, args, .. } = *draft.inst(inst) else {
        return None;
    };
    let function = objects.module.function(func);
    if !objects.library || function.body.is_some() || function.linkage != Linkage::External {
        return None;
    }
    let args = draft.call_operands(inst, args);
    let &destination = args.first().filter(|_| args.len() >= 2)?;
    let name = function.name;
    let base = name
        .strip_prefix("__")
        .and_then(|name| name.strip_suffix("_chk"))
        .unwrap_or(name);
    match base {
        | "memcpy" | "memmove" | "memset" | "strcpy" | "strcat" | "strncpy" | "strncat" =>
            Some((destination, Some(0))),
        | "mempcpy" => {
            let step = args
                .get(2)
                .and_then(|&count| draft.constant(count))
                .and_then(signed)
                .filter(|&step| step >= 0);
            Some((destination, step))
        },
        | "stpcpy" | "stpncpy" => Some((destination, None)),
        | _ => None,
    }
}

/// How a dynamic query of a single path computes its answer at run time:
/// the object's size, the constant and runtime parts of the queried
/// pointer's offset into it, and the hinted subobject with the queried
/// pointer's offset into that (its constant part, and how many of the
/// runtime `terms` lie after the hint).
struct RuntimePlan<'s> {
    size:      Option<Size>,
    constant:  i128,
    terms:     ArenaVec<'s, Value>,
    subobject: Option<(u64, i128, usize)>,
}

#[derive(Clone, Copy)]
enum Size {
    Bytes(u64),
    Runtime(RuntimeSize),
}

/// Follows `ptr` back along its only path, as [`walk`] does, collecting
/// runtime offsets instead of giving up on them. `None` when the query
/// cannot be answered from what the path shows.
fn runtime_plan<'s>(
    draft: &Draft<'_, 's>,
    objects: Objects<'_, '_>,
    ptr: Value,
    query: ObjectSizeQuery,
) -> Option<RuntimePlan<'s>> {
    let mut plan = RuntimePlan {
        size:      None,
        constant:  0,
        terms:     ArenaVec::new_in(draft.scratch),
        subobject: None,
    };
    let mut value = ptr;
    // Whether the hint closest to the query was met: only it answers.
    let mut closest_met = false;
    for _ in 0..WALK_LIMIT {
        value = draft.resolve(value);
        let ValueDef::Result(inst) = draft.value_def(value) else {
            break;
        };
        if draft.inst_constant(inst).is_some() {
            break;
        }
        match *draft.inst(inst) {
            | InstData::Binary {
                opcode: Opcode::PtrAdd,
                args: [base, delta],
                ..
            } => {
                match draft.constant(delta).map(signed) {
                    | Some(Some(delta)) => plan.constant = plan.constant.checked_add(delta)?,
                    | Some(None) => return None,
                    | None => plan.terms.push(draft.resolve(delta)),
                }
                value = base;
            },
            | InstData::Binary {
                opcode: Opcode::Subobject,
                args: [base, size],
                ..
            } => {
                if !closest_met && let Some(Constant::Int(_, bytes)) = draft.constant(size) {
                    plan.subobject =
                        Some((u64::try_from(bytes).ok()?, plan.constant, plan.terms.len()));
                }
                closest_met = true;
                value = base;
            },
            | _ => {
                if let Some((arg, step)) = returned(draft, objects, inst) {
                    plan.constant = plan.constant.checked_add(step?)?;
                    value = arg;
                    continue;
                }
                plan.size = match allocation(draft, objects, inst, true).for_query(query) {
                    | Object::Bytes(bytes) => Some(Size::Bytes(bytes)),
                    | Object::Runtime(size) => Some(Size::Runtime(size)),
                    | Object::Range { .. } | Object::Unknown => None,
                };
                break;
            },
        }
    }
    let i64_range = i128::from(i64::MIN)..=i128::from(i64::MAX);
    // A hint for the complete object (for the most bytes, a widened
    // array's too), or none, leaves the whole object's bytes ([`left`]).
    let mut known = true;
    if let Some((size, before, count)) = plan.subobject {
        match Hint::of(size).bytes(query) {
            | Ok(Some(bytes)) => plan.subobject = Some((bytes, before, count)),
            | Ok(None) => plan.subobject = None,
            | Err(()) => known = false,
        }
    }
    let usable = known
        && if query.subobject() && plan.subobject.is_some() {
            true
        } else {
            plan.size.is_some()
        };
    (usable && i64_range.contains(&plan.constant)).then_some(plan)
}

/// Replaces the query `inst` in `block` by the arithmetic `plan` describes:
/// the bytes from the offset to the end of the object, none if the offset
/// lies past its end or before its start, as [`left`] answers constant
/// offsets.
fn emit_runtime(
    draft: &mut Draft<'_, '_>,
    placement: &mut placement::Placement<'_>,
    inst: Inst,
    query: ObjectSizeQuery,
    plan: &RuntimePlan<'_>,
) {
    let mut at = Emitter {
        anchor: inst,
        placement,
    };
    let whole = plan.size.map(|size| {
        let size = match size {
            | Size::Bytes(bytes) => placement::Placement::constant(draft, i128::from(bytes)),
            | Size::Runtime(size) => size.value(draft, query, &mut |draft, data, ty| {
                at.emit(draft, data, ty)
            }),
        };
        let offset = at.offset(draft, plan.constant, &plan.terms);
        (size, offset)
    });
    let sub = plan
        .subobject
        .filter(|_| query.subobject())
        .map(|(size, before, count)| {
            let size = placement::Placement::constant(draft, i128::from(size));
            let offset = at.offset(draft, before, &plan.terms[..count]);
            (size, offset)
        });
    let answer = at.answer(draft, query, whole, sub);
    let result = draft.inst_result(inst).expect("a query has a result");
    draft.replace(result, answer);
    draft.remove_inst(inst);
}

/// Places `i64` arithmetic before a query (its `anchor`), in order.
struct Emitter<'p, 's> {
    anchor:    Inst,
    placement: &'p mut placement::Placement<'s>,
}

impl Emitter<'_, '_> {
    fn emit(&mut self, draft: &mut Draft<'_, '_>, data: InstData, ty: Type) -> Value {
        self.placement
            .before(draft, self.anchor, data, Some(ty))
            .expect("arithmetic has a result")
    }

    /// `constant` plus every term.
    fn offset(&mut self, draft: &mut Draft<'_, '_>, constant: i128, terms: &[Value]) -> Value {
        let mut offset = placement::Placement::constant(draft, constant);
        for &term in terms {
            offset = self.emit(
                draft,
                InstData::Binary {
                    opcode: Opcode::Iadd,
                    ty:     Type::I64,
                    flags:  InstFlags::empty(),
                    args:   [offset, term],
                },
                Type::I64,
            );
        }
        offset
    }

    fn compare(&mut self, draft: &mut Draft<'_, '_>, cond: IntCC, a: Value, b: Value) -> Value {
        self.emit(
            draft,
            InstData::IntCompare {
                cond,
                ty: Type::I64,
                args: [a, b],
            },
            Type::I1,
        )
    }

    fn select(&mut self, draft: &mut Draft<'_, '_>, cond: Value, a: Value, b: Value) -> Value {
        self.emit(
            draft,
            InstData::Select {
                ty:   Type::I64,
                args: [cond, a, b],
            },
            Type::I64,
        )
    }

    /// The answer of `query` for a pointer `offset` bytes into an object
    /// of `size` bytes (`whole`, when known) and into its closest
    /// subobject (`sub`, when a hint names one), as [`left`] answers
    /// constant offsets: the fewer bytes of the two; for the most, the
    /// object's alone when the pointer lies outside the subobject, and
    /// unknown before the object's start.
    pub(super) fn answer(
        &mut self,
        draft: &mut Draft<'_, '_>,
        query: ObjectSizeQuery,
        whole: Option<(Value, Value)>,
        sub: Option<(Value, Value)>,
    ) -> Value {
        let zero = placement::Placement::constant(draft, 0);
        let outside = if query.minimum() {
            zero
        } else {
            // Before the start (a negative offset): unknown; past the end:
            // none.
            let unknown = placement::Placement::constant(draft, i128::from(u64::MAX));
            match whole {
                | Some((_, offset)) => {
                    let before = self.compare(draft, IntCC::Slt, offset, zero);
                    self.select(draft, before, unknown, zero)
                },
                | None => unknown,
            }
        };
        let whole = whole.map(|(size, offset)| self.left(draft, size, offset, outside));
        let Some((size, offset)) = sub else {
            return whole.expect("a plan or shadow without a subobject has a size");
        };
        let fewer = |at: &mut Self, draft: &mut Draft<'_, '_>, a: Value, b: Value| {
            let smaller = at.compare(draft, IntCC::Ult, a, b);
            at.select(draft, smaller, a, b)
        };
        if query.minimum() {
            let left = self.left(draft, size, offset, zero);
            return match whole {
                | Some(whole) => fewer(self, draft, left, whole),
                | None => left,
            };
        }
        // For the most, outside the subobject the object answers.
        let unknown = placement::Placement::constant(draft, i128::from(u64::MAX));
        let fallback = whole.unwrap_or(unknown);
        let rest = self.emit(
            draft,
            InstData::Binary {
                opcode: Opcode::Isub,
                ty:     Type::I64,
                flags:  InstFlags::empty(),
                args:   [size, offset],
            },
            Type::I64,
        );
        let inside = self.compare(draft, IntCC::Ule, offset, size);
        let bounded = fewer(self, draft, rest, fallback);
        self.select(draft, inside, bounded, fallback)
    }

    /// `size - offset` when `offset <= size` (unsigned, so a negative
    /// offset exceeds every size), else `outside`.
    fn left(
        &mut self,
        draft: &mut Draft<'_, '_>,
        size: Value,
        offset: Value,
        outside: Value,
    ) -> Value {
        let rest = self.emit(
            draft,
            InstData::Binary {
                opcode: Opcode::Isub,
                ty:     Type::I64,
                flags:  InstFlags::empty(),
                args:   [size, offset],
            },
            Type::I64,
        );
        let within = self.compare(draft, IntCC::Ule, offset, size);
        self.select(draft, within, rest, outside)
    }
}

/// Makes the uses of every size hint (`subobject`, `allocated`) use its
/// pointer, and removes it.
fn remove_subobjects(draft: &mut Draft<'_, '_>) {
    let mut hints = ArenaVec::new_in(draft.scratch);
    for block in draft.alive_blocks() {
        for &inst in &draft.block(block).insts {
            if !draft.is_removed(inst)
                && let InstData::Binary {
                    opcode,
                    args: [base, _],
                    ..
                } = *draft.inst(inst)
                && opcode.is_size_hint()
            {
                hints.push((inst, base));
            }
        }
    }
    for (inst, base) in hints {
        let result = draft.inst_result(inst).expect("a hint has a result");
        draft.replace(result, base);
        draft.remove_inst(inst);
    }
}
