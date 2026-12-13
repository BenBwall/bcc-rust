//! Retained Clang function extensions. Ordinary function types retain their C
//! parameter list; these sparse records own overload identity, deferred call
//! predicates and the additional `size_t` argument associated with a pointer.
//! Lowering consumes the checked records and never reads attribute tokens.
//! C99: §6.5.2.2p6-7, pp. 71-72; PDF pp. 83-84 (call conversions, extended
//! here by Clang's `overloadable`/`pass_object_size` family).
//! <https://clang.llvm.org/docs/AttributeReference.html#overloadable>
//! <https://clang.llvm.org/docs/AttributeReference.html#pass-object-size-pass-dynamic-object-size>

use rustc_hash::FxBuildHasher;

use crate::{
    translation_phases::{
        SourceVectors,
        parsing::syntax::Expression,
        semantic_analysis::{
            Parameter,
            TypeId,
        },
    },
    util::{
        arena_list::ArenaList,
        bump::{
            ArenaMap,
            ArenaSet,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// Sparse facts: an ordinary function and ordinary call add no record.
#[derive(Debug)]
pub(crate) struct FunctionExtensions<'tu> {
    pub(in crate::translation_phases::semantic_analysis) functions:
        ArenaMap<'tu, usize, &'tu FunctionExtension<'tu>>,
    pub(in crate::translation_phases::semantic_analysis) calls:
        ArenaMap<'tu, usize, ExtensionCall<'tu>>,
    pub(in crate::translation_phases::semantic_analysis) values: ArenaMap<'tu, usize, usize>,
    /// Anonymous tag ordinals, assigned on first mangled use per enclosing
    /// function; owner zero denotes file scope.
    pub(in crate::translation_phases::semantic_analysis) anonymous_names:
        ArenaMap<'tu, usize, (usize, usize)>,
    /// Named local tags with the same spelling need a discriminator within
    /// their enclosing function, assigned on first mangled use.
    pub(in crate::translation_phases::semantic_analysis) local_names:
        ArenaMap<'tu, usize, (usize, StringCacheId, usize)>,
    /// Emitted names indexed by the stable semantic overload identity.
    pub(in crate::translation_phases::semantic_analysis) abi_names:
        ArenaMap<'tu, StringCacheId, StringCacheId>,
    pub(in crate::translation_phases::semantic_analysis) written_types:
        ArenaMap<'tu, usize, ArenaList<'tu, WrittenFunction<'tu>>>,
    pub(in crate::translation_phases::semantic_analysis) written_fields:
        ArenaMap<'tu, (usize, StringCacheId), ArenaList<'tu, WrittenFunction<'tu>>>,
    pub(in crate::translation_phases::semantic_analysis) written_type_names:
        ArenaMap<'tu, usize, ArenaList<'tu, WrittenFunction<'tu>>>,
    /// Only a direct typedef in the anonymous tag's defining declaration
    /// grants that tag a typedef name for ABI purposes.
    pub(in crate::translation_phases::semantic_analysis) typedef_names:
        ArenaMap<'tu, usize, StringCacheId>,
    pub(in crate::translation_phases::semantic_analysis) object_sizes:
        ArenaMap<'tu, usize, ObjectSize<'tu>>,
    /// What each pointer argument of a direct call says about the closest
    /// surrounding subobject it designates, by argument expression.
    /// Lowering passes it to `always_inline` callees, whose `object_size`
    /// queries of modes 1 and 3 need the subobject the IR's addresses do
    /// not record.
    pub(in crate::translation_phases::semantic_analysis) subobject_arguments:
        ArenaMap<'tu, usize, SubobjectArgument>,
    /// Under GCC's rules, the closest surrounding subobject a pointer that
    /// `&` or an array's decay forms designates, by the `&` expression or
    /// the decayed array; only those that narrow the object (a member, an
    /// element of an array of arrays) have one. Lowering passes the pointer
    /// through a `subobject` hint for it in a unit with a deferred query of
    /// mode 1 or 3 ([`Self::hints_subobjects`]), so that the middle end
    /// finds the subobject of a pointer held in a variable, as GCC does.
    pub(in crate::translation_phases::semantic_analysis) subobject_extents:
        ArenaMap<'tu, usize, SubobjectExtent>,
    /// Whether the unit defers a query of mode 1 or 3 under GCC's rules.
    pub(in crate::translation_phases::semantic_analysis) hints_subobjects:    bool,
    /// Whether the unit defers any object-size query to the middle end.
    pub(in crate::translation_phases::semantic_analysis) defers_object_sizes: bool,
    /// The calls whose callee GNU `alloc_size` describes, by call
    /// expression, with the arguments that size the object it returns.
    /// Lowering marks such a call's result in a unit that defers
    /// object-size queries ([`Self::defers_object_sizes`]).
    pub(in crate::translation_phases::semantic_analysis) allocations:
        ArenaMap<'tu, usize, AllocSize>,
    /// The parameters an assignment, increment or decrement writes, or whose
    /// address `&` takes: their value may no longer be the pointer the
    /// caller passed.
    pub(in crate::translation_phases::semantic_analysis) written_parameters:  ArenaSet<'tu, usize>,
    /// Hidden size of a cleanup call's synthetic address argument, keyed by
    /// the automatic object's binding rather than expression syntax.
    pub(in crate::translation_phases::semantic_analysis) cleanup_sizes:
        ArenaMap<'tu, usize, ObjectSize<'tu>>,
}

impl<'tu> FunctionExtensions<'tu> {
    pub(in crate::translation_phases::semantic_analysis) fn new(arena: &'tu Bump) -> Self {
        Self {
            functions:           ArenaMap::with_hasher_in(FxBuildHasher, arena),
            calls:               ArenaMap::with_hasher_in(FxBuildHasher, arena),
            values:              ArenaMap::with_hasher_in(FxBuildHasher, arena),
            anonymous_names:     ArenaMap::with_hasher_in(FxBuildHasher, arena),
            local_names:         ArenaMap::with_hasher_in(FxBuildHasher, arena),
            abi_names:           ArenaMap::with_hasher_in(FxBuildHasher, arena),
            written_types:       ArenaMap::with_hasher_in(FxBuildHasher, arena),
            written_fields:      ArenaMap::with_hasher_in(FxBuildHasher, arena),
            written_type_names:  ArenaMap::with_hasher_in(FxBuildHasher, arena),
            typedef_names:       ArenaMap::with_hasher_in(FxBuildHasher, arena),
            object_sizes:        ArenaMap::with_hasher_in(FxBuildHasher, arena),
            subobject_arguments: ArenaMap::with_hasher_in(FxBuildHasher, arena),
            subobject_extents:   ArenaMap::with_hasher_in(FxBuildHasher, arena),
            hints_subobjects:    false,
            defers_object_sizes: false,
            allocations:         ArenaMap::with_hasher_in(FxBuildHasher, arena),
            written_parameters:  ArenaSet::with_hasher_in(FxBuildHasher, arena),
            cleanup_sizes:       ArenaMap::with_hasher_in(FxBuildHasher, arena),
        }
    }

    pub(crate) fn function(&self, binding: usize) -> Option<&'tu FunctionExtension<'tu>> {
        self.functions.get(&binding).copied()
    }

    pub(crate) fn call(&self, expression: &Expression<'tu>) -> Option<ExtensionCall<'tu>> {
        self.calls.get(&identity(expression)).copied()
    }

    pub(crate) fn value(&self, expression: &Expression<'tu>) -> Option<usize> {
        self.values.get(&identity(expression)).copied()
    }

    pub(crate) fn object_size(&self, expression: &Expression<'tu>) -> Option<ObjectSize<'tu>> {
        self.object_sizes.get(&identity(expression)).copied()
    }

    /// See [`Self::subobject_arguments`].
    pub(crate) fn subobject_argument(
        &self,
        argument: &Expression<'tu>,
    ) -> Option<SubobjectArgument> {
        self.subobject_arguments.get(&identity(argument)).copied()
    }

    /// See [`Self::subobject_extents`].
    pub(crate) fn subobject_extent(&self, formed: &Expression<'tu>) -> Option<SubobjectExtent> {
        self.subobject_extents.get(&identity(formed)).copied()
    }

    /// Whether lowering hints every narrowing address with the subobject
    /// it designates ([`Self::subobject_extents`]): the unit defers a query
    /// of mode 1 or 3 under GCC's rules.
    pub(crate) const fn hints_subobjects(&self) -> bool {
        self.hints_subobjects
    }

    /// The `alloc_size` sizes of the object the call `call` returns, in a
    /// unit whose object-size queries the middle end answers: `None` where
    /// no query could read them.
    pub(crate) fn allocation(&self, call: &Expression<'tu>) -> Option<AllocSize> {
        if !self.defers_object_sizes {
            return None;
        }
        self.allocations.get(&identity(call)).copied()
    }

    /// Whether an assignment, increment or decrement writes the parameter
    /// `binding`.
    pub(crate) fn parameter_written(&self, binding: usize) -> bool {
        self.written_parameters.contains(&binding)
    }

    pub(crate) fn cleanup_size(&self, variable: usize) -> Option<ObjectSize<'tu>> {
        self.cleanup_sizes.get(&variable).copied()
    }
}

/// GNU `alloc_size (size)` or `alloc_size (size, count)`: the parameters,
/// from 0, whose argument, or the product of whose arguments, is the size in
/// bytes of the object the function's result points to. GCC reads it from
/// the called function's type, so a call through a pointer declared with
/// it counts too.
/// GNU extension: GCC manual, "Common Function Attributes", `alloc_size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AllocSize {
    pub(crate) size:  u32,
    pub(crate) count: Option<u32>,
}

/// A declaration's extension contract. Compatible redeclarations share the
/// entity's assembler identity while predicates keep their own provenance.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FunctionExtension<'tu> {
    pub(crate) overloadable:        bool,
    pub(crate) size_type:           TypeId,
    /// The mangled identity, or the original identifier for an unmangled
    /// function with call predicates or size parameters.
    pub(crate) identity:            StringCacheId,
    /// Emitted ABI symbol; semantic identity stays independent when the
    /// Microsoft ABI, or an unmarked C predicate, omits overload distinctions.
    pub(crate) abi_name:            StringCacheId,
    /// Written parameter types preserve Microsoft ABI qualifier/array sugar.
    pub(crate) declared_parameters: &'tu [Parameter<'tu>],
    pub(crate) written_functions:   ArenaList<'tu, WrittenFunction<'tu>>,
    pub(crate) sizes:               &'tu [SizeParameter],
    /// Prototype bindings in source parameter order. Predicates refer to
    /// these bindings; call substitution uses their ordinal, never spelling.
    pub(crate) parameters:          &'tu [Option<usize>],
    pub(crate) predicates:          &'tu [CallPredicate<'tu>],
    pub(crate) unavailable:         Option<AttributeMessage>,
}

