//! Module-level items: the functions, objects and string literals of a
//! translation unit as IR functions and globals, and the bytes of static
//! initializers.
//!
//! Functions and objects with linkage are named by their identifier, so
//! every declaration of one linked entity reaches the same symbol (C99
//! §6.2.2 paragraph 2, p. 30; PDF p. 42). Static locals and string literals
//! have no linkage and get internal names such as `f.count` and `.str.1`.
//! All user symbol names, including GNU assembler labels, are reserved
//! before generating those internal names.

mod file_asm;
mod reachability;

use super::{
    Construct,
    LoweringError,
    LoweringErrorKind,
    address_taken,
    floats,
    initializers::{
        self,
        Leaf,
        Storage,
    },
    types::{
        self,
        Repr,
        repr,
    },
    work::BitFieldBits,
};
use crate::{
    diagnostics::format_in,
    ir::{
        AggregateFlags,
        AggregateLayout,
        AggregateParam,
        Align,
        BlockLabel,
        Entity,
        ExtendedParam,
        FuncId,
        GlobalDecl,
        GlobalId,
        GlobalInit,
        InlineControl,
        Linkage as IrLinkage,
        Module,
        ParamAbi,
        Relocation,
        RelocationTarget,
        SigId,
        Signature,
        Symbol,
        Type,
    },
    target::Target,
    translation_phases::{
        Context,
        SourceVectors,
        parsing::{
            ParsedTranslationUnit,
            declaration_syntax::Initializer,
            syntax::{
                BinaryOperator,
                Expression,
                ExpressionType,
                UnaryOperator,
            },
        },
        preprocessing::{
            LiteralEncoding,
            LiteralId,
            LiteralUnit,
            StringTokenType,
        },
        semantic_analysis::{
            BindingKind,
            BodyEmission,
            ConstantClass,
            Definition,
            DefinitionKind,
            FlexibleArray,
            FunctionId,
            FunctionRecord,
            Inlining,
            Integer,
            LabelId,
            Linkage,
            ScopeKind,
            SemanticTranslationUnit,
            TypeId,
            TypeKind,
        },
    },
    util::{
        bump::{
            ArenaMap,
            ArenaSet,
            ArenaVec,
            Bump,
        },
        string_cache::StringCacheId,
    },
};

/// Translation-unit state shared by every function's lowering.
#[expect(
    clippy::struct_excessive_bools,
    reason = "Each flag is an independent option of the unit, read on its own."
)]
pub(super) struct Unit<'a, 'tu, 'ir> {
    /// The module planner's emission closure, including static local objects.
    pub(super) reachable: ArenaSet<'a, usize>,
    /// Best-effort O0-only storage; required uses and `used` remain mandatory.
    pub(super) retain_local_statics: bool,
    /// The optimizer will run on the module, so a `__builtin_constant_p`
    /// that semantic analysis marked as answered late becomes an
    /// `is_constant` of its operand's value instead of zero.
    pub(super) late_constant_queries: bool,
    /// Whether instructions record the source line they came from: for the
    /// WebAssembly back end's source map.
    pub(super) source_lines: bool,
    /// The debug file of each source file index that has one.
    pub(super) debug_files: ArenaMap<'a, u32, crate::ir::DebugFile>,
    /// Whether debug locations hold columns (`-gno-column-info` clears it).
    pub(super) debug_columns: bool,
    /// Whether debug locations hold physical lines (`DebugOptions::physical`).
    pub(super) debug_physical: bool,
    /// Whether the unit describes variables and types: `-g` and above.
    pub(super) debug_variables: bool,
    /// Each object's description once made, keyed for shared types.
    pub(super) debug_types: ArenaMap<'a, TypeId, crate::ir::DebugType>,
    /// Each type's stack protector classes once computed
    /// (`stack_protection.rs`), which records nested in records reach
    /// through many paths.
    pub(super) slot_guards: ArenaMap<'a, TypeId, crate::ir::SlotGuard>,
    /// The typedef each binding's declaration names (`debug_types.rs`).
    pub(super) debug_typedefs: ArenaMap<'a, usize, usize>,
    /// The bindings of each typedef name, innermost last.
    pub(super) debug_typedef_names: ArenaMap<'a, StringCacheId, ArenaVec<'a, usize>>,
    /// The description of each typedef binding.
    pub(super) debug_typedef_nodes: ArenaMap<'a, usize, crate::ir::DebugType>,
    /// The global objects already described.
    pub(super) debug_described_globals: ArenaSet<'a, usize>,
    /// Every named local object lives in memory, for the debugger to read
    /// and set, as at GCC's and Clang's `-O0`. The optimizing levels do not
    /// set it, and neither does `-g`: it must not change the code.
    pub(super) stack_locals: bool,
    /// The relational operators make signaling comparisons
    /// ([`crate::ir::InstFlags::SIGNALING`]); see
    /// `FunctionLowerer::operator_fcmp`.
    pub(super) signaling_compares: bool,
    /// Work spent associating retained parameter bindings (scaling regression).
    #[cfg(test)]
    pub(super) parameter_alias_visits: usize,
    pub(super) context: &'a Context<'tu>,
    pub(super) sema: &'a SemanticTranslationUnit<'tu>,
    pub(super) module: Module<'ir>,
    pub(super) call_diagnostics: ArenaVec<'ir, super::CallDiagnostic>,
    /// The `-Wpsabi` warnings, in the order lowering met their places
    /// (`psabi.rs`), with their words in `abi_arena`.
    pub(super) abi_warnings: ArenaVec<'ir, super::AbiWarning<'ir>>,
    pub(super) abi_arena: &'ir Bump,
    /// GCC's four `-Wpsabi` messages this unit gave, one bit each.
    pub(super) gcc_psabi_warned: u8,
    pub(super) tables: &'a Bump,
    pub(super) target: Target,
    /// Completed types of linked object definitions, including tentative ones,
    /// indexed by emitted symbol name after applying GNU assembler labels.
    /// C99: §6.2.7 paragraph 4, p. 40; PDF p. 52; §6.9.2 paragraph 2,
    /// p. 143; PDF p. 155.
    defined_objects: ArenaMap<'a, &'a str, usize>,
    /// The symbol names of the linked objects this unit defines only
    /// tentatively, which `-fcommon` may make common symbols.
    /// C99: §6.9.2 paragraph 2, p. 143; PDF p. 155.
    tentative_objects: ArenaSet<'a, &'a str>,
    /// Bindings whose address is taken, which therefore live in memory.
    pub(super) address_taken: ArenaSet<'a, usize>,
    /// The functions whose designator is used other than as a direct
    /// callee ([`address_taken::addressed_functions`]).
    pub(super) addressed_functions: ArenaSet<'a, usize>,
    /// Globals of static locals and `__func__`, which have no linkage.
    statics: ArenaMap<'a, usize, GlobalId>,
    /// Keyed by literal and [`string_form`]: narrow, `L`, `u8`, `u`, `U`.
    strings: ArenaMap<'a, (LiteralId, u8), GlobalId>,
    /// One static object per file-scope compound literal syntax node. New
    /// initializers join the explicit queue, never recursively lower syntax.
    compound_literals: ArenaMap<'a, usize, GlobalId>,
    /// Static objects to define: global, type, initializer and, for a
    /// flexible array member the initializer fills, where the member
    /// begins and where the bytes the initializer writes end.
    static_initializers: ArenaVec<
        'a,
        (
            GlobalId,
            TypeId,
            &'tu Initializer<'tu>,
            Option<FlexibleArray>,
        ),
    >,
    /// Next candidate for a string literal's internal symbol.
    next_string_suffix: u64,
    /// User names reserved before generating internal storage.
    reserved_names: ArenaSet<'a, &'a str>,
    /// Internal storage cannot be reused by a linked object declaration.
    generated_globals: ArenaSet<'a, GlobalId>,
    /// Conflicting definitions are isolated while later functions are checked.
    conflicting_names: ArenaSet<'a, &'a str>,
    /// Each generated base probes a suffix at most once.
    next_name_suffix: ArenaMap<'a, &'a str, u64>,
    /// The private copies of `always_inline` GNU and C99 inline bodies,
    /// by the identity of the entity they stand in for at direct calls.
    /// The emitted symbol is not a key: a different entity may name it
    /// with an assembler label (glibc's `__REDIRECT`) and must still call
    /// the external definition.
    private_bodies: ArenaMap<'a, StringCacheId, FuncId>,
    /// The plain inline-only definitions lowered as unreferenced copies
    /// that the LLVM back end emits as `available_externally` bodies
    /// ([`Unit::lower_plain_inline_bodies`]).
    plain_inline: ArenaSet<'a, usize>,
    /// The IR function that holds the body of each function definition
    /// declared for lowering, by its control identity: the private copy of
    /// an inline definition, not the external function it stands in for.
    /// A label's address names this function ([`Self::label_target`]).
    bodies: ArenaMap<'a, FunctionId, FuncId>,
    /// The function definitions with a label whose address is evaluated
    /// (`LabelFacts::evaluated`); an address in an operand of `sizeof`
    /// names no label. Static tables, of the function or of functions
    /// nested in it, may hold those addresses, so its body has to be
    /// emitted where its labels are named: it is no
    /// `available_externally` copy, whose body the
    /// back ends drop, and no inliner expands a function whose labels
    /// have addresses anyway (GCC: "function can never be inlined because
    /// it contains a computed goto"). GNU extension: GCC manual, "Labels
    /// as Values".
    addressed_labels: ArenaSet<'a, FunctionId>,
    /// Symbols whose entity names a visibility, which `-fvisibility=`
    /// leaves alone.
    pub(super) explicit_visibility: ArenaSet<'a, Symbol>,
    /// The definitions whose bodies use `__builtin_va_arg_pack ()` or its
    /// length, by entity identity, as for `private_bodies`.
    pub(super) pack_functions: ArenaMap<'a, StringCacheId, &'tu FunctionRecord<'tu>>,
    /// Their copies specialized for calls, in declaration order
    /// (`argument_pack.rs`), each copy's index by function, and the indexes
    /// of the copies a lowered body calls that are still to be lowered.
    pub(super) pack_copies: ArenaVec<'a, super::argument_pack::PackCopy<'a, 'tu>>,
    pub(super) pack_copy_index: ArenaMap<'a, FuncId, usize>,
    /// The declarations of internal functions using the pack whose address
    /// is taken, with their definitions, whose bodies
    /// `argument_pack::lower_live_copies` lowers if the address is live.
    pub(super) pack_addresses: ArenaMap<'a, FuncId, &'tu FunctionRecord<'tu>>,
    /// The unit's GNU nested functions (`nested.rs`).
    pub(super) nested: super::nested::NestedFunctions<'a>,
    /// Each lowered direct call of an `always_inline` function, with the
    /// calling function and its binding, kept when the command line lends
    /// features (`target_features.rs`).
    pub(super) inlined_calls:
        ArenaVec<'a, (FuncId, Option<usize>, super::target_features::InlinedCall)>,
    /// `UndefinedBehaviorSanitizer`'s options and static data (`sanitizer.rs`).
    pub(super) sanitizer: super::sanitizer::UnitSanitizer<'a>,
    /// The versions of each function `target_clones` made an indirect
    /// function, in the attribute's order (`multiversion.rs`).
    pub(super) clones: ArenaMap<'a, FuncId, &'a [FuncId]>,
    /// What each of those versions' bodies is lowered with.
    pub(super) clone_bodies: ArenaMap<'a, FuncId, super::multiversion::CloneBody<'tu>>,
    /// The version whose body is being lowered, if one is.
    pub(super) current_clone: Option<(FuncId, super::multiversion::CloneBody<'tu>)>,
    /// The widest vector registers, in bytes, that the code of any function
    /// of the unit has, once [`Unit::widest_code`] measured them.
    widest_code: core::cell::Cell<Option<u64>>,
    /// The version of a multiversioned function each version's function
    /// is, by its index (`target_versions.rs`).
    pub(super) version_bodies: ArenaMap<'a, FuncId, usize>,
    /// The indirect functions Clang makes of a function `target_clones`
    /// gives versions, which `-fvisibility=` reaches as definitions.
    pub(super) indirect_definitions: ArenaSet<'a, Symbol>,
}

