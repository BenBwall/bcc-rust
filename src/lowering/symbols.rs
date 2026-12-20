//! Entity attributes as IR symbol facts. Semantic analysis validated and
//! merged every attribute; this file only maps the retained records onto
//! the IR: weak and COMDAT linkage, section, retention, visibility, DLL
//! storage, code alignment and inline control of each declared symbol,
//! aliases of definitions, and the constructor and destructor lists. No
//! attribute token is read here.
//! GNU extension: GCC manual, "Common Function Attributes" and "Common
//! Variable Attributes" (alias, constructor, destructor, section, used,
//! visibility, weak, aligned).
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Function-Attributes.html>
//! C99: §6.2.2p2, p. 30; PDF p. 42 (one entity per linked identifier).

use super::{
    LoweringError,
    module_items::{
        Unit,
        at,
    },
};
use crate::{
    configuration::{
        CompilerIdentity,
        DefaultVisibility,
    },
    ir::{
        Align,
        DllStorage as IrDllStorage,
        EntryConvention,
        InitFunction,
        InitKind,
        InlineControl,
        Linkage as IrLinkage,
        Symbol,
        SymbolAttributes,
        Visibility as IrVisibility,
    },
    translation_phases::semantic_analysis::{
        BindingKind,
        DllStorage,
        InitFunctionKind,
        InlineOdr,
        Inlining,
        Linkage,
        MachineEntry,
        TypeId,
        TypeKind,
        Visibility,
    },
    util::bump::ArenaVec,
};