/// Microsoft names retain written parameter qualifiers in nested function
/// types. Depth follows pointer/array/function-result derivations from the
/// original type; semantic type identity remains canonical.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WrittenFunction<'tu> {
    pub(crate) depth:      usize,
    pub(crate) parameters: &'tu [Parameter<'tu>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SizeParameter {
    pub(crate) index:   u32,
    pub(crate) mode:    u8,
    pub(crate) dynamic: bool,
    pub(crate) source:  SourceVectors,
}

/// A checked expression in the declaring prototype's parameter environment.
/// Its value is reconsidered for each call with actual arguments substituted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CallPredicate<'tu> {
    pub(crate) parameters: &'tu [Option<usize>],
    pub(crate) expression: &'tu Expression<'tu>,
    pub(crate) kind:       PredicateKind,
    pub(crate) message:    AttributeMessage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PredicateKind {
    Enable,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct AttributeMessage {
    pub(crate) text:   StringCacheId,
    pub(crate) source: SourceVectors,
}

/// The selected extension callee and the hidden arguments, in source pointer
/// parameter order. `CallFacts` separately retains the written arguments and
/// their C conversions.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ExtensionCall<'tu> {
    pub(crate) binding: usize,
    pub(crate) sizes:   &'tu [SizeArgument<'tu>],
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SizeArgument<'tu> {
    pub(crate) parameter: u32,
    pub(crate) value:     ObjectSize<'tu>,
}