impl<'a, 'tu, 'ir> Unit<'a, 'tu, 'ir> {
    /// Declares reachable function definitions and defines reachable objects.
    /// Returns reachable function definitions in order, each with its function
    /// if it is to be lowered: inline definitions and unsupported
    /// signatures have none.
    /// C99: §6.2.7 paragraph 4, p. 40; PDF p. 52; §6.9.2 paragraph 2,
    /// p. 143; PDF p. 155.
    pub(super) fn declare_items(
        &mut self,
        syntax: &ParsedTranslationUnit<'tu>,
        errors: &mut ArenaVec<'_, LoweringError>,
    ) -> ArenaVec<'a, (&'tu FunctionRecord<'tu>, Option<FuncId>)> {
        self.reachable = self.reachable_items();
        self.check_extensions(errors);
        self.fix_global_registers(errors);
        self.file_scope_asm(syntax, errors);
        // Reserve every user spelling before any initializer or body creates
        // internal storage (GNU labels extend C99 §6.2.2p2).
        for (index, binding) in self.sema.bindings.iter().enumerate() {
            if !binding.needs_entity_policy() {
                continue;
            }
            let name = if binding.linkage == Linkage::None {
                self.symbol_request(index).map(|r| r.name)
            } else {
                Some(self.symbol_name(index))
            };
            if let Some(name) = name {
                _ = self.reserved_names.insert(name);
                if binding.origin.is_intrinsic()
                    && self.symbol_request(index).is_none()
                    && let Some(runtime) = binding.origin.library()
                {
                    _ = self.reserved_names.insert(runtime);
                }
            }
        }
        // Reserve an alias with its definition's completed layout even when
        // the alias's C identifier differs (GNU extension to C99 §6.2.2p2).
        for definition in self.sema.definitions {
            let binding = self.sema.bindings[definition.binding];
            // An initialized global register variable, which Clang
            // accepts, defines no object.
            if matches!(
                definition.kind,
                DefinitionKind::Object | DefinitionKind::Tentative
            ) && binding.linkage != Linkage::None
                && self.sema.entities.global_register(binding).is_none()
            {
                if definition.kind == DefinitionKind::Tentative {
                    _ = self
                        .tentative_objects
                        .insert(self.symbol_name(definition.binding));
                }
                let previous = self
                    .defined_objects
                    .insert(self.symbol_name(definition.binding), definition.binding);
                if let Some(previous) = previous
                    && self.sema.bindings[previous].name.name != binding.name.name
                {
                    errors.push(LoweringError::unsupported(
                        Construct::AssemblerLabel,
                        binding.name.source_vectors,
                    ));
                    // Refuse these declarations without suppressing later
                    // function diagnostics (C99 §5.1.1.3p1).
                    _ = self
                        .conflicting_names
                        .insert(self.symbol_name(definition.binding));
                }
            }
        }
        let mut functions = ArenaVec::with_capacity_in(self.sema.functions.len(), self.tables);
        let mut bodies = ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, self.tables);
        let mut omitted = ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, self.tables);
        for record in self.declaration_order() {
            // A nested function is emitted with the body around it or not
            // at all, `used` or not, as in GCC: its static objects may
            // name that body's labels, so they go with it.
            // GNU extension: GCC manual, "Nested Functions".
            let emitted = if self.enclosing_function(record.scope).is_some() {
                self.nested_reachable(record)
            } else {
                record
                    .binding
                    .is_none_or(|binding| self.reachable.contains(&binding))
            };
            if !emitted {
                if let Some(binding) = record.binding {
                    _ = omitted.insert(binding);
                }
                continue;
            }
            let mut func = self.declare_definition(record).unwrap_or_else(|error| {
                errors.push(error);
                None
            });
            if let Some(id) = func
                && !bodies.insert(id)
            {
                errors.push(LoweringError::unsupported(
                    Construct::AssemblerLabel,
                    record.syntax.source_vectors,
                ));
                func = None;
            }
            if let Some(id) = func {
                _ = self.bodies.insert(record.control.id, id);
            }
            // A function `target_clones` makes versions of: its body is
            // each version's (`multiversion.rs`).
            if let Some(clones) = func.and_then(|id| self.clones_of(id)) {
                if let Some(&first) = clones.first() {
                    _ = self.bodies.insert(record.control.id, first);
                }
                functions.extend(clones.iter().map(|&clone| (record, Some(clone))));
                continue;
            }
            functions.push((record, func));
        }
        for definition in self.sema.definitions {
            let binding = self.sema.bindings[definition.binding];
            if !matches!(
                definition.kind,
                DefinitionKind::Object | DefinitionKind::Tentative
            ) || binding.linkage == Linkage::None
                || !self.reachable.contains(&definition.binding)
                || self.sema.entities.global_register(binding).is_some()
            {
                continue;
            }
            if self
                .conflicting_names
                .contains(self.symbol_name(definition.binding))
            {
                continue;
            }
            let initializer = self
                .sema
                .entity(definition.binding)
                .expect(super::ENTITY_FACTS)
                .initializer;
            if definition.kind == DefinitionKind::Object && initializer.is_none() {
                errors.push(LoweringError::missing(
                    "object definition initializer is not retained",
                    binding.name.source_vectors,
                ));
                continue;
            }
            match self.define_object(definition.binding, None, initializer) {
                | Ok(global) => self.describe_global(definition.binding, global, None),
                | Err(error) => errors.push(error),
            }
        }
        // A retained local can be inside an unevaluated operand. Define its
        // storage independently of the executable walk (C99 §6.2.4p3).
        let mut owners = ArenaVec::new_in(self.tables);
        owners.resize(self.sema.scopes.len(), None);
        for function in self.sema.functions {
            owners[function.scope] = function.binding;
        }
        for (index, scope) in self.sema.scopes.iter().enumerate() {
            if scope.kind != ScopeKind::Function {
                owners[index] = scope.parent.and_then(|parent| owners[parent]);
            }
        }
        for definition in self.sema.definitions {
            let binding = self.sema.bindings[definition.binding];
            if !matches!(
                definition.kind,
                DefinitionKind::Object | DefinitionKind::Tentative
            ) || binding.linkage != Linkage::None
                || !binding.duration.is_static_or_thread()
                || !self.reachable.contains(&definition.binding)
            {
                continue;
            }
            let Some(owner) = owners[binding.scope] else {
                continue;
            };
            // A `used` nested function that is not emitted reaches its
            // static objects all the same.
            if omitted.contains(&owner) {
                continue;
            }
            let name = self.static_owner_name(owner);
            let initializer = self
                .sema
                .entity(definition.binding)
                .expect(super::ENTITY_FACTS)
                .initializer;
            if let Err(error) = self.define_object(definition.binding, Some(name), initializer) {
                errors.push(error);
            }
        }
        self.declare_aliases_and_initializers(errors);
        functions
    }

    /// The function definitions in source order, except that the
    /// `always_inline` bodies among them take their slots in the order Clang
    /// creates their LLVM functions ([`Self::clang_creation_order`]), those
    /// it never creates last. The
    /// module's function order is LLVM's, so LLVM's always-inliner, which
    /// visits bodies in it, and the resolution of inline copies for the
    /// other back ends (`optimizer/always_inline.rs`) both follow it, and
    /// both choose as Clang does where expanding one recursive body into
    /// another decides which calls stay calls.
    fn declaration_order(&self) -> ArenaVec<'a, &'tu FunctionRecord<'tu>> {
        let mut records: ArenaVec<'a, &'tu FunctionRecord<'tu>> =
            ArenaVec::with_capacity_in(self.sema.functions.len(), self.tables);
        records.extend(self.sema.functions.iter());
        let always = |binding: usize| {
            self.sema
                .entity_attributes(binding)
                .is_some_and(|attributes| attributes.inlining == Inlining::Always)
                && self.sema.function_policy(binding).is_some_and(|policy| {
                    matches!(
                        policy.body,
                        BodyEmission::PrivateInline | BodyEmission::Definition
                    )
                })
        };
        let mut slots = ArenaVec::new_in(self.tables);
        for (index, record) in records.iter().enumerate() {
            if record
                .binding
                .is_some_and(|binding| self.reachable.contains(&binding) && always(binding))
            {
                slots.push(index);
            }
        }
        if slots.len() < 2 {
            return records;
        }
        let ranks = self.clang_creation_order();
        let mut sorted: ArenaVec<'_, &'tu FunctionRecord<'tu>> =
            ArenaVec::with_capacity_in(slots.len(), self.tables);
        sorted.extend(slots.iter().map(|&index| records[index]));
        // Bodies Clang never creates, referenced only from code it skips,
        // come after the others, so their copies expand nothing first.
        sorted.sort_by_key(|record| {
            let rank = record.binding.and_then(|binding| ranks[binding]);
            (rank.is_none(), rank)
        });
        for (&index, record) in slots.iter().zip(sorted) {
            records[index] = record;
        }
        records
    }

    /// Whether this unit defines the linked object `binding`, tentatively
    /// included. C99: §6.9.2p2, p. 143; PDF p. 155.
    pub(super) fn defines_object(&self, binding: usize) -> bool {
        self.defines_object_named(self.symbol_name(binding))
    }

    /// Whether this unit defines the linked object named `name`, tentatively
    /// included. C99: §6.9.2p2, p. 143; PDF p. 155.
    pub(super) fn defines_object_named(&self, name: &str) -> bool {
        self.defined_objects.contains_key(name)
    }

    /// Whether this unit defines the linked object `binding` only
    /// tentatively. C99: §6.9.2p2, p. 143; PDF p. 155.
    pub(super) fn defines_tentatively(&self, binding: usize) -> bool {
        self.tentative_objects.contains(self.symbol_name(binding))
    }

    /// Projects the module plan's body decision for declaration modifier gates.
    /// C99: §6.7.4p6-7, pp. 112-113; PDF pp. 124-125; §6.9p3-5,
    /// p. 140; PDF p. 152.
    pub(super) fn emits_function(&self, binding: usize) -> bool {
        self.reachable.contains(&binding)
            && (self
                .sema
                .function_policy(binding)
                .is_some_and(|policy| policy.body != BodyEmission::InlineOnly)
                || self.plain_inline.contains(&binding))
    }

    /// Whether the inline-only definition `binding` is lowered as a private
    /// body: it is `always_inline` and has no inline assembly. Emission,
    /// reachability and the declaration gates share this one decision, so
    /// a private body's own references and refusals count as emitted ones.
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125. GNU extension: GCC
    /// manual, "Common Function Attributes", `always_inline`.
    pub(super) fn private_inline(&self, binding: usize) -> bool {
        self.sema
            .function_policy(binding)
            .is_some_and(|policy| policy.body == BodyEmission::PrivateInline)
            || self.plain_inline.contains(&binding)
    }

    /// Whether `binding` is a plain inline-only definition lowered as an
    /// optional copy ([`Self::lower_plain_inline_bodies`]).
    pub(super) fn optional_inline_body(&self, binding: usize) -> bool {
        self.plain_inline.contains(&binding)
    }

    /// Lowers every plain inline-only definition without inline assembly,
    /// attribute refusals, `noinline` or address-taken labels
    /// ([`Self::addressed_labels`]), as a copy that nothing calls:
    /// the LLVM back end emits it as the external function's
    /// `available_externally` body, as Clang does when it optimizes, so
    /// LLVM can expand calls where Clang does; the other back ends drop it.
    /// Returns whether there is any such definition. These bodies were not
    /// lowered before, and their constructs must not refuse the unit: one
    /// that does not lower stays bodiless (`lowering::lower_unit`).
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
    pub(super) fn lower_plain_inline_bodies(&mut self) -> bool {
        for record in self.sema.functions {
            let Some(binding) = record.binding else {
                continue;
            };
            if self.addressed_labels.contains(&record.control.id) {
                continue;
            }
            let refused = self
                .sema
                .symbols
                .refusals
                .iter()
                .any(|refusal| refusal.owner == Some(binding))
                || self
                    .sema
                    .entities
                    .refusals
                    .iter()
                    .any(|refusal| refusal.owner == Some(binding));
            if !record.assembly
                && !refused
                && self
                    .sema
                    .function_policy(binding)
                    .is_some_and(|policy| policy.body == BodyEmission::InlineOnly)
                && self
                    .sema
                    .entity_attributes(binding)
                    .is_none_or(|attributes| attributes.inlining != Inlining::Never)
            {
                _ = self.plain_inline.insert(binding);
            }
        }
        !self.plain_inline.is_empty()
    }

    /// Declares a function definition's symbol; `None` when its body is
    /// not lowered for a C99 inline-only or GNU extern-inline definition.
    /// The semantic pass decides emission once for the interpreter and LLVM.
    /// C99: §6.7.4p6-7, pp. 112-113; PDF pp. 124-125; §6.9p5,
    /// p. 140; PDF p. 152. GNU extension: GCC manual, "Inline":
    /// <https://gcc.gnu.org/onlinedocs/gcc/Inline.html>.
    fn declare_definition(
        &mut self,
        record: &FunctionRecord<'tu>,
    ) -> Result<Option<FuncId>, LoweringError> {
        let source = record.syntax.source_vectors;
        if self
            .sema
            .correspondence
            .declaration(record.syntax.declarator)
            .is_none()
        {
            return Err(LoweringError::missing(
                "function definition occurrence is not retained",
                source,
            ));
        }
        let Some(binding) = record.binding else {
            return Err(LoweringError::missing(
                "a function definition has no binding",
                source,
            ));
        };
        let scope = self.sema.bindings[binding].scope;
        if self.sema.scopes[scope].kind != ScopeKind::File {
            return self.declare_nested(record, binding).map(Some);
        }
        // A version of a multiversioned function is a function of its own
        // (`target_versions.rs`).
        if let Some(version) = self.version_body(binding) {
            return version.map_err(|kind| at(kind, source));
        }
        // GNU extension: GCC manual, "Constructing Calls". Each direct call
        // gets its own copy of a body that uses the argument pack. A `used`
        // one is declared now: it is emitted whatever calls it, so the walk
        // over live code (`argument_pack::lower_live_copies`) lowers its own
        // body, as for a live address.
        if self.copies_only(record) {
            if self.sema.bindings[binding].linkage == Linkage::Internal
                && self
                    .sema
                    .entity_attributes(binding)
                    .is_some_and(|attributes| attributes.used)
            {
                _ = self.function(binding).map_err(|kind| at(kind, source))?;
            }
            return Ok(None);
        }
        if self.sema.function_policy(binding).is_some_and(|policy| {
            matches!(
                policy.body,
                BodyEmission::InlineOnly | BodyEmission::PrivateInline
            )
        }) {
            return self.private_body(binding, record);
        }
        self.function(binding)
            .map(Some)
            .map_err(|kind| at(kind, source))
    }

    /// An inline definition supplies no external definition, but an
    /// `always_inline` one must still reach its direct calls, as GCC and
    /// Clang expand it there (MinGW-w64's `FORCEINLINE` `intsafe.h`
    /// functions, which no library defines). Its body becomes an internal
    /// function that direct calls name and the inliner expands; its address
    /// stays the external symbol's. A body with inline assembly keeps
    /// calling the external definition instead, as MinGW-w64's
    /// `intrin-impl.h` expects: there the library's definition is the
    /// assembly's own.
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125 (a call to an inline
    /// function may use the inline or the external definition).
    /// GNU extension: GCC manual, "Common Function Attributes",
    /// `always_inline`, and "Inline".
    fn private_body(
        &mut self,
        binding: usize,
        record: &FunctionRecord<'tu>,
    ) -> Result<Option<FuncId>, LoweringError> {
        if !self.private_inline(binding) {
            return Ok(None);
        }
        if self.plain_inline.contains(&binding) {
            return self.plain_inline_body(binding, record);
        }
        let source = record.syntax.source_vectors;
        let external = self.symbol_name(binding);
        let identity = self.binding_identity(binding);
        if let Some(&func) = self.private_bodies.get(&identity) {
            return Ok(Some(func));
        }
        let signature = self
            .signature_for_binding(binding)
            .map_err(|kind| at(kind, source))?;
        let base = format_in!(self.tables, "{external}.always_inline");
        let name = self.unique_name(base);
        let func = self
            .module
            .declare_function(name, signature, IrLinkage::Internal);
        self.module.function_mut(func).inlining = InlineControl::Always;
        // Name the external function the copy stands in for, declaring it
        // when nothing else has, so the LLVM back end can emit Clang's
        // `available_externally` form. A symbol clash keeps the plain
        // private copy, as does a wrapper of its own symbol (glibc's
        // fortify wrappers before 2.40): as that body, its call to the
        // symbol would call itself. So does a body with address-taken
        // labels, which is never expanded ([`Self::addressed_labels`]).
        if !self.addressed_labels.contains(&record.control.id)
            && let Ok(external) = self.function(binding)
        {
            let name = self.module.function(external).name;
            if !self.calls_own_symbol(binding, name) {
                self.module.set_inline_copy_of(func, name);
            }
        }
        // Private copies keep the entity's attribute-only return contract.
        // C99: §7.13.2.1p4, p. 244; PDF p. 256 (longjmp resumes setjmp).
        self.module.function_mut(func).returns_twice = self
            .sema
            .entity_attributes(binding)
            .is_some_and(|attributes| attributes.returns_twice);
        self.module.function_mut(func).nothrow = self.nothrow(binding);
        _ = self.private_bodies.insert(identity, func);
        Ok(Some(func))
    }

    /// The unreferenced copy of the plain inline-only definition `binding`
    /// ([`Self::lower_plain_inline_bodies`]), when its external function is
    /// an ordinary declaration with the same signature, which the LLVM back
    /// end can give the body. Otherwise the body is not lowered, as before.
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
    fn plain_inline_body(
        &mut self,
        binding: usize,
        record: &FunctionRecord<'tu>,
    ) -> Result<Option<FuncId>, LoweringError> {
        let source = record.syntax.source_vectors;
        let Ok(external) = self.function(binding) else {
            return Ok(None);
        };
        let signature = self
            .signature_for_binding(binding)
            .map_err(|kind| at(kind, source))?;
        let declaration = self.module.function(external);
        if declaration.signature != signature
            || declaration.linkage != IrLinkage::External
            || declaration.body.is_some()
            || self.calls_own_symbol(binding, declaration.name)
        {
            return Ok(None);
        }
        let name = declaration.name;
        let base = format_in!(self.tables, "{name}.inline");
        let copy = self.unique_name(base);
        let func = self
            .module
            .declare_function(copy, signature, IrLinkage::Internal);
        self.module.set_inline_copy_of(func, name);
        self.module.function_mut(func).returns_twice = self
            .sema
            .entity_attributes(binding)
            .is_some_and(|attributes| attributes.returns_twice);
        self.module.function_mut(func).nothrow = self.nothrow(binding);
        Ok(Some(func))
    }

    /// Whether the inline definition `binding` refers to its own symbol
    /// through another entity, an assembler label (glibc's `__REDIRECT`)
    /// or a builtin's library name: such a body is no copy of the external
    /// definition but a wrapper of it, and Clang does not emit it as
    /// `available_externally` (its `isTriviallyRecursive`).
    fn calls_own_symbol(&self, binding: usize, name: &str) -> bool {
        let identity = self.binding_identity(binding);
        self.sema.references.iter().any(|reference| {
            let data = self.sema.bindings[reference.binding];
            reference.owner == binding
                && data.kind == BindingKind::Function
                && (data.origin.library() == Some(name)
                    || (data.needs_entity_policy()
                        && data.linkage != Linkage::None
                        && self.symbol_name(reference.binding) == name
                        && self.binding_identity(reference.binding) != identity))
        })
    }

    /// The function a direct call to `binding` runs: the private copy of an
    /// `always_inline` inline body when there is one, else the function
    /// the binding names. Only bindings of the inline definition's entity
    /// use the private copy; another entity labelled with the same symbol
    /// calls the external definition.
    /// C99: §6.7.4p6, pp. 112-113; PDF pp. 124-125.
    pub(super) fn direct_callee(&mut self, binding: usize) -> Result<FuncId, LoweringErrorKind> {
        self.check_versions_returned_apart(binding)?;
        if let Some(version) = self.own_version(binding) {
            return Ok(version);
        }
        if self.sema.bindings[binding].linkage == Linkage::External
            && let Some(&func) = self.private_bodies.get(&self.binding_identity(binding))
        {
            return Ok(func);
        }
        self.function(binding)
    }

    /// Whether every direct call of the function `binding` passes its
    /// pointer arguments through `subobject` hints: it is `always_inline`,
    /// or uses the GNU argument pack, whose calls call `always_inline`
    /// copies. Expanded into its callers, its object-size queries can then
    /// find the subobject each argument names.
    /// GNU extension: GCC manual, "Object Size Checking".
    pub(super) fn hints_subobjects(&self, binding: usize) -> bool {
        self.pack_function(binding).is_some()
            || self
                .sema
                .entity_attributes(binding)
                .is_some_and(|attributes| attributes.inlining == Inlining::Always)
    }

    /// The function whose address a C expression or static initializer takes.
    /// That address can reach another object, which calls it as its own
    /// compiler would, whatever the function's linkage.
    pub(super) fn addressed_function(
        &mut self,
        binding: usize,
    ) -> Result<FuncId, LoweringErrorKind> {
        self.check_reachable_function(binding)?;
        self.check_versions_returned_apart(binding)?;
        self.function(binding)
    }

    /// Refuses a function that another object can call when bcc would pass or
    /// return its arguments otherwise ([`Self::check_foreign_vectors`]).
    fn check_reachable_function(&self, binding: usize) -> Result<(), LoweringErrorKind> {
        let TypeKind::Function {
            result,
            parameters,
            variadic,
            prototype,
            ..
        } = self.sema.types.kind(self.sema.bindings[binding].ty)
        else {
            return Ok(());
        };
        self.check_foreign_vectors(
            parameters.iter().copied(),
            result,
            variadic && prototype,
            core::iter::empty(),
            self.target_vector_threshold(binding)
                .filter(|_| !self.own_vectors(binding)),
            (self.function_vectors(binding), self.target_vectors(binding)),
        )
    }

    /// The function a function binding names, declaring it on first use
    /// with the signature of the binding's type.
    pub(super) fn function(&mut self, binding: usize) -> Result<FuncId, LoweringErrorKind> {
        let data = self.sema.bindings[binding];
        if let Some(func) = self.nested_function(binding) {
            return Ok(func);
        }
        if let Some(weakref) = self.weakref(binding) {
            return self.weak_function(binding, weakref);
        }
        if let Some(versions) = self.target_versions(binding) {
            return self.versioned_function(binding, versions);
        }
        if data.linkage == Linkage::Internal && !self.reachable.contains(&binding) {
            return Err(LoweringErrorKind::MissingFact(
                "lowering referenced an omitted internal function",
            ));
        }
        if data.linkage != Linkage::Internal {
            self.check_reachable_function(binding)?;
        }
        let name = self.symbol_name(binding);
        // Builtin aliases describe the C binding, never the exact assembler
        // label chosen by the user (GNU extension to C99 §6.2.2p2).
        let runtime = self
            .symbol_request(binding)
            .is_none()
            .then(|| data.origin.library())
            .flatten();
        let name = runtime.unwrap_or(name);
        if let Some(Symbol::Function(func)) = self.module.symbol(name) {
            // A builtin alias names the symbol of its library function, so
            // where the unit keeps an internal function of that spelling
            // the call reaches it, as the assembler binds GCC's and Clang's
            // `call fprintf_unlocked` to the local symbol (C99 §7.1.3p1;
            // GNU extension: GCC manual, "Other Builtins"). The alias is
            // called with the builtin's own type, which a definition of
            // another one cannot take.
            if runtime.is_some()
                && self.module.function(func).linkage == IrLinkage::Internal
                && self.signature_for_binding(binding)? != self.module.function(func).signature
            {
                return Err(LoweringErrorKind::Unsupported(Construct::Builtin));
            }
            // A `weakref` left this symbol weak, and this use is a reference
            // of its own.
            if self.module.function(func).linkage == IrLinkage::Weak
                && self.module.function(func).body.is_none()
                && self.clones_of(func).is_none()
            {
                self.module.function_mut(func).linkage = self.ir_linkage(binding);
            }
            return Ok(func);
        }
        if self.module.symbol(name).is_some() {
            return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
        }
        let signature = if self.unprototyped_external(binding) {
            // C99 §6.5.2.2p6: a declaration without a prototype accepts
            // default-promoted arguments. LLVM represents this open external
            // interface with a variadic declaration, not a zero-argument one.
            let TypeKind::Function { result, .. } = self.sema.types.kind(data.ty) else {
                return Err(LoweringErrorKind::MissingFact(
                    "an external binding has no function type",
                ));
            };
            let vectors = self.command_line_vectors();
            let signature = self.signature_of([], result, true, vectors, self.tables)?;
            self.module.intern(signature)
        } else {
            // The symbol has its definition's signature, whichever binding
            // declares it first: an inline-only body is not declared ahead
            // of the calls, and a call through the `int ()` an implicit
            // declaration gave passes the definition's parameters (C99
            // §6.5.2.2p6, pp. 71-72; PDF pp. 83-84; §6.7.4p6, pp. 112-113;
            // PDF pp. 124-125). An emitted definition declares it first.
            let definition = self
                .sema
                .entity(binding)
                .and_then(|entity| entity.function)
                .unwrap_or(binding);
            self.signature_for_binding(definition)?
        };
        let func = self
            .module
            .declare_function(name, signature, self.ir_linkage(binding));
        self.symbol_attributes(binding, Symbol::Function(func));
        if let Some(versions) = self.clone_versions(binding) {
            self.multiversion(binding, func, versions)?;
        }
        // Only calls reach the copies of an internal function using the
        // argument pack; its address designates its own body, lowered only if
        // live code takes it (`argument_pack::lower_live_copies`).
        if data.linkage == Linkage::Internal
            && let Some(record) = self.pack_function(binding)
            && self.copies_only(record)
        {
            _ = self.pack_addresses.insert(func, record);
        }
        Ok(func)
    }

    /// The `weakref` declared on `binding`'s entity, if it has one. It has
    /// internal linkage, so its name says which declarations are the entity's.
    /// GNU extension: GCC manual, "Common Function Attributes", weakref.
    fn weakref(&self, binding: usize) -> Option<(Option<usize>, StringCacheId)> {
        let weakrefs = self.sema.symbols.weakrefs;
        if weakrefs.is_empty() {
            return None;
        }
        let data = self.sema.bindings[binding];
        if data.linkage != Linkage::Internal {
            return None;
        }
        weakrefs
            .iter()
            .find(|weakref| self.sema.bindings[weakref.binding].name.name == data.name.name)
            .map(|weakref| (weakref.target, weakref.name))
    }

    /// The function a `weakref` names: its target's own symbol if this unit
    /// declares one, so its uses are ordinary, else a weak undefined symbol.
    fn weak_function(
        &mut self,
        binding: usize,
        (target, name): (Option<usize>, StringCacheId),
    ) -> Result<FuncId, LoweringErrorKind> {
        if let Some(target) = target {
            return self.function(target);
        }
        let name = self.context.string_cache.at(name);
        match self.module.symbol(name) {
            | Some(Symbol::Function(func)) => Ok(func),
            | Some(Symbol::Global(_)) =>
                Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel)),
            | None => {
                let signature = self.signature_for_binding(binding)?;
                Ok(self
                    .module
                    .declare_function(name, signature, IrLinkage::Weak))
            },
        }
    }

    /// The object a `weakref` names, as [`Self::weak_function`] finds a
    /// function.
    fn weak_object(
        &mut self,
        binding: usize,
        (target, name): (Option<usize>, StringCacheId),
    ) -> Result<GlobalId, LoweringErrorKind> {
        if let Some(target) = target {
            return self.object(target);
        }
        let name = self.context.string_cache.at(name);
        match self.module.symbol(name) {
            | Some(Symbol::Global(global)) => Ok(global),
            | Some(Symbol::Function(_)) =>
                Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel)),
            | None => {
                let declaration = self.global_declaration(binding, IrLinkage::Weak)?;
                Ok(self.module.declare_global(name, declaration))
            },
        }
    }

    /// An external declaration without a prototype or a known definition.
    /// Known old-style definitions keep their actual parameter signature.
    /// C99: §6.5.2.2 paragraph 6, pp. 71-72; PDF pp. 83-84.
    pub(super) fn unprototyped_external(&self, binding: usize) -> bool {
        self.sema
            .unprototyped_external(binding)
            .expect(super::ENTITY_FACTS)
    }

    /// The IR signature of a C function type: one parameter per declared
    /// parameter, after the adjustments of §6.7.5.3 paragraphs 7-8, p. 119;
    /// PDF p. 131. An unprototyped type has no fixed parameters.
    pub(super) fn signature_for_binding(
        &mut self,
        binding: usize,
    ) -> Result<SigId, LoweringErrorKind> {
        let ty = self.sema.bindings[binding].ty;
        let vectors = self.function_vectors(binding);
        if self.msvc_setjmp(binding)
            && let TypeKind::Function {
                result, parameters, ..
            } = self.sema.types.kind(ty)
        {
            // The frame argument is a pointer, as the buffer is.
            let parameters = [parameters[0], parameters[0]];
            let signature = self.signature_of(parameters, result, false, vectors, self.tables)?;
            return Ok(self.module.intern(signature));
        }
        let Some(extension) = self.sema.function_extensions.function(binding) else {
            return self.signature_with(ty, vectors);
        };
        let TypeKind::Function {
            result,
            parameters,
            variadic,
            ..
        } = self.sema.types.kind(ty)
        else {
            return self.signature_with(ty, vectors);
        };
        let mut expanded = ArenaVec::new_in(self.tables);
        for (index, &parameter) in parameters.iter().enumerate() {
            expanded.push(parameter);
            if extension
                .sizes
                .iter()
                .any(|size| size.index as usize == index)
            {
                expanded.push(extension.size_type);
            }
        }
        let signature = self.signature_of(
            expanded.iter().copied(),
            result,
            variadic,
            vectors,
            self.tables,
        )?;
        Ok(self.module.intern(signature))
    }

    /// Whether `binding` is the Microsoft C runtime's x64 `_setjmp` or
    /// `_setjmpex`, which `<setjmp.h>` declares with the buffer alone but
    /// which takes in its second argument register the frame its `longjmp`
    /// unwinds to, 0 for none. `cl` treats them as intrinsics that pass the
    /// caller's frame, and Clang passes `llvm.frameaddress(0)`, so a call
    /// gets that argument too ([`Self::signature_for_binding`]); without it
    /// `longjmp` unwinds to whatever the register held. Like Clang, which
    /// adds the frame only when the call's one argument is a pointer and the
    /// function is the library's, this leaves alone a `_setjmp` of another
    /// parameter type or with internal linkage: a file that does not include
    /// `<setjmp.h>` may give the name to a function of its own.
    /// MSVC extension: Microsoft Learn, "setjmp" (x64 unwinding);
    /// C99: §7.13.1.1, p. 243; PDF p. 255; §7.1.3 paragraph 1, p. 166;
    /// PDF p. 178.
    pub(super) fn msvc_setjmp(&self, binding: usize) -> bool {
        let data = &self.sema.bindings[binding];
        self.target == Target::WindowsMsvc
            && data.linkage == Linkage::External
            && matches!(self.symbol_name(binding), "_setjmp" | "_setjmpex")
            && matches!(
                self.sema.types.kind(data.ty),
                TypeKind::Function {
                    parameters: [buffer],
                    prototype: true,
                    variadic: false,
                    ..
                } if matches!(self.sema.types.kind(*buffer), TypeKind::Pointer(_))
            )
    }

    pub(super) fn signature(&mut self, ty: TypeId) -> Result<SigId, LoweringErrorKind> {
        let vectors = self.command_line_vectors();
        self.signature_with(ty, vectors)
    }

    /// The IR signature of the function type `ty`, whose vectors travel as
    /// `vectors` says.
    fn signature_with(
        &mut self,
        ty: TypeId,
        vectors: VectorAvx,
    ) -> Result<SigId, LoweringErrorKind> {
        let TypeKind::Function {
            result,
            parameters,
            variadic,
            ..
        } = self.sema.types.kind(ty)
        else {
            return Err(LoweringErrorKind::MissingFact(
                "a function has no function type",
            ));
        };
        let signature = self.signature_of(
            parameters.iter().copied(),
            result,
            variadic,
            vectors,
            self.tables,
        )?;
        Ok(self.module.intern(signature))
    }

    /// The calling-convention facts of a vector parameter or result
    /// ([`super::vectors::abi_layout`]) under the claimed compiler's rules.
    fn vector_abi_layout<'s>(
        &self,
        ty: TypeId,
        result: bool,
        avx: bool,
        zmm: Zmm,
        scratch: &'s Bump,
    ) -> Result<AggregateLayout<'s>, LoweringErrorKind> {
        super::vectors::abi_layout(
            &self.sema.types,
            ty,
            crate::abi::Convention::of(self.target),
            self.rules(),
            super::vectors::Registers { result, avx, zmm },
            scratch,
        )
    }

    /// Whether AVX changes how vectors of 32 bytes and more travel.
    fn avx(&self) -> bool {
        self.context.configuration.code_options().x86_features.avx()
    }

    /// How the command line has vectors of 32 and 64 bytes travel.
    pub(super) fn command_line_vectors(&self) -> VectorAvx {
        let avx = self.avx();
        VectorAvx {
            arguments:     avx,
            result:        avx,
            record_result: avx,
            zmm:           if self
                .context
                .configuration
                .code_options()
                .x86_features
                .avx512()
            {
                Zmm::Whole
            } else {
                Zmm::Memory
            },
            piece:         0,
        }
    }

    /// How function `binding`'s vectors of 32 bytes and more travel, in its
    /// definition and in each call of it: as the command line has them,
    /// unless its own `target` attribute turns AVX or AVX512F on
    /// ([`Self::own_vectors`]). GCC then passes them and returns one in YMM
    /// or ZMM registers by the function's own instruction set
    /// (`classify_argument` reads the function's `TARGET_AVX` and
    /// `TARGET_AVX512F`); Clang classifies the arguments by the unit's
    /// features and returns the vector whole, which LLVM returns in YMM0 or
    /// ZMM0 for a function with AVX or AVX512F, but a record holding one in
    /// memory: `getIndirectReturnResult` returns only a non-aggregate
    /// directly.
    /// System V AMD64 psABI §3.2.3, "Classification", rule 1, `__m256` and
    /// `__m512`; Clang `X86_64ABIInfo::classifyReturnType` and
    /// `X86_64ABIInfo::getIndirectReturnResult`
    /// (`clang/lib/CodeGen/Targets/X86.cpp`).
    ///
    /// Every function, internal ones too, passes 64-byte vectors as the
    /// psABI has them for its features: whole in ZMM registers under
    /// AVX512F, where the native back end refuses them by name
    /// (`docs/design/avx512.md`).
    ///
    /// LLVM spreads a whole vector result over the widest registers of the
    /// function that returns or receives it, by that function's own
    /// features, so a caller with wider registers (a `target_clones` clone,
    /// a version, a `target` function, or code an inliner moved into one)
    /// would read it from others. Where the unit has such code, a function's
    /// result that spreads over several of its own registers is named as
    /// those registers ([`AggregateFlags::XMM_PIECES`],
    /// [`AggregateFlags::YMM_PIECES`]), which is how the function returns it
    /// anyway, so that each direct call receives it there whatever the
    /// calling code's features.
    pub(super) fn function_vectors(&self, binding: usize) -> VectorAvx {
        let vectors = if self.own_vectors(binding) {
            self.target_vectors(binding)
        } else {
            self.command_line_vectors()
        };
        vectors.with_piece(self.code_piece(self.vector_features(Some(binding))))
    }

    /// The registers, in bytes each, that code with AVX and AVX512F as
    /// `features` names for a whole vector result it returns or receives
    /// ([`VectorAvx::piece`]): its own widest, where the unit has code with
    /// wider ones, else none. One rule for a function's own signature, its
    /// direct calls and the calls through a pointer that code makes, so
    /// that two signatures name the same registers exactly when the
    /// functions' registers are the same.
    pub(super) fn code_piece(&self, (avx, avx512): (bool, bool)) -> u16 {
        let own = vector_width(avx, avx512);
        if own < 64
            && own < self.widest_code()
            && crate::abi::Convention::of(self.target) == crate::abi::Convention::SystemV
        {
            u16::try_from(own).unwrap_or(0)
        } else {
            0
        }
    }

    /// The widest vector registers, in bytes, that the code of any function
    /// in the unit has: the command line's, a `target` attribute's (a
    /// version's among them) or a `target_clones` clone's.
    pub(super) fn widest_code(&self) -> u64 {
        if let Some(width) = self.widest_code.get() {
            return width;
        }
        let (avx, avx512) = self.vector_features(None);
        let mut widest = vector_width(avx, avx512);
        for binding in 0..self.sema.bindings.len() {
            let Some(attributes) = self.sema.entity_attributes(binding) else {
                continue;
            };
            let targets = attributes.target.into_iter().chain(
                attributes
                    .clones
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|version| version.target),
            );
            for target in targets {
                widest = widest.max(vector_width(target.code().avx(), target.code().avx512()));
            }
        }
        self.widest_code.set(Some(widest));
        widest
    }

    /// How the claimed compiler has vectors of 32 and 64 bytes travel to and
    /// from function `binding`, whose `target` attribute turns AVX or
    /// AVX512F on where the command line has neither
    /// ([`Self::function_vectors`]).
    pub(super) fn target_vectors(&self, binding: usize) -> VectorAvx {
        self.vectors_under(self.attribute_target(binding))
    }

    /// How the code of function `binding`'s body being lowered passes and
    /// returns vectors of 32 and 64 bytes to a callee that takes them as it
    /// does ([`Self::target_vectors`] under [`Self::code_target`]): a
    /// pointer's callee among them, which neither compiler knows, so both
    /// classify by the calling body's instruction set, a version's or a
    /// `target_clones` clone's own included.
    pub(super) fn body_vectors(&self, binding: usize) -> VectorAvx {
        self.vectors_under(self.code_target(binding))
    }

    /// [`Self::target_vectors`] for code under `target`, or under the
    /// command line without one.
    fn vectors_under(&self, target: Option<&crate::target::FunctionTarget>) -> VectorAvx {
        let gcc = self.rules() == crate::configuration::RuleSet::Gcc;
        let unit = self.command_line_vectors();
        let (avx, avx512) = target.map_or((unit.result, unit.in_zmm()), |target| {
            let code = target.code();
            (code.avx(), code.avx512())
        });
        if gcc {
            VectorAvx {
                arguments:     avx,
                result:        avx,
                record_result: avx,
                zmm:           if avx512 { Zmm::Whole } else { Zmm::Memory },
                piece:         0,
            }
        } else {
            VectorAvx {
                result: avx,
                ..unit
            }
        }
    }

    /// Whether something other than this unit's direct calls may reach
    /// function `binding`: it is external, or
    /// [`address_taken::addressed_functions`] found it.
    pub(super) fn reached_elsewhere(&self, binding: usize) -> bool {
        self.sema.bindings[binding].linkage != Linkage::Internal
            || self.addressed_functions.contains(&binding)
    }

    /// Whether function `binding`, which something other than this unit's
    /// calls may reach ([`Self::reached_elsewhere`]), has a `target`
    /// attribute that turns AVX or AVX512F on where the command line has
    /// them off, under System V, and turns nothing off: its vectors then
    /// travel as its own compiler would pass them
    /// ([`Self::function_vectors`]).
    pub(super) fn own_vectors(&self, binding: usize) -> bool {
        crate::abi::Convention::of(self.target) == crate::abi::Convention::SystemV
            && self.reached_elsewhere(binding)
            && self.turns_vectors_on(binding)
    }

    /// Whether function `binding`'s `target` attribute turns AVX or AVX512F
    /// on where the command line has them off, and turns nothing off.
    pub(super) fn turns_vectors_on(&self, binding: usize) -> bool {
        self.turns_vectors_on_under(self.attribute_target(binding))
    }

    /// Whether the code of function `binding`'s body being lowered turns AVX
    /// or AVX512F on where the command line has them off, and turns nothing
    /// off ([`Self::code_target`]).
    pub(super) fn body_turns_vectors_on(&self, binding: usize) -> bool {
        self.turns_vectors_on_under(self.code_target(binding))
    }

    /// Whether `target` turns AVX or AVX512F on where the command line has
    /// them off, and turns nothing off.
    fn turns_vectors_on_under(&self, target: Option<&crate::target::FunctionTarget>) -> bool {
        target.is_some_and(|target| {
            self.context
                .configuration
                .code_options()
                .x86_features
                .target_turns_vectors_on(target)
        })
    }

    /// The smallest vector whose convention function `binding`'s `target`
    /// attribute changes, if it changes one.
    pub(super) fn target_vector_threshold(&self, binding: usize) -> Option<u64> {
        self.vector_threshold_under(self.attribute_target(binding))
    }

    /// The smallest vector whose convention the code of function `binding`'s
    /// body being lowered changes from the command line's, if it changes
    /// one ([`Self::code_target`]).
    pub(super) fn body_vector_threshold(&self, binding: usize) -> Option<u64> {
        self.vector_threshold_under(self.code_target(binding))
    }

    /// The smallest vector whose convention `target` changes, if it changes
    /// one.
    fn vector_threshold_under(
        &self,
        target: Option<&crate::target::FunctionTarget>,
    ) -> Option<u64> {
        target.and_then(|target| {
            self.context
                .configuration
                .code_options()
                .x86_features
                .target_vector_threshold(target)
        })
    }

    /// Whether `binding` has a `target` attribute that changes how vectors of
    /// 32 bytes and more travel.
    pub(super) fn target_vector_abi(&self, binding: usize) -> bool {
        self.vector_abi_under(self.attribute_target(binding))
    }

    /// Whether `target` changes how vectors of 32 bytes and more travel.
    pub(super) fn vector_abi_under(&self, target: Option<&crate::target::FunctionTarget>) -> bool {
        target.is_some_and(|target| {
            self.context
                .configuration
                .code_options()
                .x86_features
                .target_changes_vector_abi(target)
        })
    }

    /// Refuses what GCC or Clang would pass or return otherwise than bcc, for a
    /// function another object can reach, or a call of one: a vector at least
    /// as wide as `target_threshold` where a `target` attribute that
    /// [`Self::own_vectors`] does not follow changes how it travels (32
    /// bytes where it changes AVX, 64 where it changes only AVX512F), or of
    /// 32 bytes where an option bcc only warns about gives it YMM or ZMM
    /// registers bcc doesn't use, and under GCC's convention a variadic
    /// function's named one in YMM or ZMM,
    /// since LLVM keeps such a function's named vectors on the stack, as
    /// Clang's convention says (`CC_X86_64_C` has `CCIfNotVarArg`). `avx`
    /// says whether the function's convention passes vectors whole, from the
    /// command line or from its own `target` attribute
    /// ([`Self::function_vectors`]), and `attributed` how the function whose
    /// `target` attribute sets `target_threshold` would pass them by its own
    /// features ([`Self::target_vectors`]): a vector that travels alike in
    /// both is not refused. An internal function whose address nothing
    /// takes has only bcc's callers and keeps bcc's convention.
    /// C99 §6.7.5.3p9 (a variadic function's named parameters); GCC
    /// `classify_argument` and `function_arg_64`; System V AMD64 psABI
    /// §3.2.3.
    pub(super) fn check_foreign_vectors(
        &self,
        named: impl Iterator<Item = TypeId> + Clone,
        result: TypeId,
        variadic: bool,
        unnamed: impl Iterator<Item = TypeId>,
        target_threshold: Option<u64>,
        (vectors, attributed): (VectorAvx, VectorAvx),
    ) -> Result<(), LoweringErrorKind> {
        let types = &self.sema.types;
        let unknown = self
            .context
            .configuration
            .code_options()
            .x86_features
            .unknown_vector_abi();
        let positions = named.clone().map(|ty| (ty, false)).chain([(result, true)]);
        // Measuring a type can walk a deep tree of records, so only a
        // threshold pays for it.
        let thresholds = unknown.is_some() || target_threshold.is_some();
        for (ty, is_result) in positions.filter(|_| thresholds) {
            let bytes = super::wide_vectors::widest_vector(types, ty)?;
            let moved = || -> Result<bool, LoweringErrorKind> {
                Ok(self.travel(ty, is_result, vectors)?
                    != self.travel(ty, is_result, attributed)?)
            };
            if unknown.is_some_and(|smallest| bytes >= smallest)
                || target_threshold.is_some_and(|smallest| bytes >= smallest) && moved()?
            {
                return Err(LoweringErrorKind::Unsupported(Construct::ForeignVectorAbi));
            }
        }
        // Among the `...` a vector is on the stack whatever the features,
        // but GCC passes a record wrapping one as the calling function's
        // features classify it.
        if target_threshold.is_some() && self.rules() == crate::configuration::RuleSet::Gcc {
            for ty in unnamed {
                if super::vectors::shape(types, ty).is_none()
                    && self.travels_whole_with(ty, vectors)?
                        != self.travels_whole_with(ty, attributed)?
                {
                    return Err(LoweringErrorKind::Unsupported(Construct::ForeignVectorAbi));
                }
            }
        }
        if variadic && self.rules() == crate::configuration::RuleSet::Gcc {
            for ty in named {
                if self.travels_whole_with(ty, vectors)? {
                    return Err(LoweringErrorKind::Unsupported(
                        Construct::VariadicNamedVector,
                    ));
                }
            }
        }
        Ok(())
    }

    /// How a named argument (`result` false) or result of type `ty` travels
    /// in a function whose convention is `vectors`: in memory or the
    /// registers its classification gives (`None`), or whole in XMM, YMM or
    /// ZMM registers (16, 32 or 64, the widest the function's features give
    /// the value).
    fn travel(
        &self,
        ty: TypeId,
        result: bool,
        vectors: VectorAvx,
    ) -> Result<Option<u8>, LoweringErrorKind> {
        let avx = if result {
            vectors.result
        } else {
            vectors.arguments
        };
        let width = vector_width(avx, vectors.in_zmm());
        // A vector: whole in the registers of the function's width (on
        // Win64, as an argument, a reference to each), in the registers its
        // classification gives, or in memory.
        if let Some(shape) = super::vectors::shape(&self.sema.types, ty) {
            let layout = self.vector_abi_layout(ty, result, avx, vectors.zmm, self.tables)?;
            return Ok(if layout.flags.contains(AggregateFlags::WIDE) {
                Some(u8::try_from(width.min(shape.size)).unwrap_or(u8::MAX))
            } else {
                (!layout.scalars.is_empty()).then_some(0)
            });
        }
        let whole = if result {
            self.result_travels_whole(ty, vectors)?
        } else {
            self.travels_whole_with(ty, vectors)?
        };
        let bytes = super::wide_vectors::widest_vector(&self.sema.types, ty)?;
        Ok(whole.then_some(if vectors.in_zmm() && bytes >= 64 {
            64
        } else if avx {
            32
        } else {
            16
        }))
    }

    /// Whether an argument of type `ty` travels whole in a YMM or ZMM register
    /// when it is named and one is free, in a function whose convention passes
    /// arguments as `vectors` says.
    pub(super) fn travels_whole_with(
        &self,
        ty: TypeId,
        vectors: VectorAvx,
    ) -> Result<bool, LoweringErrorKind> {
        let types = &self.sema.types;
        let avx = vectors.arguments;
        if !avx || crate::abi::Convention::of(self.target) != crate::abi::Convention::SystemV {
            return Ok(false);
        }
        if super::vectors::shape(types, ty).is_some() {
            return Ok(self
                .vector_abi_layout(ty, false, avx, vectors.zmm, self.tables)?
                .flags
                .contains(AggregateFlags::WIDE));
        }
        super::wide_vectors::record_travels_whole(types, ty, self.rules(), vectors.native())
    }

    /// Whether a result of type `ty` travels whole in YMM or ZMM registers in
    /// a function whose convention returns it as `vectors` says.
    fn result_travels_whole(
        &self,
        ty: TypeId,
        vectors: VectorAvx,
    ) -> Result<bool, LoweringErrorKind> {
        let types = &self.sema.types;
        if crate::abi::Convention::of(self.target) != crate::abi::Convention::SystemV {
            return Ok(false);
        }
        if super::vectors::shape(types, ty).is_some() {
            return Ok(vectors.result
                && self
                    .vector_abi_layout(ty, true, vectors.result, vectors.zmm, self.tables)?
                    .flags
                    .contains(AggregateFlags::WIDE));
        }
        Ok(vectors.record_result
            && super::wide_vectors::record_travels_whole(
                types,
                ty,
                self.rules(),
                vectors.native(),
            )?)
    }

    /// Whether `ty` is a vector of 32 or 64 bytes that the Win64 convention
    /// passes whole as Clang does, one reference for each piece the
    /// function's registers hold ([`super::vectors::abi_layout`]).
    pub(super) fn win64_whole_vector(&self, ty: TypeId) -> bool {
        let types = &self.sema.types;
        crate::abi::Convention::of(self.target) == crate::abi::Convention::Win64
            && super::vectors::shape(types, ty).is_some_and(|shape| shape.size >= 32)
            && !super::wide_vectors::int128_lanes(types, ty)
    }

    /// Refuses a Win64 call from function `caller` whose `...` hold a vector
    /// of type among `unnamed` that the caller's registers split (more than
    /// the widest of them holds): LLVM passes it as one reference per
    /// piece, but Clang's `va_arg` reads one reference, so Clang's own build
    /// of such a call is wrong.
    pub(super) fn check_win64_unnamed_vectors(
        &self,
        caller: Option<usize>,
        mut unnamed: impl Iterator<Item = TypeId>,
    ) -> Result<(), LoweringErrorKind> {
        let (avx, avx512) = self.caller_vector_features(caller);
        let split = unnamed.any(|ty| {
            self.win64_whole_vector(ty)
                && super::vectors::shape(&self.sema.types, ty)
                    .is_some_and(|shape| shape.size > vector_width(avx, avx512))
        });
        if split {
            return Err(LoweringErrorKind::Unsupported(
                Construct::Win64VariadicVector,
            ));
        }
        Ok(())
    }

    /// AVX and AVX512F in the code of function `binding` being lowered, or
    /// the command line's: a version's or clone's own in its body
    /// ([`Self::code_target`]), where [`Self::vector_features`] gives those
    /// the resolver's callers pass by.
    pub(super) fn caller_vector_features(&self, binding: Option<usize>) -> (bool, bool) {
        self.target_vector_features(binding.and_then(|binding| self.code_target(binding)))
    }

    /// AVX and AVX512F that the refusal of a direct call whose vectors two
    /// functions' features would give different registers
    /// ([`Self::check_call_features`]) and `-Wpsabi` read for the code of
    /// function `binding` being lowered: a `target` version's own, as
    /// Clang's check reads them ([`Self::caller_vector_features`]), but the
    /// command line's for a `target_clones` clone, as before
    /// multiversioning had its own features. Clang checks every clone's
    /// body by the first listed clone's features (the declaration's, at
    /// multiversion index 0), so it refuses a call that bcc passes right
    /// and compiles, wrong, one that a later clone's features would
    /// refuse. A clone's direct call of a function that is not itself
    /// multiversioned skips this check: bcc passes the callee's vectors as
    /// the callee takes them and refuses only what the clone's own
    /// registers cannot reach ([`Self::check_callee_registers`]).
    /// Clang `X86_64TargetCodeGenInfo::checkFunctionCallABI`
    /// (`clang/lib/CodeGen/Targets/X86.cpp`).
    pub(super) fn checked_vector_features(&self, binding: Option<usize>) -> (bool, bool) {
        match binding {
            | Some(binding) if self.clone_versions(binding).is_some() => self.vector_features(None),
            | binding => self.caller_vector_features(binding),
        }
    }

    /// AVX and AVX512F in function `binding`'s code, or the command line's.
    pub(super) fn vector_features(&self, binding: Option<usize>) -> (bool, bool) {
        self.target_vector_features(binding.and_then(|binding| self.attribute_target(binding)))
    }

    /// AVX and AVX512F under `target`, or the command line's without one.
    fn target_vector_features(
        &self,
        target: Option<&crate::target::FunctionTarget>,
    ) -> (bool, bool) {
        target.map_or_else(
            || {
                let features = self.context.configuration.code_options().x86_features;
                (features.avx(), features.avx512())
            },
            |target| (target.code().avx(), target.code().avx512()),
        )
    }

    /// Refuses a direct call from `from` (a function, or none for a file's
    /// initializer) to `callee`, whose convention is
    /// `vectors`, that passes or returns a vector of 32 bytes (64 bytes)
    /// where only one of the two functions, or of `callee`'s `target_clones`
    /// versions, has AVX (AVX512F): LLVM gives the vector the registers each
    /// function's own features say, so the two would not agree. Clang
    /// refuses every such call by the vector's type ("AVX vector argument of
    /// type ... without 'avx512f' enabled changes the ABI"), and so do
    /// Clang's rules here; GCC only warns (`-Wpsabi`), so under its rules
    /// the call is refused only where the vector travels in registers, a
    /// vector in memory travelling alike whatever the features.
    /// Clang `X86_64TargetCodeGenInfo::checkFunctionCallABI`
    /// (`clang/lib/CodeGen/Targets/X86.cpp`); System V AMD64 psABI §3.2.3.
    pub(super) fn check_call_features(
        &self,
        from: Option<usize>,
        callee: usize,
        arguments: impl Iterator<Item = TypeId>,
        result: TypeId,
        vectors: VectorAvx,
    ) -> Result<(), LoweringErrorKind> {
        let (avx, avx512) = self.checked_vector_features(from);
        let clones = self
            .sema
            .entity_attributes(callee)
            .and_then(|attributes| attributes.clones)
            .unwrap_or(&[]);
        let versions = || {
            core::iter::once(self.vector_features(Some(callee))).chain(clones.iter().map(
                |version| {
                    version.target.map_or_else(
                        || self.vector_features(None),
                        |target| (target.code().avx(), target.code().avx512()),
                    )
                },
            ))
        };
        let mut differ = (false, false);
        for (version_avx, version_avx512) in versions() {
            differ.0 |= version_avx != avx;
            differ.1 |= version_avx512 != avx512;
        }
        if !differ.0 && !differ.1 {
            return Ok(());
        }
        // Under Clang's rules a result of up to four vector registers comes
        // back whole, in the registers the function's features give, so AVX
        // alone moves one of 64 bytes or more where the two functions' return
        // it differently; Clang compiles such a call (with a `-Wpsabi`
        // warning) and its build returns wrong values. One that neither
        // returns in registers travels alike.
        let whole_result = self.rules() != crate::configuration::RuleSet::Gcc;
        let returned_alike = |this: &Self, ty: TypeId| -> Result<bool, LoweringErrorKind> {
            let own = this.travel(ty, true, VectorAvx::of(avx, avx512))?;
            for (version_avx, version_avx512) in versions() {
                if this.travel(ty, true, VectorAvx::of(version_avx, version_avx512))? != own {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        let refused = |this: &Self, ty: TypeId, result: bool| -> Result<bool, LoweringErrorKind> {
            let bytes = super::wide_vectors::widest_vector(&this.sema.types, ty)?;
            Ok(bytes >= 64 && differ.1
                || bytes == 32 && differ.0
                || result && whole_result && bytes >= 64 && differ.0 && !returned_alike(this, ty)?)
        };
        // Win64 vectors follow Clang's convention under either identity, and
        // pass by reference as many pointers as the function's registers
        // split them into, so a vector type is refused there under GCC's
        // rules too.
        let by_type = self.rules() != crate::configuration::RuleSet::Gcc
            || crate::abi::Convention::of(self.target) == crate::abi::Convention::Win64;
        // `void`, a function type, an incomplete type or an array adjusted
        // away travels in no register; only a complete object can.
        let object =
            |this: &Self, ty: TypeId| super::wide_vectors::has_layout(&this.sema.types, ty);
        let typed = |this: &Self, ty: TypeId| {
            by_type && super::vectors::shape(&this.sema.types, ty).is_some()
        };
        for ty in arguments.filter(|&ty| object(self, ty)) {
            if (typed(self, ty) || self.travels_whole_with(ty, vectors)?)
                && refused(self, ty, false)?
            {
                return Err(LoweringErrorKind::Unsupported(Construct::AvxCallee));
            }
        }
        if object(self, result)
            && (typed(self, result) || self.result_travels_whole(result, vectors)?)
            && refused(self, result, true)?
        {
            return Err(LoweringErrorKind::Unsupported(Construct::AvxCallee));
        }
        Ok(())
    }

    /// Whether a call whose fixed parameters have the C types `named`
    /// passes and returns its values alike under `vectors`, the callee's
    /// convention, and `body`, the calling body's own: the registers a
    /// callee names for its result ([`Self::function_vectors`]) are its own
    /// convention's, and [`Self::check_callee_registers`] decides whether
    /// the caller reaches them.
    pub(super) fn passes_alike(
        &self,
        named: impl IntoIterator<Item = TypeId> + Clone,
        result: TypeId,
        variadic: bool,
        (vectors, body): (VectorAvx, VectorAvx),
        scratch: &Bump,
    ) -> Result<bool, LoweringErrorKind> {
        Ok(self
            .signature_of(named.clone(), result, variadic, vectors, scratch)?
            .same_but_pieces(self.signature_of(named, result, variadic, body, scratch)?))
    }

    /// Refuses a direct call, of `signature` under the callee's convention,
    /// from the code of function `calling` (or a file's initializer) to
    /// `callee`, that passes or returns a vector travelling whole in vector
    /// registers ([`AggregateFlags::WIDE`]) the caller cannot reach: LLVM
    /// splits such a value into the widest registers of the function that
    /// passes or receives it, by that function's own features, whether a
    /// `target` attribute, a version or a `target_clones` clone gives them.
    /// A result the caller would split into wider registers than the callee
    /// comes back in the callee's, which its signature names
    /// ([`Self::function_vectors`]) and the caller has too; one the caller
    /// would split into narrower registers, or an argument the two split
    /// differently, is refused. The `...` travel on the stack whatever the
    /// features, so only the first `named` parameters count.
    /// System V AMD64 psABI §3.2.3, "Passing" and "Returning of Values";
    /// LLVM `CC_X86_64_C` and `RetCC_X86Common` (`X86CallingConv.td`).
    pub(super) fn check_callee_registers(
        &self,
        signature: Signature<'_>,
        named: usize,
        (calling, callee): (Option<usize>, usize),
    ) -> Result<(), LoweringErrorKind> {
        if crate::abi::Convention::of(self.target) != crate::abi::Convention::SystemV {
            return Ok(());
        }
        let (avx, avx512) = self.caller_vector_features(calling);
        let body_width = vector_width(avx, avx512);
        // The callee's own features: a clone's when it calls itself, as GCC
        // calls the version being lowered.
        let (avx, avx512) = if self.own_version(callee).is_some() {
            self.caller_vector_features(Some(callee))
        } else {
            self.vector_features(Some(callee))
        };
        let callee_width = vector_width(avx, avx512);
        if body_width == callee_width {
            return Ok(());
        }
        let hidden = usize::from(signature.result_param().is_some());
        for aggregate in signature.aggregates {
            let (layout, result) = match aggregate.abi {
                | ParamAbi::Result(layout) => (layout, true),
                | ParamAbi::Aggregate(layout) if (aggregate.index as usize) < named + hidden =>
                    (layout, false),
                | _ => continue,
            };
            if !layout.flags.contains(AggregateFlags::WIDE) {
                continue;
            }
            let theirs = layout.size.min(callee_width);
            let ours = layout.size.min(body_width);
            let named_registers = u64::from(layout.flags.piece()) == theirs;
            if ours != theirs && (!result || ours < theirs || !named_registers) {
                return Err(LoweringErrorKind::Unsupported(Construct::AvxCallee));
            }
        }
        Ok(())
    }

    /// `layout`, for a record value of type `ty`, marked if AVX lets the record
    /// travel whole in a YMM register. A transparent union's first member
    /// decides for an argument, which `first` names.
    fn with_wide_record<'s>(
        &self,
        ty: TypeId,
        mut layout: AggregateLayout<'s>,
        avx: bool,
        zmm: bool,
    ) -> Result<AggregateLayout<'s>, LoweringErrorKind> {
        let native = if zmm {
            super::wide_vectors::ZMM_BYTES
        } else {
            super::wide_vectors::YMM_BYTES
        };
        if avx
            && crate::abi::Convention::of(self.target) == crate::abi::Convention::SystemV
            && super::wide_vectors::record_travels_whole(
                &self.sema.types,
                ty,
                self.rules(),
                native,
            )?
        {
            layout.flags |= AggregateFlags::WIDE;
            layout.scalars = &[];
        }
        Ok(layout)
    }

    /// Whose rules the claimed compiler identity follows where GCC's and
    /// Clang's calling conventions differ.
    pub(super) fn rules(&self) -> crate::configuration::RuleSet {
        self.context.configuration.compiler_identity().rules()
    }

    /// The pre-ABI signature of a call or function whose fixed parameters
    /// have the C types `parameters`. A structure or union parameter is a
    /// `ptr` to a copy the caller makes, described by
    /// [`ParamAbi::Aggregate`]; a structure or union result is returned
    /// through a `ptr` to the receiving object inserted as parameter 0 and
    /// described by [`ParamAbi::Result`], and the signature has no result.
    /// A System V transparent union parameter also records its first
    /// member, which takes the registers ([`types::argument_layout`]).
    /// A parameter or result of an integer type narrower than `int` records
    /// its signedness, or that it is `_Bool`
    /// ([`Extension`](crate::ir::Extension)). The lists are allocated in
    /// `scratch`.
    /// C99: §6.5.2.2 paragraph 4, p. 71; PDF p. 83 (arguments are passed
    /// by value); §6.9.1 paragraph 10, p. 142; PDF p. 154 (each parameter is
    /// an object of the callee).
    pub(super) fn signature_of<'s>(
        &self,
        parameters: impl IntoIterator<Item = TypeId>,
        result: TypeId,
        variadic: bool,
        vectors: VectorAvx,
        scratch: &'s Bump,
    ) -> Result<Signature<'s>, LoweringErrorKind> {
        let types = &self.sema.types;
        let mut params = ArenaVec::new_in(scratch);
        let mut aggregates = ArenaVec::new_in(scratch);
        let mut extensions = ArenaVec::new_in(scratch);
        let mut noundef = ArenaVec::new_in(scratch);
        let result_representation = repr(types, result)?;
        let result = match result_representation {
            // GNU: a result of variable size is returned in memory the
            // caller allocates at its run-time size and passes first, as
            // GCC returns it; it has no constant layout to describe.
            // GNU extension: GCC manual, "Variable Length".
            | Repr::Aggregate if types::variable_size(types, result) => {
                noundef.push(0);
                params.push(Type::Ptr);
                None
            },
            | Repr::Void => None,
            | representation
                if matches!(representation, Repr::Aggregate | Repr::Complex { .. })
                    || types::limb_argument(types, result) =>
            {
                params.push(Type::Ptr);
                let layout = if super::vectors::shape(types, result).is_some() {
                    let layout =
                        self.vector_abi_layout(result, true, vectors.result, vectors.zmm, scratch)?;
                    pinned(layout, vectors.piece)
                } else {
                    self.with_wide_record(
                        result,
                        types::object_layout(types, result, self.rules(), scratch)?,
                        vectors.record_result,
                        vectors.in_zmm(),
                    )?
                };
                aggregates.push(AggregateParam {
                    index: 0,
                    abi:   ParamAbi::Result(layout),
                });
                None
            },
            | representation => representation.value_type(),
        };
        for parameter in parameters {
            match repr(types, parameter)? {
                // GNU: a record of variable size is passed by invisible
                // reference, as GCC passes it: a pointer to the caller's
                // copy, which is the parameter object.
                // GNU extension: GCC manual, "Variable Length".
                | Repr::Aggregate if types::variable_size(types, parameter) => {
                    noundef.push(
                        u32::try_from(params.len())
                            .map_err(|_| LoweringErrorKind::MissingFact("too many parameters"))?,
                    );
                    params.push(Type::Ptr);
                },
                | representation
                    if matches!(representation, Repr::Aggregate | Repr::Complex { .. })
                        || types::limb_argument(types, parameter) =>
                {
                    let index = u32::try_from(params.len())
                        .map_err(|_| LoweringErrorKind::MissingFact("too many parameters"))?;
                    // Ordinary aggregates constrain only the caller-owned
                    // copy's pointer; complex scalar descriptors also cover
                    // their meaningful component bytes.
                    noundef.push(index);
                    params.push(Type::Ptr);
                    let layout = if super::vectors::shape(types, parameter).is_some() {
                        self.vector_abi_layout(
                            parameter,
                            false,
                            vectors.arguments,
                            vectors.zmm,
                            scratch,
                        )?
                    } else {
                        self.with_wide_record(
                            parameter,
                            types::argument_layout(
                                types,
                                self.target,
                                parameter,
                                self.rules(),
                                scratch,
                            )?,
                            vectors.arguments,
                            vectors.in_zmm(),
                        )?
                    };
                    let layout = if variadic
                        && self.rules() == crate::configuration::RuleSet::Clang
                        && crate::abi::Convention::of(self.target)
                            == crate::abi::Convention::SystemV
                    {
                        variadic_stack_argument(layout)
                    } else {
                        layout
                    };
                    aggregates.push(AggregateParam {
                        index,
                        abi: ParamAbi::Aggregate(layout),
                    });
                },
                | representation => {
                    // Clang's scalar-argument model: evaluating an
                    // indeterminate scalar argument is UB. C99 §6.2.6.1p5
                    // covers trap reads; §6.3.2.1p2 is lvalue conversion.
                    // The broader assumption is documented in middle-end.md.
                    noundef.push(
                        u32::try_from(params.len())
                            .map_err(|_| LoweringErrorKind::MissingFact("too many parameters"))?,
                    );
                    if let Some(extension) = representation.extension() {
                        let index = u32::try_from(params.len())
                            .map_err(|_| LoweringErrorKind::MissingFact("too many parameters"))?;
                        extensions.push(ExtendedParam { index, extension });
                    }
                    params.push(representation.value_type().ok_or(
                        LoweringErrorKind::MissingFact("a parameter has no value type"),
                    )?);
                },
            }
        }
        Ok(Signature {
            params: scratch.alloc_slice_copy(&params),
            result,
            variadic,
            variadic_fixed: None,
            aggregates: scratch.alloc_slice_copy(&aggregates),
            extensions: scratch.alloc_slice_copy(&extensions),
            result_extension: result_representation.extension(),
            noundef: scratch.alloc_slice_copy(&noundef),
            // Bundled Clang emits no C return noundef at -O0.
            result_noundef: false,
            variadic_noundef: variadic,
            chain: false,
        })
    }

    /// The global holding a static-duration object, declaring it on first
    /// use. An object with linkage is found by name; `__func__` is defined
    /// when first used.
    pub(super) fn object(&mut self, binding: usize) -> Result<GlobalId, LoweringErrorKind> {
        if let Some(&global) = self.statics.get(&binding) {
            return Ok(global);
        }
        if let Some(weakref) = self.weakref(binding) {
            return self.weak_object(binding, weakref);
        }
        let data = self.sema.bindings[binding];
        // A global register variable has no object: only an address taken
        // before the declaration that names its register reaches here
        // (GCC 13.3 reports an internal error for one).
        if self.sema.entities.global_register(data).is_some() {
            return Err(LoweringErrorKind::Unsupported(
                Construct::RegisterVariableAddress,
            ));
        }
        if data.linkage == Linkage::Internal && !self.reachable.contains(&binding) {
            return Err(LoweringErrorKind::MissingFact(
                "lowering referenced an omitted internal object",
            ));
        }
        if data.linkage == Linkage::None {
            let (stem, function, text) = match self
                .sema
                .entity(binding)
                .and_then(|entity| entity.definition)
                .map(|definition| definition.kind)
            {
                | Some(DefinitionKind::FunctionName(text)) => ("__func__", Some(text), text),
                | Some(DefinitionKind::PrettyFunctionName { function, text }) =>
                    ("__PRETTY_FUNCTION__", function, text),
                | _ =>
                    return Err(LoweringErrorKind::MissingFact(
                        "a static local is used before its declaration",
                    )),
            };
            return Ok(self.function_name(binding, stem, function, text));
        }
        let name = self.symbol_name(binding);
        if self.conflicting_names.contains(name) {
            return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
        }
        match self.module.symbol(name) {
            | Some(Symbol::Global(global)) => {
                if self.generated_globals.contains(&global) {
                    return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
                }
                // A `weakref` left this symbol weak, and this use is a
                // reference of its own.
                if self.module.global(global).linkage == IrLinkage::Weak
                    && self.module.global(global).init.is_none()
                {
                    self.module.global_mut(global).linkage = self.ir_linkage(binding);
                }
                Ok(global)
            },
            | Some(Symbol::Function(_)) =>
                Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel)),
            | None => {
                // C99 §6.2.7p4, §6.9.2p2: an initializer can refer to an
                // earlier incomplete declaration. Reserve the same symbol
                // using the definition's completed type from the outset.
                // The definition's binding names the same entity, so its
                // linkage and symbol attributes are the entity's.
                let definition = self.defined_objects.get(name).copied();
                let binding = definition.unwrap_or(binding);
                let mut declaration = self.global_declaration(binding, self.ir_linkage(binding))?;
                // Writing to a const object is undefined (C99 §6.7.3p5, p. 108;
                // PDF p. 120), but GCC keeps a store through a cast to what is
                // only declared const here, and Clang drops it. busybox relies
                // on GCC's: another unit defines `bb_errno` without the const,
                // and on anything claiming to be GCC it stores directly.
                if definition.is_none() && self.rules() == crate::configuration::RuleSet::Gcc {
                    declaration.constant = false;
                }
                let global = self.module.declare_global(name, declaration);
                self.symbol_attributes(binding, Symbol::Global(global));
                Ok(global)
            },
        }
    }

    /// Defines a static-duration object: a file-scope object with linkage
    /// when `local` is `None`, else a static local of the function named
    /// `local`. A missing initializer means zero.
    /// C99: §6.7.8 paragraph 10, p. 126; PDF p. 138.
    pub(super) fn define_object(
        &mut self,
        binding: usize,
        local: Option<&str>,
        initializer: Option<&'tu Initializer<'tu>>,
    ) -> Result<GlobalId, LoweringError> {
        if let Some(&global) = self.statics.get(&binding) {
            return Ok(global);
        }
        let data = self.sema.bindings[binding];
        let source = data.name.source_vectors;
        let global = match local {
            | None => self.object(binding).map_err(|kind| at(kind, source))?,
            | Some(function) => {
                let base = format_in!(
                    self.tables,
                    "{function}.{}",
                    self.context.string_cache.at(data.name.name)
                );
                let name = if let Some(name) = self.symbol_request(binding).map(|r| r.name) {
                    if self.module.symbol(name).is_some() || self.conflicting_names.contains(name) {
                        return Err(LoweringError::unsupported(
                            Construct::AssemblerLabel,
                            source,
                        ));
                    }
                    name
                } else {
                    self.unique_name(base)
                };
                let declaration = self
                    .global_declaration(binding, IrLinkage::Internal)
                    .map_err(|kind| at(kind, source))?;
                let global = self.module.declare_global(name, declaration);
                self.symbol_attributes(binding, Symbol::Global(global));
                if self.symbol_request(binding).is_none() {
                    _ = self.generated_globals.insert(global);
                }
                _ = self.statics.insert(binding, global);
                global
            },
        };
        match initializer {
            | None => self.module.define_global(global, GlobalInit::Zero),
            | Some(initializer) => {
                self.static_initializers.push((
                    global,
                    data.ty,
                    initializer,
                    self.sema.flexible_array(binding),
                ));
                self.define_static_initializers()?;
            },
        }
        Ok(global)
    }

    /// A global's size, alignment and constancy from the object's type. An
    /// incomplete array declared but not defined here has size zero; an
    /// object whose initializer gives its flexible array member elements
    /// extends past its structure (GNU; semantic analysis owns the size).
    fn global_declaration(
        &self,
        binding: usize,
        linkage: IrLinkage,
    ) -> Result<GlobalDecl, LoweringErrorKind> {
        let data = self.sema.bindings[binding];
        let types = &self.sema.types;
        if types.unanalyzed(data.ty) {
            return Err(LoweringError::unanalyzed_kind(types, data.ty));
        }
        let align = super::alignment::variable_alignment(self.sema, self.target, binding, data.ty);
        let (size, align) = match types.layout(data.ty) {
            | Some(layout) => (layout.size, align?),
            | None => {
                let element =
                    types::target_type(types, data.ty).and_then(|element| types.layout(element));
                match element {
                    | Some(_) => (0, align?),
                    // An object declared with a structure, union, enumeration
                    // or void type that this translation unit never
                    // completes is only referenced, never defined, so its
                    // address is all lowering needs.
                    // C99 §6.2.5p22, p. 36; PDF p. 48.
                    | None if !matches!(types.kind(data.ty), TypeKind::Array(..)) =>
                        (0, Align::BYTE),
                    | None =>
                        return Err(types::layout(types, data.ty).err().unwrap_or(
                            LoweringErrorKind::MissingFact("an object type has no layout"),
                        )),
                }
            },
        };
        Ok(GlobalDecl {
            linkage,
            size: self.sema.flexible_object_size(binding).unwrap_or(size),
            align,
            // A common symbol may take another unit's definition, as
            // Clang's is never constant.
            constant: types.readonly_object(data.ty) && linkage != IrLinkage::Common,
            thread_local: data.duration
                == crate::translation_phases::semantic_analysis::Duration::Thread,
        })
    }

    /// The array behind `__func__`, `__FUNCTION__` or `__PRETTY_FUNCTION__`:
    /// the string and a null character, named for `stem` and its function.
    /// C99: §6.4.2.2 paragraph 1, p. 52; PDF p. 64.
    fn function_name(
        &mut self,
        binding: usize,
        stem: &str,
        function: Option<StringCacheId>,
        text: StringCacheId,
    ) -> GlobalId {
        let function = function
            .map(|function| self.context.string_cache.at(function))
            .filter(|function| !function.is_empty());
        let text = self.context.string_cache.at(text);
        let symbol = match function {
            | Some(function) => format_in!(self.tables, "{function}.{stem}"),
            | None => format_in!(self.tables, "{stem}"),
        };
        let symbol = self.unique_name(symbol);
        let global = self.module.declare_global(
            symbol,
            GlobalDecl {
                linkage:      IrLinkage::Internal,
                size:         text.len() as u64 + 1,
                align:        Align::BYTE,
                constant:     true,
                thread_local: false,
            },
        );
        let mut bytes = ArenaVec::with_capacity_in(text.len() + 1, self.tables);
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
        self.module.define_global(
            global,
            GlobalInit::Bytes {
                bytes:       &bytes,
                relocations: &[],
            },
        );
        _ = self.statics.insert(binding, global);
        _ = self.generated_globals.insert(global);
        global
    }

    /// The internal constant global holding a string literal's
    /// array, shared by identical literals as C99 permits (§6.4.5
    /// paragraph 6, p. 63; PDF p. 75).
    pub(super) fn string(
        &mut self,
        expression: &'tu Expression<'tu>,
    ) -> Result<GlobalId, LoweringError> {
        let ExpressionType::StringLiteral(literal) = expression.kind else {
            return Err(LoweringError::missing(
                "a string literal has no literal",
                expression.source_vectors,
            ));
        };
        let key = string_form(literal);
        if let Some(&global) = self.strings.get(&key) {
            return Ok(global);
        }
        let (bytes, align) = self.literal_bytes(expression)?;
        let name = self.string_name();
        let global = self.module.declare_global(
            name,
            GlobalDecl {
                linkage: IrLinkage::Internal,
                size: bytes.len() as u64,
                align,
                constant: true,
                thread_local: false,
            },
        );
        self.module.define_global(
            global,
            GlobalInit::Bytes {
                bytes:       &bytes,
                relocations: &[],
            },
        );
        _ = self.generated_globals.insert(global);
        _ = self.strings.insert(key, global);
        Ok(global)
    }

    /// A fresh internal constant global named after `stem`, holding `bytes`
    /// at an alignment of `align` bytes.
    pub(super) fn internal_constant(
        &mut self,
        stem: &'a str,
        bytes: &[u8],
        align: u64,
    ) -> GlobalId {
        let name = self.unique_name(stem);
        let global = self.module.declare_global(
            name,
            GlobalDecl {
                linkage:      IrLinkage::Internal,
                size:         bytes.len() as u64,
                align:        Align::from_bytes(align).unwrap_or(Align::BYTE),
                constant:     true,
                thread_local: false,
            },
        );
        self.module.define_global(
            global,
            GlobalInit::Bytes {
                bytes,
                relocations: &[],
            },
        );
        _ = self.generated_globals.insert(global);
        global
    }

    /// A fresh internal constant global holding the bytes `initializer`
    /// gives an object of type `ty`, or `None` when they need relocations.
    /// Every leaf must be an arithmetic constant or a string literal.
    pub(super) fn constant_image(
        &mut self,
        ty: TypeId,
        initializer: &'tu Initializer<'tu>,
    ) -> Result<Option<GlobalId>, LoweringError> {
        let size = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, initializer.source_vectors))?
            .size;
        let align = super::alignment::storage_alignment(&self.sema.types, ty)
            .map_err(|kind| at(kind, initializer.source_vectors))?;
        let (bytes, relocations) = self.static_bytes(ty, size, initializer, None)?;
        if !relocations.is_empty() {
            return Ok(None);
        }
        Ok(Some(self.internal_constant(
            ".initializer",
            &bytes,
            align.bytes(),
        )))
    }

    /// Encodes a literal and its terminator in the target's character units.
    /// C99: §6.4.5p5, pp. 62-63; PDF pp. 74-75;
    /// §6.7.8p14-15, p. 126; PDF p. 138.
    fn literal_bytes(
        &self,
        expression: &'tu Expression<'tu>,
    ) -> Result<(ArenaVec<'a, u8>, Align), LoweringError> {
        let info = self.sema.expression_info(peel(expression)).ok_or_else(|| {
            LoweringError::missing(
                "a string literal has no semantic type",
                expression.source_vectors,
            )
        })?;
        let align = super::alignment::storage_alignment(&self.sema.types, info.ty)
            .map_err(|kind| at(kind, expression.source_vectors))?;
        match peel(expression).kind {
            | ExpressionType::StringLiteral(StringTokenType::String(id)) =>
                Ok((self.string_bytes(id), align)),
            | ExpressionType::StringLiteral(StringTokenType::WideString(id)) => {
                let layout = self.context.configuration.layout();
                let character = layout
                    .scalar(layout.wchar_t)
                    .expect("wchar_t has a scalar layout");
                let width = usize::try_from(character.size).expect("wchar_t fits usize");
                Ok((
                    self.unit_bytes(self.context.wide_literal_units(id), width),
                    align,
                ))
            },
            // C11: §6.4.5 paragraph 6, p. 71; PDF p. 89: UTF-8 bytes,
            // `char16_t` and `char32_t` units.
            | ExpressionType::StringLiteral(StringTokenType::EncodedString(id, encoding)) => {
                let width = match encoding {
                    | LiteralEncoding::Utf8 => 1,
                    | LiteralEncoding::Utf16 => 2,
                    | LiteralEncoding::Utf32 => 4,
                };
                Ok((
                    self.unit_bytes(self.context.encoded_literal_units(id, encoding), width),
                    align,
                ))
            },
            | _ => Err(LoweringError::missing(
                "a string literal has no literal",
                expression.source_vectors,
            )),
        }
    }

    /// Little-endian code units of `width` bytes, then the null unit.
    fn unit_bytes(&self, units: impl Iterator<Item = u32>, width: usize) -> ArenaVec<'a, u8> {
        let mut bytes = ArenaVec::new_in(self.tables);
        for unit in units.chain([0]) {
            bytes.extend_from_slice(&unit.to_le_bytes()[..width]);
        }
        bytes
    }

    /// The execution bytes of a narrow string literal and its null
    /// character: a source character contributes its UTF-8 encoding and a
    /// numeric escape one byte.
    /// C99: §6.4.5 paragraph 5, pp. 62-63; PDF pp. 74-75.
    pub(super) fn string_bytes(&self, id: LiteralId) -> ArenaVec<'a, u8> {
        let units = self.context.literal_units(id);
        let mut bytes = ArenaVec::with_capacity_in(units.len() + 1, self.tables);
        for &unit in units {
            match unit {
                | LiteralUnit::Character(c) =>
                    bytes.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
                | LiteralUnit::Numeric(code) => bytes.push(code.to_le_bytes()[0]),
            }
        }
        bytes.push(0);
        bytes
    }

    /// Names each literal once, without retaining repeatedly probed suffixes.
    /// Identical literals may share storage, but different contents must keep
    /// their own arrays. C99: §6.4.5 paragraph 6, p. 63; PDF p. 75.
    fn string_name(&mut self) -> &'a str {
        if self.name_available(".str") {
            return ".str";
        }
        loop {
            let suffix = self.next_string_suffix;
            self.next_string_suffix += 1;
            let name = format_in!(self.tables, ".str.{suffix}");
            if self.name_available(name) {
                return name;
            }
        }
    }

    /// Internal storage must not take a later user's symbol.
    /// C99: §6.2.2 paragraph 2, p. 30; PDF p. 42 (GNU label extension).
    fn name_available(&self, name: &str) -> bool {
        !self.reserved_names.contains(name) && self.module.symbol(name).is_none()
    }

    /// `base`, or the next unoccupied `base.N`, probing each suffix once.
    /// C99: §6.2.2 paragraph 2, p. 30; PDF p. 42 (distinct unlinked objects).
    pub(super) fn unique_name(&mut self, base: &'a str) -> &'a str {
        if self.name_available(base) {
            return base;
        }
        loop {
            let next = self.next_name_suffix.entry(base).or_insert(1);
            let suffix = *next;
            *next += 1;
            let name = format_in!(self.tables, "{base}.{suffix}");
            if self.name_available(name) {
                return name;
            }
        }
    }

    /// Records that the unit made `global` for itself, so that no linked
    /// declaration reuses it.
    pub(super) fn note_generated_global(&mut self, global: GlobalId) {
        _ = self.generated_globals.insert(global);
    }

    pub(super) fn into_module(mut self) -> Module<'ir> {
        self.settle_dll_storage();
        self.module
    }
}