impl Unit<'_, '_, '_> {
    /// Whether, under `-fexceptions`, no call of the function `binding`
    /// unwinds as its declarations say: GNU `nothrow`, or `const` or `pure`
    /// under Clang's rules ([`crate::ir::Function::nothrow`]). Without the
    /// option nothing unwinds into a landing pad, and the flag is left off.
    pub(super) fn nothrow(&self, binding: usize) -> bool {
        let clang = self.context.configuration.compiler_identity() != CompilerIdentity::Gcc;
        self.context.configuration.exceptions()
            && self
                .sema
                .entity_attributes(binding)
                .is_some_and(|attributes| attributes.nothrow || (clang && attributes.pure))
    }

    /// The IR linkage of the entity `binding` declares: internal for C
    /// internal linkage, weak for a `weak` external entity, selectany for a
    /// Microsoft `selectany` object this unit defines and for an inline
    /// function whose units each keep a definition, linkonce for one that
    /// only units reaching it emit, else external.
    /// MSVC extension: Microsoft Learn, "selectany" and "inline"; Microsoft
    /// ABI extension under C99 §4p6, p. 7; PDF p. 19.
    /// C99: §6.2.2p3-5, pp. 30-31; PDF pp. 42-43.
    pub(super) fn ir_linkage(&self, binding: usize) -> IrLinkage {
        let attributes = self.sema.entity_attributes(binding);
        match self.sema.bindings[binding].linkage {
            | Linkage::Internal => IrLinkage::Internal,
            | Linkage::External if attributes.is_some_and(|attributes| attributes.weak) =>
                IrLinkage::Weak,
            // A `selectany` object this unit defines; another unit's
            // definition is an ordinary external reference here.
            | Linkage::External
                if attributes.is_some_and(|attributes| attributes.select_any)
                    && self.defines_object(binding) =>
                IrLinkage::SelectAny,
            // Semantic analysis records this only for an inline body the
            // unit emits once reached, so the symbol is always defined.
            | Linkage::External if self.sema.bindings[binding].kind == BindingKind::Function =>
                match attributes.and_then(|attributes| attributes.inline_odr) {
                    | Some(InlineOdr::Strong) => IrLinkage::SelectAny,
                    | Some(InlineOdr::Discardable) => IrLinkage::LinkOnce,
                    | None => IrLinkage::External,
                },
            | Linkage::External if self.common_symbol(binding) => IrLinkage::Common,
            | Linkage::External | Linkage::None => IrLinkage::External,
        }
    }

    /// Whether the object `binding` is a common symbol: an external one this
    /// unit defines only tentatively, under `-fcommon` or GNU `common`
    /// (GNU `nocommon` keeps it a definition), unless it is thread-local or
    /// imported, or an attribute places it in a section, as Clang's
    /// `isVarDeclStrongDefinition` decides. On the MSVC target an object
    /// whose alignment its declaration, its type or a member of its record
    /// type requires, or whose type needs more than 32-byte alignment, is
    /// no common symbol either, as there, since Microsoft's linker aligns a
    /// communal symbol by its size, to at most 32 bytes; a WebAssembly
    /// module has none.
    /// Extension: C99 §J.5.11, p. 514; PDF p. 526.
    fn common_symbol(&self, binding: usize) -> bool {
        let data = self.sema.bindings[binding];
        let attributes = self.sema.entity_attributes(binding);
        let requested = attributes
            .and_then(|attributes| attributes.common)
            .unwrap_or(self.context.code_assumptions.common_symbols);
        if !requested
            || self.target.is_wasm()
            || data.kind != BindingKind::Object
            || data.duration == crate::translation_phases::semantic_analysis::Duration::Thread
            || !self.defines_tentatively(binding)
        {
            return false;
        }
        let microsoft = self.target == crate::target::Target::WindowsMsvc;
        attributes.is_none_or(|attributes| {
            attributes.section.is_none()
                && attributes.dll != Some(DllStorage::Import)
                && !(microsoft && attributes.declared_alignment)
        }) && !(microsoft
            && (self.requires_alignment(data.ty, true)
                || self
                    .sema
                    .types
                    .storage_alignment(data.ty)
                    .is_some_and(|align| align > MSVC_COMMON_ALIGNMENT)))
    }

    /// Whether `ty`'s alignment is required rather than natural, as Clang's
    /// `ASTContext::isAlignmentRequired` and the MSVC common-symbol rule
    /// read it: a typedef or `_Alignas` on the type, or on the element type
    /// of an array, an `aligned` record, or, for `members`, a non-bit-field
    /// member of a record that requires its own.
    fn requires_alignment(&self, mut ty: TypeId, members: bool) -> bool {
        let types = &self.sema.types;
        loop {
            if ty.alignment != 0 {
                return true;
            }
            match types.kind(ty) {
                | TypeKind::Array(element, _) => ty = element,
                | _ => break,
            }
        }
        let Some(tag) = types.tag(ty) else {
            return false;
        };
        tag.alignment.get() != 0
            || members
                && tag.members.get().iter().any(|member| {
                    member.width.is_none()
                        && (member.explicit_alignment != 0
                            || self.requires_alignment(member.ty, false))
                })
    }

    /// A definition this unit emits is not imported: a later definition
    /// drops an earlier `dllimport` (`attributes/dll.rs`), which the
    /// declaration lowered first may still carry.
    pub(super) fn defines_symbol(&mut self, symbol: Symbol) {
        let mut attributes = self.module.symbol_attributes(symbol);
        if attributes.dll == IrDllStorage::Import {
            attributes.dll = IrDllStorage::Default;
            self.module.set_symbol_attributes(symbol, attributes);
        }
    }

    /// Windows DLL storage applies to what this unit emits: an export to a
    /// definition (a body, an initializer or an alias), an import to a
    /// declaration. Otherwise it has no effect, as in Clang, which also
    /// keeps an imported `selectany` definition but emits it as a local
    /// definition here. MSVC extension: Microsoft Learn, "dllexport,
    /// dllimport".
    pub(super) fn settle_dll_storage(&mut self) {
        let mut symbols = ArenaVec::new_in(self.tables);
        symbols.extend(self.module.functions().map(|(id, _)| Symbol::Function(id)));
        symbols.extend(self.module.globals().map(|(id, _)| Symbol::Global(id)));
        for symbol in symbols {
            let mut attributes = self.module.symbol_attributes(symbol);
            let defined = attributes.alias.is_some()
                || self.indirect_definitions.contains(&symbol)
                || match symbol {
                    | Symbol::Function(func) => self.module.function(func).body.is_some(),
                    | Symbol::Global(global) => self.module.global(global).init.is_some(),
                };
            let applies = match attributes.dll {
                | IrDllStorage::Default => true,
                | IrDllStorage::Export => defined,
                | IrDllStorage::Import => !defined,
            };
            if !applies {
                attributes.dll = IrDllStorage::Default;
                self.module.set_symbol_attributes(symbol, attributes);
            }
            // `-fvisibility=` gives a definition with linkage the
            // visibility its entity does not name; declarations keep the
            // default, as in GCC.
            let linkage = match symbol {
                | Symbol::Function(func) => self.module.function(func).linkage,
                | Symbol::Global(global) => self.module.global(global).linkage,
            };
            if defined
                && linkage != IrLinkage::Internal
                && attributes.visibility == IrVisibility::Default
                && !self.explicit_visibility.contains(&symbol)
            {
                let visibility = match self.context.configuration.default_visibility() {
                    | DefaultVisibility::Default => continue,
                    | DefaultVisibility::Hidden => IrVisibility::Hidden,
                    | DefaultVisibility::Protected => IrVisibility::Protected,
                };
                attributes.visibility = visibility;
                self.module.set_symbol_attributes(symbol, attributes);
            }
        }
    }

    /// Gives a newly declared symbol its entity's section, retention,
    /// visibility and, for a function, code alignment and its returns-twice
    /// and `nothrow` facts.
    pub(super) fn symbol_attributes(&mut self, binding: usize, symbol: Symbol) {
        if let Symbol::Function(func) = symbol {
            self.module.function_mut(func).returns_twice = self
                .sema
                .entity(binding)
                .expect(super::ENTITY_FACTS)
                .returns_twice;
            self.module.function_mut(func).nothrow = self.nothrow(binding);
        }
        let Some(&attributes) = self.sema.entity_attributes(binding) else {
            return;
        };
        if attributes.visibility.is_some() {
            _ = self.explicit_visibility.insert(symbol);
        }
        let visibility = match attributes.visibility {
            | None | Some(Visibility::Default) => IrVisibility::Default,
            | Some(Visibility::Hidden) => IrVisibility::Hidden,
            | Some(Visibility::Protected) => IrVisibility::Protected,
        };
        self.module.set_symbol_attributes(
            symbol,
            SymbolAttributes {
                alias: None,
                ifunc: None,
                section: attributes.section,
                used: attributes.used,
                visibility,
                dll: match attributes.dll {
                    | None => IrDllStorage::Default,
                    | Some(DllStorage::Import) => IrDllStorage::Import,
                    | Some(DllStorage::Export) => IrDllStorage::Export,
                },
            },
        );
        if let Symbol::Function(func) = symbol {
            let function = self.module.function_mut(func);
            if attributes.code_alignment > 1 {
                function.align = Align::from_bytes(u64::from(attributes.code_alignment));
            }
            function.inlining = inline_control(attributes.inlining);
            function.no_stack_protector = attributes.no_stack_protector;
            function.stack_protect = attributes.stack_protect;
            function.no_split_stack = attributes.no_split_stack;
            function.no_instrument = attributes.no_instrument;
            function.no_sanitize = crate::ir::NoSanitize {
                address: attributes.no_sanitize_address,
                thread:  attributes.no_sanitize_thread,
            };
            function.entry = match attributes.machine_entry() {
                | MachineEntry::C => EntryConvention::C,
                | MachineEntry::Interrupt => EntryConvention::Interrupt,
                | MachineEntry::NoCallerSaved => EntryConvention::PreserveRegisters,
                | MachineEntry::Naked => EntryConvention::Naked,
            };
            function.target = attributes.target.map(crate::target::FunctionTarget::code);
            // Nothing can run a handler's or a naked function's body in
            // another function's frame.
            if matches!(
                function.entry,
                EntryConvention::Interrupt | EntryConvention::Naked
            ) {
                function.inlining = InlineControl::Never;
            }
        }
    }

    /// Declares every alias as another name for its target's symbol, and
    /// registers constructor and destructor definitions in definition order.
    /// An alias is emitted even when this translation unit never uses it.
    pub(super) fn declare_aliases_and_initializers(
        &mut self,
        errors: &mut ArenaVec<'_, LoweringError>,
    ) {
        for alias in self.sema.symbols.aliases {
            let symbol = |unit: &mut Self, binding: usize| {
                if unit.sema.bindings[binding].kind == BindingKind::Function {
                    // An alias of a function Clang's `target` multiversions
                    // names its symbol, the default version's.
                    if let Some(versions) = unit.target_versions(binding)
                        && let Some(default) = versions.default_version()
                    {
                        return unit
                            .version_function(binding, versions, default)
                            .map(Symbol::Function);
                    }
                    unit.function(binding).map(Symbol::Function)
                } else {
                    unit.object(binding).map(Symbol::Global)
                }
            };
            let result = symbol(self, alias.binding)
                .and_then(|from| symbol(self, alias.target).map(|to| (from, to)));
            match result {
                | Ok((from, to)) => {
                    let mut attributes = self.module.symbol_attributes(from);
                    // GCC's alias of a function `target_clones` made an
                    // indirect function is one more indirect function on
                    // its resolver, as the object's symbol says.
                    let resolver = match to {
                        | Symbol::Function(func) if self.clones_of(func).is_some() =>
                            self.module.symbol_attributes(to).ifunc,
                        | _ => None,
                    };
                    if alias.ifunc {
                        attributes.ifunc = Some(to);
                    } else if let Some(resolver) = resolver {
                        attributes.ifunc = Some(resolver);
                    } else {
                        attributes.alias = Some(to);
                    }
                    self.module.set_symbol_attributes(from, attributes);
                },
                | Err(kind) => errors.push(at(kind, alias.source)),
            }
        }
        for init in self.sema.symbols.init_functions {
            let source = self.sema.bindings[init.binding].name.source_vectors;
            // GCC runs the default version of a constructor `target_clones`
            // gives versions.
            match self
                .function(init.binding)
                .map(|func| self.default_version(init.binding, func).unwrap_or(func))
            {
                | Ok(func) => self.module.add_init_function(InitFunction {
                    kind: match init.kind {
                        | InitFunctionKind::Constructor => InitKind::Constructor,
                        | InitFunctionKind::Destructor => InitKind::Destructor,
                    },
                    priority: init.priority,
                    func,
                }),
                | Err(kind) => errors.push(at(kind, source)),
            }
        }
    }
}

/// The largest alignment Microsoft's linker gives a communal symbol, in
/// bytes; on the MSVC target an object whose type needs more is no common
/// symbol, as Clang's `isVarDeclStrongDefinition` decides.
const MSVC_COMMON_ALIGNMENT: u64 = 32;

/// The IR's inline control for a function's GNU `noinline`, `noipa` or
/// `always_inline`, ordinary or nested alike.
/// GNU extension: GCC manual, "Common Function Attributes", `noinline`,
/// `noipa`, `always_inline`.
pub(super) fn inline_control(inlining: Inlining) -> InlineControl {
    match inlining {
        | Inlining::Default => InlineControl::Default,
        | Inlining::Never => InlineControl::Never,
        | Inlining::Always => InlineControl::Always,
    }
}