/// A checked object-size value. Dynamic remainders use an already evaluated
/// pointer at calls; a query schedules its pointer only when that remainder
/// needs it. Array extents use the shared `SizeFacts` DAG and saved VLA bounds.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ObjectSize<'tu> {
    Unknown,
    Constant(u64),
    Dynamic {
        ty:     TypeId,
        offset: u64,
        /// The bytes left in the closest subobject, which bound the answer
        /// of a subobject query too ([`Self::capped`]).
        cap:    Option<u64>,
    },
    Remainder {
        base:     &'tu Expression<'tu>,
        ty:       TypeId,
        /// The bytes of `base` when its storage extends past `ty` through
        /// the flexible array member of its own structure (GNU).
        extended: Option<u64>,
        /// As for [`Self::Dynamic`].
        cap:      Option<u64>,
    },
    Incoming {
        binding: usize,
        offset:  u64,
    },
    /// A query of a pointer whose object only inlining can reveal, such as
    /// an `always_inline` wrapper's parameter: lowering emits an IR
    /// `object_size` of the evaluated pointer, which the middle end answers
    /// after inlining (`optimizer::resolve_object_sizes`). GNU extension:
    /// GCC manual, "Object Size Checking".
    Deferred {
        mode:    u8,
        dynamic: bool,
        /// The pointer parameter the operand is computed from by pointer
        /// arithmetic and casts alone ([`SubobjectArgument::Through`]).
        through: Option<usize>,
    },
}