// Static initializers

impl<'a, 'tu> Unit<'a, 'tu, '_> {
    /// The bytes an address constant fills: the target's pointer size.
    /// C99: §6.2.5 paragraph 20, pp. 35-36; PDF pp. 47-48.
    fn pointer_bytes(&self) -> u64 {
        self.sema.types.target.pointer.size
    }

    /// Materialize pending static objects iteratively. Address constants may
    /// declare nested compound literals while their containing object emits.
    /// C99: §6.5.2.5p5-6, pp. 75-76; PDF pp. 87-88; §6.6p9, p. 96; PDF p. 108.
    fn define_static_initializers(&mut self) -> Result<(), LoweringError> {
        while let Some((global, ty, initializer, flexible)) = self.static_initializers.pop() {
            let size = self.module.global(global).size;
            let (bytes, relocations) = self.static_bytes(ty, size, initializer, flexible)?;
            let init = if relocations.is_empty() && bytes.iter().all(|&byte| byte == 0) {
                GlobalInit::Zero
            } else {
                GlobalInit::Bytes {
                    bytes:       &bytes,
                    relocations: &relocations,
                }
            };
            self.module.define_global(global, init);
        }
        Ok(())
    }

    /// The object of a compound literal with static or thread storage
    /// duration in a function: like a file-scope one, initialized once
    /// before the program (or thread) starts, and keeping its value between
    /// evaluations.
    /// C23 (N3220): §6.5.3.6 paragraph 7, p. 79; PDF p. 92.
    pub(super) fn local_static_literal(
        &mut self,
        expression: &'tu Expression<'tu>,
        initializer: &'tu Initializer<'tu>,
        ty: TypeId,
        thread_local: bool,
    ) -> Result<GlobalId, LoweringError> {
        let global = self.static_compound_literal(expression, initializer, ty, thread_local)?;
        self.define_static_initializers()?;
        Ok(global)
    }

    /// File-scope compound literals designate distinct unnamed static objects,
    /// as do `static` and `thread_local` ones in a function.
    /// C99: §6.5.2.5p5-6, pp. 75-76; PDF pp. 87-88.
    fn static_compound_literal(
        &mut self,
        expression: &'tu Expression<'tu>,
        initializer: &'tu Initializer<'tu>,
        ty: TypeId,
        thread_local: bool,
    ) -> Result<GlobalId, LoweringError> {
        let key = std::ptr::from_ref(expression).addr();
        if let Some(&global) = self.compound_literals.get(&key) {
            return Ok(global);
        }
        let layout = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, expression.source_vectors))?;
        let name = self.unique_name(".compound");
        let global = self.module.declare_global(
            name,
            GlobalDecl {
                linkage: IrLinkage::Internal,
                size: layout.size,
                align: super::alignment::storage_alignment(&self.sema.types, ty)
                    .map_err(|kind| at(kind, expression.source_vectors))?,
                constant: self.sema.types.readonly_object(ty) && !thread_local,
                thread_local,
            },
        );
        _ = self.compound_literals.insert(key, global);
        _ = self.generated_globals.insert(global);
        self.static_initializers
            .push((global, ty, initializer, None));
        Ok(global)
    }

    /// The bytes and relocations of a static object of type `ty` and `size`
    /// bytes initialized by `initializer`. Every leaf must be an integer
    /// constant or an address constant.
    /// C99: §6.7.8 paragraph 4, p. 125; PDF p. 137; §6.6 paragraphs 7-9,
    /// pp. 95-96; PDF pp. 107-108.
    fn static_bytes(
        &mut self,
        ty: TypeId,
        size: u64,
        initializer: &'tu Initializer<'tu>,
        flexible: Option<FlexibleArray>,
    ) -> Result<(ArenaVec<'a, u8>, ArenaVec<'a, Relocation>), LoweringError> {
        let tables = self.tables;
        let (leaves, _) =
            initializers::leaves(self.sema, ty, initializer, Storage::Static, tables)?;
        let length = usize::try_from(size).map_err(|_| {
            LoweringError::unsupported(Construct::StaticInitializer, initializer.source_vectors)
        })?;
        // GNU: elements of a flexible array member that a later list
        // replaces may lie past the storage the replacement gives the
        // member (§6.7.8p19). Those bytes are written into a longer buffer,
        // which the replacement zeroes, and cut off.
        let written = flexible
            .and_then(|flexible| usize::try_from(flexible.written).ok())
            .map_or(length, |written| written.max(length));
        // The initializer's bytes are held as one dense image, so an object
        // of 4 GiB or more is refused rather than exhausting memory.
        if u32::try_from(written).is_err() {
            return Err(LoweringError::unsupported(
                Construct::StaticInitializer,
                initializer.source_vectors,
            ));
        }
        let mut bytes = ArenaVec::with_capacity_in(written, tables);
        bytes.resize(written, 0_u8);
        let mut relocations = ArenaVec::new_in(tables);
        for leaf in leaves {
            match leaf {
                | Leaf::Zero { offset, size, .. } => {
                    let start =
                        usize::try_from(offset).expect("an initializer offset fits the object");
                    let end =
                        usize::try_from(offset + size).expect("an initializer fits the object");
                    bytes[start..end].fill(0);
                    // C99 §6.7.8p19: replacement also discards old addresses.
                    discard(
                        &mut relocations,
                        offset,
                        offset + size,
                        self.pointer_bytes(),
                    );
                },
                | Leaf::Scalar {
                    offset,
                    ty,
                    expression,
                    bit_field,
                    reverse: true,
                    ..
                } => self.static_reversed_scalar(
                    &mut bytes,
                    &mut relocations,
                    (offset, bit_field),
                    ty,
                    expression,
                )?,
                | Leaf::Scalar {
                    offset,
                    ty,
                    expression,
                    bit_field,
                    ..
                } => self.static_scalar(
                    &mut bytes,
                    &mut relocations,
                    (offset, bit_field),
                    ty,
                    expression,
                )?,
                | Leaf::String {
                    offset,
                    size,
                    literal,
                    ..
                } => {
                    let (string, _) = self.literal_bytes(literal)?;
                    let (start, size) = (index(offset, literal)?, index(size, literal)?);
                    let count = string.len().min(size);
                    bytes[start..start + size].fill(0);
                    discard(
                        &mut relocations,
                        offset,
                        offset + size as u64,
                        self.pointer_bytes(),
                    );
                    bytes[start..start + count].copy_from_slice(&string[..count]);
                },
                | Leaf::Copy {
                    offset,
                    ty,
                    expression,
                    ..
                } => self.static_copy(&mut bytes, &mut relocations, offset, ty, expression)?,
                | Leaf::Replicate {
                    offset,
                    size,
                    stride,
                    count,
                    ..
                } => replicate(
                    &mut bytes,
                    &mut relocations,
                    (offset, size),
                    (stride, count),
                    self.pointer_bytes(),
                    tables,
                )
                .ok_or_else(|| {
                    LoweringError::unsupported(
                        Construct::StaticInitializer,
                        initializer.source_vectors,
                    )
                })?,
            }
        }
        bytes.truncate(length);
        let pointer = self.pointer_bytes();
        relocations.retain(|relocation| relocation.offset + relocation.size(pointer) <= size);
        // Designators and range replacements visit offsets out of order.
        // Native storage emission consumes the final addresses in order.
        relocations.sort_unstable_by_key(|relocation| relocation.offset);
        Ok((bytes, relocations))
    }

    /// Writes the structure or union a compound literal of its type gives a
    /// static object: the bytes and addresses of the literal's own
    /// initializer, as if it were written in braces. A C23 named constant
    /// gives the bytes its initializer stores in the subobject it
    /// designates, and a cast to a union type the member its operand
    /// initializes. Semantic analysis accepts no other expression here.
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.6p10, p. 96;
    /// PDF p. 108. C23 (N3220): §6.6 paragraphs 7 and 9, p. 95; PDF p. 108.
    fn static_copy(
        &mut self,
        bytes: &mut [u8],
        relocations: &mut ArenaVec<'_, Relocation>,
        offset: u64,
        ty: TypeId,
        mut expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let unsupported =
            || LoweringError::unsupported(Construct::StaticInitializer, expression.source_vectors);
        if let Some(place) = self.sema.named_constant(expression) {
            return self.static_named_copy(bytes, relocations, offset, ty, place, expression);
        }
        if let Some(cast) = self.union_cast(expression) {
            return self.static_union_cast(bytes, relocations, offset, ty, cast);
        }
        let literal = loop {
            match expression.kind {
                | ExpressionType::Parenthesized { expression: inner } => expression = inner,
                | ExpressionType::CompoundLiteral { initializer, .. } => break initializer,
                | _ => return Err(unsupported()),
            }
        };
        let size = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, expression.source_vectors))?
            .size;
        let literal_ty = self
            .sema
            .expression_info(expression)
            .ok_or_else(unsupported)?
            .ty;
        let (literal_bytes, literal_relocations) =
            self.static_bytes(literal_ty, size, literal, None)?;
        let start = index(offset, expression)?;
        bytes[start..start + literal_bytes.len()].copy_from_slice(&literal_bytes);
        discard(relocations, offset, offset + size, self.pointer_bytes());
        for relocation in literal_relocations {
            insert(
                relocations,
                Relocation {
                    offset: relocation.offset + offset,
                    ..relocation
                },
            );
        }
        Ok(())
    }

    /// Writes the union of type `ty` at `offset` that the cast to it, `cast`,
    /// gives a static object: zero bytes but for the member the operand
    /// initializes, through nested casts to unions, which all start at the
    /// union's address, as if the member were initialized in braces.
    /// GNU extension: GCC manual, "Cast to a Union Type"; C99 §6.7.8
    /// paragraphs 10 and 17, pp. 126-127; PDF pp. 138-139; §6.7.2.1
    /// paragraph 14, p. 103; PDF p. 115.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Cast-to-Union.html>
    fn static_union_cast(
        &mut self,
        bytes: &mut [u8],
        relocations: &mut ArenaVec<'_, Relocation>,
        offset: u64,
        ty: TypeId,
        mut cast: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let source = cast.source_vectors;
        let size = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, source))?
            .size;
        let start = index(offset, cast)?;
        bytes[start..start + index(size, cast)?].fill(0);
        discard(relocations, offset, offset + size, self.pointer_bytes());
        loop {
            let ExpressionType::Cast {
                operand_expression, ..
            } = cast.kind
            else {
                return Err(LoweringError::missing(
                    "a union cast has no operand",
                    source,
                ));
            };
            let info = self
                .sema
                .expression_info(cast)
                .ok_or_else(|| LoweringError::missing("a union cast has no member", source))?;
            let member = info
                .operation_type
                .ok_or_else(|| LoweringError::missing("a union cast has no member", source))?;
            match self.union_cast(operand_expression) {
                | Some(inner) => cast = inner,
                | None =>
                // A bit-field member takes the operand whole, as Clang
                // stores it; GCC matches no narrower bit-field.
                    return if repr(&self.sema.types, member).map_err(|kind| at(kind, source))?
                        == Repr::Aggregate
                        || self.whole_compound_literal(operand_expression).is_some()
                    {
                        self.static_copy(bytes, relocations, offset, member, operand_expression)
                    } else if super::storage_order::reverse_member(
                        &self.sema.types,
                        info.ty,
                        member,
                    ) {
                        // The order is that of the union that holds the
                        // member, the innermost cast's.
                        self.static_reversed_scalar(
                            bytes,
                            relocations,
                            (offset, None),
                            member,
                            operand_expression,
                        )
                    } else {
                        self.static_scalar(
                            bytes,
                            relocations,
                            (offset, None),
                            member,
                            operand_expression,
                        )
                    },
            }
        }
    }

    /// The cast to a union type that `expression` is, inside parentheses
    /// and `__extension__`: semantic analysis gives a cast an operation type
    /// only for a cast to a union, the member's.
    fn union_cast(&self, mut expression: &'tu Expression<'tu>) -> Option<&'tu Expression<'tu>> {
        loop {
            expression = match expression.kind {
                | ExpressionType::Parenthesized { expression } => expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression,
                } => operand_expression,
                | ExpressionType::Cast { .. } =>
                    return self
                        .sema
                        .expression_info(expression)?
                        .operation_type
                        .map(|_| expression),
                | _ => return None,
            };
        }
    }

    /// Writes the bytes a C23 named constant's initializer stores in the
    /// subobject of type `ty` it designates, `place`, at `offset`.
    /// C23 (N3220): §6.6 paragraphs 7 and 13-15, pp. 95-96; PDF
    /// pp. 108-109.
    fn static_named_copy(
        &mut self,
        bytes: &mut [u8],
        relocations: &mut ArenaVec<'_, Relocation>,
        offset: u64,
        ty: TypeId,
        place: crate::translation_phases::semantic_analysis::ConstantPlace<'tu>,
        expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let unsupported =
            || LoweringError::unsupported(Construct::StaticInitializer, expression.source_vectors);
        let object = self
            .sema
            .initializers
            .plan(place.initializer)
            .ok_or_else(unsupported)?
            .ty;
        let whole = types::layout(&self.sema.types, object)
            .map_err(|kind| at(kind, expression.source_vectors))?
            .size;
        let size = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, expression.source_vectors))?
            .size;
        let (object_bytes, object_relocations) =
            self.static_bytes(object, whole, place.initializer, None)?;
        let (from, start) = (index(place.offset, expression)?, index(offset, expression)?);
        let length = index(size, expression)?;
        let source = object_bytes
            .get(from..from + length)
            .ok_or_else(unsupported)?;
        bytes[start..start + length].copy_from_slice(source);
        discard(relocations, offset, offset + size, self.pointer_bytes());
        for relocation in object_relocations {
            if relocation.offset >= place.offset && relocation.offset < place.offset + size {
                insert(
                    relocations,
                    Relocation {
                        offset: relocation.offset - place.offset + offset,
                        ..relocation
                    },
                );
            }
        }
        Ok(())
    }

    /// The initializer and type of `expression` when it is a parenthesized
    /// compound literal.
    fn whole_compound_literal(
        &self,
        mut expression: &'tu Expression<'tu>,
    ) -> Option<(&'tu Initializer<'tu>, TypeId)> {
        loop {
            match expression.kind {
                | ExpressionType::Parenthesized { expression: inner } => expression = inner,
                | ExpressionType::CompoundLiteral { initializer, .. } =>
                    return Some((initializer, self.sema.expression_info(expression)?.ty)),
                | _ => return None,
            }
        }
    }

    /// Merges into a static bit-field the value a scalar compound literal
    /// of its type gives it: the literal's own initializer, converted to
    /// its type, lowered as a static object and read back. Semantic analysis
    /// accepts the literal only when it is of the field's declared type.
    /// GNU extension: GCC manual, "Compound Literals"; C99 §6.7.2.1
    /// paragraph 9, p. 102; PDF p. 114 (bit-field values); §6.6p10, p. 96;
    /// PDF p. 108.
    fn static_bit_field_literal(
        &mut self,
        bytes: &mut [u8],
        start: usize,
        field: BitFieldBits,
        literal: &'tu Initializer<'tu>,
        literal_ty: TypeId,
    ) -> Result<(), LoweringError> {
        let source = literal.source_vectors;
        let unsupported = || LoweringError::unsupported(Construct::StaticInitializer, source);
        let size = types::layout(&self.sema.types, literal_ty)
            .map_err(|kind| at(kind, source))?
            .size;
        let (literal_bytes, literal_relocations) =
            self.static_bytes(literal_ty, size, literal, None)?;
        if !literal_relocations.is_empty() || literal_bytes.len() > 16 {
            return Err(unsupported());
        }
        let mut value = [0; 16];
        value[..literal_bytes.len()].copy_from_slice(&literal_bytes);
        merge_bit_field(bytes, start, field, i128::from_le_bytes(value)).ok_or_else(unsupported)
    }

    /// Writes one scalar leaf of a record in GCC's reverse storage order:
    /// the bytes [`Self::static_scalar`] gives it, last to first, each part
    /// of a complex scalar on its own. A bit-field's bytes are mirrored
    /// around the write, which merges the field at the mirrored bit offset
    /// (`storage_order.rs`). GCC reverses all sixteen bytes of an x87 `long
    /// double`, and emits no address in reverse order.
    /// GNU extension: GCC manual, "Common Type Attributes",
    /// `scalar_storage_order`.
    /// <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
    fn static_reversed_scalar(
        &mut self,
        bytes: &mut [u8],
        relocations: &mut ArenaVec<'_, Relocation>,
        (offset, bit_field): (u64, Option<BitFieldBits>),
        ty: TypeId,
        expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let source = expression.source_vectors;
        let unsupported = || LoweringError::unsupported(Construct::ReverseStorageOrder, source);
        let size = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, source))?
            .size;
        let span = bit_field.map_or(size, |field| {
            u64::from((field.bit_offset + field.width).div_ceil(8))
        });
        let (start, length) = (index(offset, expression)?, index(span, expression)?);
        let mut storage = [0_u8; 32];
        let native = storage.get_mut(..length).ok_or_else(unsupported)?;
        let target = bytes
            .get_mut(start..start + length)
            .ok_or_else(unsupported)?;
        for (to, from) in native.iter_mut().zip(target.iter().rev()) {
            *to = *from;
        }
        let mirrored = bit_field.map(|field| BitFieldBits {
            bit_offset: u32::try_from(span).unwrap_or(u32::MAX) * 8
                - field.bit_offset
                - field.width,
            width:      field.width,
            reverse:    false,
        });
        let mut addresses = ArenaVec::new_in(self.tables);
        self.static_scalar(native, &mut addresses, (0, mirrored), ty, expression)?;
        if !addresses.is_empty() {
            return Err(unsupported());
        }
        discard(relocations, offset, offset + span, self.pointer_bytes());
        let complex = bit_field.is_none()
            && matches!(
                repr(&self.sema.types, ty).map_err(|kind| at(kind, source))?,
                Repr::Complex { .. }
            );
        let part = if complex { length / 2 } else { length };
        for (to, from) in target
            .chunks_exact_mut(part.max(1))
            .zip(native.chunks_exact(part.max(1)))
        {
            for (to, from) in to.iter_mut().zip(from.iter().rev()) {
                *to = *from;
            }
        }
        Ok(())
    }

    /// Writes one scalar leaf: an integer or floating constant converted to
    /// the leaf's type, or an address constant as a relocation. A bit-field
    /// leaf merges the low bits of its value into the bytes it occupies.
    /// Later writes discard overlapping relocations (§6.7.8 paragraph 19,
    /// p. 127; PDF p. 139).
    /// C99: §6.7.8 paragraph 4, p. 125; PDF p. 137; §6.6 paragraphs 7-9,
    /// pp. 95-96; PDF pp. 107-108; §6.3.1.4, pp. 43-44; PDF pp. 55-56.
    fn static_scalar(
        &mut self,
        bytes: &mut [u8],
        relocations: &mut ArenaVec<'_, Relocation>,
        (offset, bit_field): (u64, Option<BitFieldBits>),
        ty: TypeId,
        expression: &'tu Expression<'tu>,
    ) -> Result<(), LoweringError> {
        let source = expression.source_vectors;
        let unsupported = || LoweringError::unsupported(Construct::StaticInitializer, source);
        let representation = repr(&self.sema.types, ty).map_err(|kind| at(kind, source))?;
        let info = self
            .sema
            .expression_info(expression)
            .ok_or_else(|| LoweringError::missing("an initializer has no record", source))?;
        let size = types::layout(&self.sema.types, ty)
            .map_err(|kind| at(kind, source))?
            .size;
        let written = bit_field.map_or(size, |field| {
            u64::from((field.bit_offset + field.width).div_ceil(8))
        });
        let (start, size) = (index(offset, expression)?, index(size, expression)?);
        // C99 §6.7.8p19: a later write replaces overlapping addresses,
        // including a scalar member that overwrites only part of a pointer.
        discard(relocations, offset, offset + written, self.pointer_bytes());
        // A literal with a folded value, a Clang-read one or an element GCC
        // converts from another type, stores that value instead.
        if let Some(field) = bit_field
            && info.integer.is_none()
            && info.floating().is_none()
            && let Some((literal, literal_ty)) = self.whole_compound_literal(expression)
        {
            return self.static_bit_field_literal(bytes, start, field, literal, literal_ty);
        }
        let integer = info.integer.filter(|_| {
            matches!(representation, Repr::Pointer | Repr::Bool)
                || !matches!(
                    self.sema.types.kind(info.ty),
                    TypeKind::Pointer(_) | TypeKind::Array(..)
                )
        });

        // A wide bit-precise object stores its limbs, its padding bits
        // extended from its width.
        if let Some((width, signed)) = super::wide_bit_int::wide_bit_int(&self.sema.types, ty) {
            let mut limbs = ArenaVec::with_capacity_in(size / 8, self.tables);
            limbs.resize(size / 8, 0_u64);
            // A floating constant truncates toward zero (§6.3.1.4p1).
            let parts = if let Some(folded) = info.binary128() {
                super::wide_bit_int::binary128_parts(folded.real.to_bits())
            } else {
                info.floating()
                    .and_then(|folded| folded.real.x87_parts())
                    .and_then(super::wide_bit_int::x87_parts)
            };
            match (integer, parts) {
                | (Some(value), _) => self.sema.integer_limbs(value, &mut limbs),
                | (None, Some(parts)) =>
                    super::wide_bit_int::truncated_limbs(parts, width, signed, &mut limbs)
                        .ok_or_else(unsupported)?,
                | (None, None) => return Err(unsupported()),
            }
            super::wide_bit_int::extend_limbs(&mut limbs, width, signed);
            if let Some(field) = bit_field {
                for bit in 0..field.width as usize {
                    let at = field.bit_offset as usize + bit;
                    let byte = bytes.get_mut(start + at / 8).ok_or_else(unsupported)?;
                    let mask = 1_u8 << (at % 8);
                    if limbs[bit / 64] >> (bit % 64) & 1 == 1 {
                        *byte |= mask;
                    } else {
                        *byte &= !mask;
                    }
                }
                return Ok(());
            }
            for (target, limb) in bytes[start..start + size]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip(&limbs)
            {
                target.copy_from_slice(&limb.to_le_bytes());
            }
            return Ok(());
        }
        // A GNU complex integer constant: the exact integer parts the
        // floating carrier holds, or an integer's value and zero.
        if let Repr::Complex { component } = representation
            && !component.is_float()
        {
            // The parts wrap to their width, as an integer conversion does
            // (C99 §6.3.1.3p2).
            let integer_part = |value: &crate::float_parsing::LongDouble| {
                floats::to_integer(value, 128, true).map(|bits| bits & component.mask())
            };
            let [real, imag] = match (info.floating(), integer) {
                // A decimal value truncates, saturated as GCC folds it
                // (C23 §6.3.1.4 paragraph 1, p. 47; PDF p. 60).
                | _ if let Some(value) = info.decimal() => {
                    let TypeKind::Scalar(scalar) =
                        self.sema.types.kind(self.sema.types.non_atomic(ty))
                    else {
                        return Err(unsupported());
                    };
                    let part = types::scalar_repr(&self.sema.types, scalar.real_type())
                        .map_err(|_| unsupported())?;
                    let (width, signed) = integer_destination(part);
                    let bits = value.saturated_integer(signed, width).0;
                    [Some(bits & component.mask()), Some(0)]
                },
                | (Some(value), _) => [integer_part(&value.real), integer_part(&value.imag)],
                | (None, Some(value)) => [Some(value.value.cast_unsigned()), Some(0)],
                | (None, None) => [None, None],
            };
            let stride = size / 2;
            for (index, bits) in [real.ok_or_else(unsupported)?, imag.ok_or_else(unsupported)?]
                .into_iter()
                .enumerate()
            {
                let target = bytes
                    .get_mut(start + index * stride..start + (index + 1) * stride)
                    .ok_or_else(unsupported)?;
                for (byte, bits) in target.iter_mut().zip(floats::bytes(bits, stride)) {
                    *byte = bits;
                }
            }
            return Ok(());
        }
        if let Repr::Complex { component } = representation {
            // A part of another format converts as by assignment
            // (§6.7.8p11), which quiets a signaling NaN.
            let stored = |part| {
                self.sema
                    .stored_float_bits(self.context, info.expression, info.ty, part, component)
            };
            let binary128 = |part| {
                SemanticTranslationUnit::stored_binary128_bits(
                    self.context,
                    info.expression,
                    part,
                    component,
                )
            };
            let real = match (info.floating(), integer) {
                // A decimal value converts to the real part with one
                // rounding (C23 §6.3.1.7, p. 48; PDF p. 61).
                | _ if let Some(value) = info.decimal() =>
                    crate::translation_phases::semantic_analysis::decimal_float_bits(
                        value, component,
                    ),
                | _ if let Some(value) = info.binary128() => binary128(value.real),
                | (Some(value), _) => stored(value.real),
                | (_, Some(value)) => self.sema.stored_integer_float_bits(
                    self.context,
                    info.expression,
                    value,
                    component,
                ),
                | _ => None,
            }
            .ok_or_else(unsupported)?;
            let imag = if let Some(value) = info.binary128() {
                binary128(value.imag)
            } else {
                info.floating().map_or(Some(0), |value| stored(value.imag))
            }
            .ok_or_else(unsupported)?;
            for (index, bits) in [real, imag].into_iter().enumerate() {
                let stride = size / 2;
                let target = bytes
                    .get_mut(start + index * stride..start + (index + 1) * stride)
                    .ok_or_else(unsupported)?;
                for (byte, bits) in target.iter_mut().zip(floats::bytes(bits, stride)) {
                    *byte = bits;
                }
            }
            return Ok(());
        }
        // C23 §6.3.1.4-§6.3.1.5: a decimal object holds the constant's
        // value converted to its format, and a decimal constant converts to
        // a binary floating object with one rounding.
        if let Repr::Decimal { .. } = representation {
            let TypeKind::Decimal(format) = self.sema.types.kind(self.sema.types.non_atomic(ty))
            else {
                return Err(unsupported());
            };
            let value = crate::translation_phases::semantic_analysis::decimal_constant(
                info,
                format,
                self.sema.types.nodes,
            )
            .ok_or_else(unsupported)?;
            let target = bytes.get_mut(start..start + size).ok_or_else(unsupported)?;
            for (byte, bits) in target.iter_mut().zip(floats::bytes(value.bits, size)) {
                *byte = bits;
            }
            return Ok(());
        }
        if let Repr::Float { ty: float } = representation {
            // A value of another format converts as by assignment
            // (§6.7.8p11), which quiets a signaling NaN.
            let context = self.context;
            let bits = match (info.floating(), integer) {
                | _ if let Some(value) = info.decimal() =>
                    crate::translation_phases::semantic_analysis::decimal_float_bits(value, float),
                | _ if let Some(folded) = info.binary128() =>
                    SemanticTranslationUnit::stored_binary128_bits(
                        context,
                        info.expression,
                        folded.real,
                        float,
                    ),
                | (Some(folded), _) => self.sema.stored_float_bits(
                    context,
                    info.expression,
                    info.ty,
                    folded.real,
                    float,
                ),
                | (None, Some(value)) =>
                    self.sema
                        .stored_integer_float_bits(context, info.expression, value, float),
                | (None, None) => None,
            }
            .ok_or_else(unsupported)?;
            let target = bytes.get_mut(start..start + size).ok_or_else(unsupported)?;
            for (byte, bits) in target.iter_mut().zip(floats::bytes(bits, size)) {
                *byte = bits;
            }
            return Ok(());
        }
        // GNU: a hardbool leaf stores the pattern for its value's truth,
        // which is computed as for `_Bool`.
        let hardbool = self.sema.types.hardbool(ty);
        let boolean = representation == Repr::Bool || hardbool.is_some();
        let value = if let Some(value) = integer {
            // A wide value's low bits are the low bits of `value`, but
            // whether it is zero takes all of them.
            Some(if boolean {
                i128::from(!value.is_zero())
            } else {
                value.value
            })
        } else if let Some(folded) = info.decimal()
            && matches!(representation, Repr::Int { .. } | Repr::Bool)
        {
            if boolean {
                Some(i128::from(!folded.is_zero()))
            } else {
                // GCC saturates a value out of the integer's range.
                let (width, signed) = integer_destination(representation);
                Some(folded.saturated_integer(signed, width).0.cast_signed())
            }
        } else if let Some(folded) = info.binary128()
            && matches!(representation, Repr::Int { .. } | Repr::Bool)
        {
            if boolean {
                Some(i128::from(!folded.real.is_zero() || !folded.imag.is_zero()))
            } else {
                let (width, signed) = integer_destination(representation);
                let bits = floats::binary128_to_integer(folded.real, width, signed);
                Some(bits.ok_or_else(unsupported)?.cast_signed())
            }
        } else if let Some(folded) = info.floating()
            && matches!(representation, Repr::Int { .. } | Repr::Bool)
        {
            // A floating constant truncates toward zero (§6.3.1.4p1); `_Bool`
            // compares with zero (§6.3.1.2p1).
            if boolean {
                Some(i128::from(!folded.real.is_zero() || !folded.imag.is_zero()))
            } else {
                let (width, signed) = integer_destination(representation);
                let bits = floats::to_integer(&folded.real, width, signed);
                Some(bits.ok_or_else(unsupported)?.cast_signed())
            }
        } else if boolean
            && (info.constant == ConstantClass::Address
                || matches!(
                    self.sema.types.kind(info.ty),
                    TypeKind::Pointer(_) | TypeKind::Array(..) | TypeKind::Function { .. }
                ))
        {
            // An address semantic analysis found known not to be null
            // converts to true, with no relocation (C99 §6.3.1.2p1).
            Some(1)
        } else {
            None
        };
        let value = match (value, hardbool) {
            | (Some(value), Some(patterns)) => Some(patterns.pattern(value != 0)),
            | (value, _) => value,
        };
        if let Some(value) = value {
            let value = match representation {
                | Repr::Bool => i128::from(value != 0),
                // A narrow bit-precise object stores its padding bits
                // extended from its width, as GCC and Clang do.
                | Repr::Int { .. } | Repr::Pointer => {
                    let bits = match representation.narrow() {
                        | Some((_, _, width)) => width,
                        | None => u32::try_from(size * 8).map_err(|_| unsupported())?,
                    };
                    Integer::int(value)
                        .cast(bits, representation.signed())
                        .value
                },
                | _ => return Err(unsupported()),
            };
            if let Some(field) = bit_field {
                return merge_bit_field(bytes, start, field, value).ok_or_else(unsupported);
            }
            bytes[start..start + size].copy_from_slice(&value.to_le_bytes()[..size]);
            return Ok(());
        }
        if info.constant == ConstantClass::LabelDifference
            && let Repr::Int { ty: width, .. } = representation
            && bit_field.is_none()
        {
            let target = self.label_difference(expression, width)?;
            bytes[start..start + size].fill(0);
            insert(
                relocations,
                Relocation {
                    offset,
                    target,
                    addend: 0,
                },
            );
            return Ok(());
        }
        // Semantic analysis keeps an address converted to an integer as wide
        // as a pointer an address constant (§6.6p10), so its relocation
        // fills that integer.
        let address = representation == Repr::Pointer
            || (matches!(representation, Repr::Int { .. })
                && info.constant == ConstantClass::Address);
        if !address || bit_field.is_some() {
            return Err(unsupported());
        }
        let (target, addend) = self.address_constant(expression)?;
        // Symbolic bytes replace any older scalar representation too;
        // that representation must not reappear if a later write drops the
        // relocation.
        bytes[start..start + size].fill(0);
        insert(
            relocations,
            Relocation {
                offset,
                target,
                addend,
            },
        );
        Ok(())
    }

    /// The relocation of a constant label difference `&&label - &&base`,
    /// truncated to `width`, from the labels semantic analysis retained.
    /// GNU extension: GCC "Labels as Values".
    fn label_difference(
        &mut self,
        expression: &'tu Expression<'tu>,
        width: Type,
    ) -> Result<RelocationTarget, LoweringError> {
        let source = expression.source_vectors;
        if !matches!(width, Type::I32 | Type::I64) {
            return Err(LoweringError::missing(
                "a label difference has a width semantic analysis refuses",
                source,
            ));
        }
        let (label, base) = self
            .sema
            .control
            .label_difference(expression)
            .ok_or_else(|| {
                LoweringError::missing("a label difference has no retained labels", source)
            })?;
        let (func, label) = self.label_target(label, source)?;
        let (_, base) = self.label_target(base, source)?;
        Ok(RelocationTarget::LabelDifference {
            func,
            label,
            base,
            width,
        })
    }

    /// The IR function and label of an address-taken C label: the label's
    /// position among its function's address-taken labels, which that
    /// function's body numbers its IR labels by. The function is the one
    /// that holds the definition's body.
    /// GNU extension: GCC "Labels as Values".
    fn label_target(
        &mut self,
        label: LabelId,
        source: SourceVectors,
    ) -> Result<(FuncId, BlockLabel), LoweringError> {
        let facts = self.sema.control.labels[label.0];
        let record =
            self.sema.functions.get(facts.function.0).ok_or_else(|| {
                LoweringError::missing("a label's function has no record", source)
            })?;
        // The function that holds the body, where the label is: an inline
        // definition's private copy has it, and the external function the
        // binding names has none (C99 §6.7.4p6, pp. 112-113; PDF
        // pp. 124-125). A body lowered only as copies for its calls
        // (`argument_pack.rs`) has no one function to name.
        let func = match self.bodies.get(&facts.function) {
            | Some(&func) => func,
            | None => {
                let binding = record.binding.ok_or_else(|| {
                    LoweringError::missing("a label's function has no binding", source)
                })?;
                self.function(binding).map_err(|kind| at(kind, source))?
            },
        };
        let index = facts.address.ok_or_else(|| {
            LoweringError::missing("an addressed label has no address index", source)
        })?;
        Ok((func, BlockLabel::new(index as usize)))
    }

    /// The symbol and byte offset an address constant designates: a static
    /// object, function, string literal or, as a GNU extension, label,
    /// optionally selected by a constant conditional or with a constant
    /// subscript, member offset (through `.` or `->`) or integer added.
    /// C99: §6.6 paragraph 9, p. 96; PDF p. 108.
    /// C99: §6.5.3.2 paragraph 4, p. 79; PDF p. 91.
    /// C99: §6.5.15 paragraph 4, p. 90; PDF p. 102.
    fn address_constant(
        &mut self,
        mut expression: &'tu Expression<'tu>,
    ) -> Result<(RelocationTarget, i64), LoweringError> {
        let unsupported =
            || LoweringError::unsupported(Construct::StaticInitializer, expression.source_vectors);
        let mut addend = 0_i64;
        // Whether `expression` designates an object (after `&`) rather than
        // computing a pointer value.
        let mut place = false;
        loop {
            let info = self
                .sema
                .expression_info(expression)
                .ok_or_else(unsupported)?;
            if let Some(selected) = info.selected_expression {
                expression = selected;
                continue;
            }
            match expression.kind {
                // Semantic analysis gives a thread-local literal's address
                // no constant (C11 §6.6p9).
                | ExpressionType::CompoundLiteral {
                    type_name,
                    initializer,
                } if super::expressions::literal_global(type_name, false) != Some(true) => {
                    let global =
                        self.static_compound_literal(expression, initializer, info.ty, false)?;
                    return Ok((RelocationTarget::Symbol(Symbol::Global(global)), addend));
                },
                // GNU extension: GCC "Labels as Values" tables, as in Lua's
                // threaded `luaV_execute`.
                | ExpressionType::LabelAddress(_) if !place => {
                    let source = expression.source_vectors;
                    let label = self.sema.control.label_address(expression).ok_or_else(|| {
                        LoweringError::missing("a label address has no resolved label", source)
                    })?;
                    let (func, label) = self.label_target(label, source)?;
                    return Ok((RelocationTarget::Label { func, label }, addend));
                },
                | ExpressionType::Unary {
                    operator: UnaryOperator::Indirection,
                    operand_expression,
                } if place
                    || matches!(self.sema.types.kind(info.ty), TypeKind::Function { .. }) =>
                {
                    // Function indirection designates the same function; an
                    // object indirection in value context would require a load.
                    expression = operand_expression;
                    place = false;
                },
                | ExpressionType::Parenthesized { expression: inner }
                | ExpressionType::Unary {
                    operator: UnaryOperator::Extension,
                    operand_expression: inner,
                } => expression = inner,
                | ExpressionType::Cast {
                    operand_expression, ..
                } if !place => expression = operand_expression,
                | ExpressionType::Unary {
                    operator: UnaryOperator::AddressOf,
                    operand_expression,
                } if !place => {
                    place = true;
                    expression = operand_expression;
                },
                | ExpressionType::Identifier(_) => {
                    // Use the same retained value selection as runtime
                    // identifier lowering. A fortify call's private body is
                    // distinct from its external function address, including
                    // static relocations (C99 §6.3.2.1p4, p. 46; PDF p. 58).
                    let binding = self
                        .sema
                        .function_extensions
                        .value(expression)
                        .or(info.binding)
                        .ok_or_else(unsupported)?;
                    let data = self.sema.bindings[binding];
                    let source = expression.source_vectors;
                    let kind = self.sema.types.kind(data.ty);
                    let symbol = if matches!(kind, TypeKind::Function { .. }) {
                        Symbol::Function(
                            self.addressed_function(binding)
                                .map_err(|kind| at(kind, source))?,
                        )
                    } else if data.duration
                        == crate::translation_phases::semantic_analysis::Duration::Static
                        && (place || matches!(kind, TypeKind::Array(..)))
                    {
                        Symbol::Global(self.object(binding).map_err(|kind| at(kind, source))?)
                    } else {
                        return Err(unsupported());
                    };
                    return Ok((RelocationTarget::Symbol(symbol), addend));
                },
                | ExpressionType::StringLiteral(_) =>
                    return Ok((
                        RelocationTarget::Symbol(Symbol::Global(self.string(expression)?)),
                        addend,
                    )),
                | ExpressionType::DirectMember {
                    base_expression, ..
                } if place || matches!(self.sema.types.kind(info.ty), TypeKind::Array(..)) => {
                    let field = self.sema.selected_field(expression).ok_or_else(|| {
                        LoweringError::missing(
                            "member facts are not retained",
                            expression.source_vectors,
                        )
                    })?;
                    if field.width.is_some() {
                        return Err(unsupported());
                    }
                    addend = addend
                        .checked_add(i64::try_from(field.offset).map_err(|_| unsupported())?)
                        .ok_or_else(unsupported)?;
                    expression = base_expression;
                    place = true;
                },
                // `&p->m`, or an array member `p->a` as a value: the member's
                // offset from the address the pointer `p` holds, as
                // `&(*p).m`.
                | ExpressionType::IndirectMember {
                    base_expression, ..
                } if place || matches!(self.sema.types.kind(info.ty), TypeKind::Array(..)) => {
                    let field = self.sema.selected_field(expression).ok_or_else(|| {
                        LoweringError::missing(
                            "member facts are not retained",
                            expression.source_vectors,
                        )
                    })?;
                    if field.width.is_some() {
                        return Err(unsupported());
                    }
                    addend = addend
                        .checked_add(i64::try_from(field.offset).map_err(|_| unsupported())?)
                        .ok_or_else(unsupported)?;
                    expression = base_expression;
                    place = false;
                },
                | ExpressionType::Binary {
                    operator:
                        operator @ (BinaryOperator::Subscript
                        | BinaryOperator::Addition
                        | BinaryOperator::Subtraction),
                    left_expression,
                    right_expression,
                } if if operator == BinaryOperator::Subscript {
                    // `a[i]` of array type, as a value, decays to its first
                    // element's address, so it too designates `a[i]` in
                    // place: `static char *p = rows[1];` (C99 §6.3.2.1p3).
                    place || matches!(self.sema.types.kind(info.ty), TypeKind::Array(..))
                } else {
                    !place
                } =>
                {
                    let left = self
                        .sema
                        .expression_info(left_expression)
                        .ok_or_else(unsupported)?;
                    let right = self
                        .sema
                        .expression_info(right_expression)
                        .ok_or_else(unsupported)?;
                    let (base, index, pointer) = if right.integer.is_some()
                        && types::target_type(&self.sema.types, left.ty).is_some()
                    {
                        (left_expression, right.integer, left.ty)
                    } else if operator != BinaryOperator::Subtraction
                        && left.integer.is_some()
                        && types::target_type(&self.sema.types, right.ty).is_some()
                    {
                        (right_expression, left.integer, right.ty)
                    } else {
                        return Err(unsupported());
                    };
                    let index = index.and_then(Integer::to_i128).ok_or_else(unsupported)?;
                    let element =
                        types::target_type(&self.sema.types, pointer).ok_or_else(unsupported)?;
                    let size = types::arithmetic_size(&self.sema.types, element)
                        .ok_or_else(unsupported)?;
                    let scaled = index
                        .checked_mul(i128::from(size))
                        .and_then(|scaled| i64::try_from(scaled).ok())
                        .ok_or_else(unsupported)?;
                    addend = if operator == BinaryOperator::Subtraction {
                        addend.checked_sub(scaled)
                    } else {
                        addend.checked_add(scaled)
                    }
                    .ok_or_else(unsupported)?;
                    // A subscripted array is designated in place; a pointer
                    // operand is evaluated as a value.
                    place = matches!(self.sema.types.kind(pointer), TypeKind::Array(..));
                    expression = base;
                },
                | _ => return Err(unsupported()),
            }
        }
    }
}