impl ObjectSize<'_> {
    /// A run-time answer for the complete object bounded by `cap`, the
    /// bytes left in the closest subobject (modes 1 and 3): the fewer of
    /// the two, which is none once the pointer, at an offset known at run
    /// time, lies past the end of its object.
    pub(crate) const fn capped(self, cap: u64) -> Option<Self> {
        match self {
            | Self::Dynamic { ty, offset, .. } => Some(Self::Dynamic {
                ty,
                offset,
                cap: Some(cap),
            }),
            | Self::Remainder {
                base, ty, extended, ..
            } => Some(Self::Remainder {
                base,
                ty,
                extended,
                cap: Some(cap),
            }),
            | _ => None,
        }
    }
}

/// The closest surrounding subobject of a pointer to the start of a member
/// or of an element of an array of arrays, under GCC's rules
/// (`addr_object_size` in GCC's `tree-object-size.cc`).
/// GNU extension: GCC manual, "Object Size Checking"; C99: §6.2.5 paragraph
/// 20, p. 35; PDF p. 47 (members and elements are subobjects).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SubobjectExtent {
    /// A subobject of this many bytes, from the pointer on. The bytes left
    /// in the complete object, where known, bound it as well.
    Bytes(u64),
    /// A trailing array of this many declared bytes that may run past its
    /// bound, as a flexible array member does (`-fstrict-flex-arrays`): the
    /// complete object bounds the most bytes, the declared array the fewest
    /// (the object may hold more structures after it).
    Widened(u64),
    /// The complete object stands in for it: a flexible array member, of
    /// incomplete type, or a structure that ends in one.
    Whole,
    /// None is known: the complete object is a declared object whose size
    /// is unknown, which GCC answers as unknown in every mode.
    Unknown,
}

/// What a pointer argument says about the closest surrounding subobject it
/// designates. GNU extension: GCC manual, "Object Size Checking".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SubobjectArgument {
    /// It designates one with this many bytes left: the constant answer
    /// `__builtin_object_size (argument, 1)` and `(argument, 3)` agree on.
    Size(u64),
    /// It is the pointer parameter `binding`, offset by pointer arithmetic
    /// and converted by casts alone: no member access or subscript narrows
    /// the subobject on the way, so it is the one the caller's argument for
    /// `binding` designates.
    Through(usize),
}

pub(in crate::translation_phases::semantic_analysis) fn identity(
    expression: &Expression<'_>,
) -> usize {
    std::ptr::from_ref(expression).addr()
}