/// Stores the low `field.width` bits of `value` at bit `field.bit_offset` of
/// the little-endian bytes from `start`, keeping the other bits. `None` if the
/// field lies outside `bytes`.
fn merge_bit_field(bytes: &mut [u8], start: usize, field: BitFieldBits, value: i128) -> Option<()> {
    if field.width == 0 || field.width > 128 || field.bit_offset >= 8 {
        return None;
    }
    let span = usize::try_from((field.bit_offset + field.width).div_ceil(8)).ok()?;
    let target = bytes.get_mut(start..start + span)?;
    // GNU packed fields can touch seventeen bytes even though their value
    // fits in 128 bits. Merge in value coordinates, retaining neighbor bits.
    // C99: §6.7.8p19, p. 127; PDF p. 139.
    // <https://gcc.gnu.org/onlinedocs/gcc/Common-Attributes.html> (packed).
    for bit in 0..field.width {
        let position = usize::try_from(field.bit_offset + bit).ok()?;
        let mask = 1_u8 << (position % 8);
        let byte = &mut target[position / 8];
        if (value as u128) & (1_u128 << bit) == 0 {
            *byte &= !mask;
        } else {
            *byte |= mask;
        }
    }
    Some(())
}

/// Copies the first element of a GNU range, its `size` bytes at `offset`
/// and the relocations inside them, into each of the `count` later elements
/// `stride` bytes apart, whose relocations there it replaces in the order
/// element-by-element stores would leave. Adjacent copies double the
/// copied bytes each time. `None` if a copy is outside `bytes`.
/// C99: §6.7.8 paragraph 19, p. 127; PDF p. 139.
/// GNU extension: GCC manual, "Designated Initializers" (ranges).
fn replicate(
    bytes: &mut [u8],
    relocations: &mut ArenaVec<'_, Relocation>,
    (offset, size): (u64, u64),
    (stride, count): (u64, u64),
    pointer: u64,
    scratch: &Bump,
) -> Option<()> {
    let start = usize::try_from(offset).ok()?;
    let length = usize::try_from(size).ok()?;
    let step = usize::try_from(stride).ok()?;
    let elements = usize::try_from(count).ok()?;
    let end = start
        .checked_add(step.checked_mul(elements)?)?
        .checked_add(length)?;
    if end > bytes.len() || length == 0 || length > step {
        return None;
    }
    if length == step {
        let mut done = length;
        while start + done < end {
            let doubled = done.min(end - start - done);
            bytes.copy_within(start..start + doubled, start + done);
            done += doubled;
        }
    } else {
        for copy in 1..=elements {
            bytes.copy_within(start..start + length, start + copy * step);
        }
    }
    let mut inside = ArenaVec::new_in(scratch);
    inside.extend(
        relocations[overlapping(relocations, offset, offset + size, pointer)]
            .iter()
            .copied()
            .filter(|relocation| {
                relocation.offset >= offset
                    && relocation.offset + relocation.size(pointer) <= offset + size
            }),
    );
    // Only relocations under the copies can change. Of the copies ending
    // after a relocation's start, the first overlaps it if it starts before
    // the relocation ends.
    let copies = overlapping(relocations, offset + stride, end as u64, pointer);
    let mut kept = ArenaVec::new_in(scratch);
    kept.extend(
        relocations[copies.clone()]
            .iter()
            .copied()
            .filter(|relocation| {
                let after = relocation.offset.saturating_sub(offset + size) / stride + 1;
                after > count
                    || offset + after * stride >= relocation.offset + relocation.size(pointer)
            }),
    );
    // A kept relocation lies between copies, so merging keeps the order.
    let mut kept = kept.into_iter().peekable();
    let mut merged = ArenaVec::with_capacity_in(kept.len() + inside.len() * elements, scratch);
    for copy in 1..=count {
        for &relocation in &inside {
            let relocation = Relocation {
                offset: relocation.offset + copy * stride,
                ..relocation
            };
            while let Some(earlier) = kept.next_if(|kept| kept.offset < relocation.offset) {
                merged.push(earlier);
            }
            merged.push(relocation);
        }
    }
    merged.extend(kept);
    drop(relocations.splice(copies, merged));
    Some(())
}

/// The positions of the relocations that overlap bytes `start..end`. Each
/// write first discards the relocations it overlaps and [`insert`] keeps the
/// list sorted by offset, so relocations never overlap and their ends are
/// sorted too: one search finds the run, without scanning the whole list.
fn overlapping(
    relocations: &[Relocation],
    start: u64,
    end: u64,
    pointer: u64,
) -> std::ops::Range<usize> {
    let first = relocations
        .partition_point(|relocation| relocation.offset + relocation.size(pointer) <= start);
    first..first + relocations[first..].partition_point(|relocation| relocation.offset < end)
}

/// Discards the relocations a write of bytes `start..end` replaces (C99
/// §6.7.8 paragraph 19, p. 127; PDF p. 139).
fn discard(relocations: &mut ArenaVec<'_, Relocation>, start: u64, end: u64, pointer: u64) {
    drop(relocations.drain(overlapping(relocations, start, end, pointer)));
}

/// Adds a relocation whose bytes no other relocation overlaps, in offset
/// order.
fn insert(relocations: &mut ArenaVec<'_, Relocation>, relocation: Relocation) {
    let at = relocations.partition_point(|earlier| earlier.offset < relocation.offset);
    relocations.insert(at, relocation);
}

/// A byte position in an object being initialized, which a static object
/// small enough to define always has.
fn index(position: u64, expression: &Expression<'_>) -> Result<usize, LoweringError> {
    usize::try_from(position).map_err(|_| {
        LoweringError::unsupported(Construct::StaticInitializer, expression.source_vectors)
    })
}

/// The expression inside any parentheses.
pub(super) fn peel<'tu>(mut expression: &'tu Expression<'tu>) -> &'tu Expression<'tu> {
    while let ExpressionType::Parenthesized { expression: inner } = expression.kind {
        expression = inner;
    }
    expression
}

pub(super) fn at(kind: LoweringErrorKind, source: SourceVectors) -> LoweringError {
    LoweringError {
        kind,
        source: Some(source),
    }
}

/// A named parameter `layout` of a variadic function under Clang's rules:
/// one AVX would pass whole in a YMM register goes on the stack instead,
/// aligned to its size. Clang still classifies such a vector, or a record
/// wrapping one, as SSE and SSEUP and passes it as the LLVM vector type
/// (`<8 x i32>`), but LLVM assigns YMM registers only outside variadic
/// functions (`CC_X86_64_C`'s `CCIfNotVarArg`) and places the vector in a
/// stack slot aligned to the vector type's size, 32 bytes, even where a
/// typedef or the record lowers the C alignment. GCC's named ones in YMM are
/// refused ([`Unit::check_foreign_vectors`]). Measured with the pinned Clang
/// 23.1.5 (`-mavx -S`).
fn variadic_stack_argument(layout: AggregateLayout<'_>) -> AggregateLayout<'_> {
    if !layout.flags.contains(AggregateFlags::WIDE) {
        return layout;
    }
    let mut flags = layout.flags - AggregateFlags::WIDE;
    if !flags.contains(AggregateFlags::VECTOR) {
        flags |= AggregateFlags::MEMORY;
    }
    let slot = Align::from_bytes(layout.size).unwrap_or(layout.align);
    AggregateLayout {
        flags,
        scalars: &[],
        align: if slot.bytes() > layout.align.bytes() {
            slot
        } else {
            layout.align
        },
        ..layout
    }
}

/// Whether vectors of 32 bytes travel whole in YMM registers, as arguments,
/// as a result, and inside a record result, and whether those of 64 bytes
/// travel whole in ZMM registers wherever 32-byte ones travel whole, as both
/// compilers pass them under AVX512F. System V AMD64 psABI §3.2.3,
/// "Classification", rule 1, `__m256` and `__m512`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct VectorAvx {
    pub(super) arguments:     bool,
    pub(super) result:        bool,
    pub(super) record_result: bool,
    pub(super) zmm:           Zmm,
    /// Not zero for a function whose whole vector result spreads over
    /// several of its registers, of this many bytes each (16 or 32), in a
    /// unit where other code has wider ones: its signature names them
    /// ([`Unit::function_vectors`]).
    pub(super) piece:         u16,
}

/// Where vectors of 64 bytes travel ([`VectorAvx`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Zmm {
    /// As they did before AVX-512: in memory as arguments, and as a result
    /// as AVX has it.
    Memory,
    /// Whole in a ZMM register, as AVX512F has it.
    Whole,
}

impl VectorAvx {
    /// Whether vectors of 64 bytes travel whole in ZMM registers.
    /// Every vector of a function whose AVX and AVX512F are these, as its
    /// own definition passes them.
    pub(super) const fn of(avx: bool, avx512: bool) -> Self {
        Self {
            arguments:     avx,
            result:        avx,
            record_result: avx,
            zmm:           if avx512 { Zmm::Whole } else { Zmm::Memory },
            piece:         0,
        }
    }

    /// These vectors with a whole result named as registers of `piece`
    /// bytes each ([`Self::piece`]).
    pub(super) const fn with_piece(self, piece: u16) -> Self {
        Self { piece, ..self }
    }

    pub(super) const fn in_zmm(self) -> bool {
        matches!(self.zmm, Zmm::Whole)
    }

    /// The widest vector register these arguments travel in, in bytes.
    pub(super) const fn native(self) -> u64 {
        if self.in_zmm() {
            super::wide_vectors::ZMM_BYTES
        } else {
            super::wide_vectors::YMM_BYTES
        }
    }
}

impl<'a, 'tu, 'ir> Unit<'a, 'tu, 'ir> {
    pub(super) fn new(
        context: &'a Context<'tu>,
        sema: &'a SemanticTranslationUnit<'tu>,
        target: Target,
        arena: &'ir Bump,
        tables: &'a Bump,
    ) -> Result<Self, LoweringError> {
        let address_taken = address_taken::find(sema, tables)?;
        let addressed_functions = address_taken::addressed_functions(sema, tables);
        let mut addressed_labels = ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables);
        addressed_labels.extend(
            sema.control
                .labels
                .iter()
                .filter(|facts| facts.evaluated)
                .map(|facts| facts.function),
        );
        let mut module = Module::new(arena);
        module.set_target(target.triple(), types::data_layout(target));
        for (index, binding) in sema.bindings.iter().enumerate() {
            if binding.needs_entity_policy() && sema.entity(index).is_none() {
                return Err(LoweringError::missing(
                    "entity policy is not retained",
                    binding.name.source_vectors,
                ));
            }
        }
        for function in sema.functions {
            if let Some(binding) = function.binding
                && sema.function_policy(binding).is_none()
            {
                return Err(LoweringError::missing(
                    "function policy is not retained",
                    function.syntax.source_vectors,
                ));
            }
        }
        let defined_objects = ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables);
        let mut pack_functions = ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables);
        for function in sema.functions {
            // Only the definition calls reach: a later definition replaces
            // a GNU `extern inline` body (GCC manual, "Inline").
            if function.va_arg_pack
                && let Some(entity) = function.binding.and_then(|binding| sema.entity(binding))
                && entity.function == function.binding
            {
                _ = pack_functions.insert(entity.identity, function);
            }
        }
        Ok(Self {
            retain_local_statics: true,
            late_constant_queries: false,
            source_lines: target.is_wasm(),
            debug_files: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            debug_columns: true,
            debug_physical: false,
            debug_variables: false,
            debug_types: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            slot_guards: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            debug_typedefs: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            debug_typedef_names: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            debug_typedef_nodes: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            debug_described_globals: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            stack_locals: false,
            signaling_compares: false,
            reachable: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            #[cfg(test)]
            parameter_alias_visits: 0,
            context,
            sema,
            module,
            call_diagnostics: ArenaVec::new_in(arena),
            abi_warnings: ArenaVec::new_in(arena),
            abi_arena: arena,
            gcc_psabi_warned: 0,
            tables,
            target,
            defined_objects,
            tentative_objects: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            address_taken,
            addressed_functions,
            statics: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            strings: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            compound_literals: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            static_initializers: ArenaVec::new_in(tables),
            next_string_suffix: 1,
            reserved_names: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            generated_globals: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            conflicting_names: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            next_name_suffix: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            private_bodies: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            plain_inline: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            bodies: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            addressed_labels,
            explicit_visibility: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            pack_functions,
            pack_copies: ArenaVec::new_in(tables),
            pack_copy_index: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            pack_addresses: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            nested: super::nested::NestedFunctions::new(tables, sema),
            inlined_calls: ArenaVec::new_in(tables),
            sanitizer: super::sanitizer::UnitSanitizer::new(
                context.configuration.code_options().hardening.undefined,
                tables,
            ),
            clones: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            clone_bodies: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            current_clone: None,
            widest_code: core::cell::Cell::new(None),
            version_bodies: ArenaMap::with_hasher_in(rustc_hash::FxBuildHasher, tables),
            indirect_definitions: ArenaSet::with_hasher_in(rustc_hash::FxBuildHasher, tables),
        })
    }
}

/// The string-literal table key's form: narrow, `L`, `u8`, `u` or `U`.
fn string_form(literal: StringTokenType) -> (LiteralId, u8) {
    match literal {
        | StringTokenType::String(id) => (id, 0),
        | StringTokenType::WideString(id) => (id, 1),
        | StringTokenType::EncodedString(id, LiteralEncoding::Utf8) => (id, 2),
        | StringTokenType::EncodedString(id, LiteralEncoding::Utf16) => (id, 3),
        | StringTokenType::EncodedString(id, LiteralEncoding::Utf32) => (id, 4),
    }
}

/// The width and signedness of an integer leaf, which a floating constant
/// converts to directly, so an `unsigned __int128` takes values from 2^127
/// up (C99 §6.3.1.4 paragraph 1, p. 43; PDF p. 55).
fn integer_destination(representation: Repr) -> (u32, bool) {
    let width = match representation.narrow() {
        | Some((_, _, width)) => width,
        | None => representation.value_type().map_or(128, Type::bits),
    };
    (width, representation.signed())
}

/// The widest vector register, in bytes, of a function whose AVX and
/// AVX512F are these: ZMM, YMM or XMM.
pub(super) const fn vector_width(avx: bool, avx512: bool) -> u64 {
    if avx512 {
        64
    } else if avx {
        32
    } else {
        16
    }
}

/// `layout`, a result's, named as the registers of `piece` bytes it comes
/// back in where it travels whole over several of them
/// ([`VectorAvx::piece`]).
fn pinned(layout: AggregateLayout<'_>, piece: u16) -> AggregateLayout<'_> {
    let flag = match piece {
        | 16 => AggregateFlags::XMM_PIECES,
        | 32 => AggregateFlags::YMM_PIECES,
        | _ => return layout,
    };
    if layout.flags.contains(AggregateFlags::WIDE) && layout.size > u64::from(piece) {
        AggregateLayout {
            flags: layout.flags | flag,
            ..layout
        }
    } else {
        layout
    }
}
