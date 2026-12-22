//! GNU `target_clones`: a function's versions and the resolver that chooses
//! among them when the program loads, which semantic analysis read
//! (`semantic_analysis/attributes/target_clones.rs`). The function's own
//! symbol becomes a GNU indirect function on the resolver, which every back
//! end and the interpreter already carry (`SymbolAttributes::ifunc`): calls
//! and addresses reach it, and the resolver calls the runtime's
//! `__cpu_indicator_init` and returns the version of the first feature the
//! processor has in the compiler's order (`target::clone_priority`), else
//! the default, as `__builtin_cpu_supports` would test them. The body is
//! lowered once for each version, with that version's features. A unit
//! that only declares the function makes the resolver too, over the
//! versions another unit defines, as both compilers do.
//!
//! The symbols are each compiler's, measured from GCC 14.2 and Clang 23:
//! - Clang names a version `f.avx2.0`, with the feature as written and its
//!   position in the list, external unless `f` is static; the resolver
//!   `f.resolver` is a COMDAT `weak_odr` definition, `f` a `weak_odr` indirect
//!   function, and `f.ifunc` a `weak_odr` alias of it. bcc's IR gives
//!   `weak_odr` to definitions only, so `f` and `f.ifunc` are `weak` indirect
//!   functions on the resolver, the same symbols in the object.
//! - GCC names a version `f.avx2` or `f.sse4_2`, the feature's `.` and `-` made
//!   `_`, and `f.default`, local to the unit that defines them (a unit that
//!   only declares `f` refers to them); the resolver is `f.resolver`, a weak
//!   COMDAT definition, and `f` a global indirect function. A call of `f` in
//!   one of its versions calls that version.
//!
//! Each version gets the hooks of `-finstrument-functions` and the
//! protection of `-fstack-protector`; the resolver, which bcc writes rather
//! than lowers, gets neither, and `-fsplit-stack` exempts it as it exempts
//! every resolver (`ir/split_stack.rs`). A version is reached only through
//! the resolver, so no inliner copies it into a caller without its
//! features.
//! GNU extension: GCC manual, "Common Function Attributes", `target_clones`.
//! Clang extension: Clang Attributes Reference, "`target_clones`".

use super::{
    Construct,
    LoweringErrorKind,
    errors::RuntimeCaller,
    module_items::Unit,
};
use crate::{
    configuration::CompilerIdentity,
    diagnostics::format_in,
    ir::{
        Align,
        FuncId,
        FunctionBuilder,
        GlobalDecl,
        InstFlags,
        IntCC,
        Linkage as IrLinkage,
        MemFlags,
        Opcode,
        Signature,
        Symbol,
        Type,
        Visibility as IrVisibility,
    },
    target::FunctionTarget,
    translation_phases::{
        SourceVectors,
        semantic_analysis::{
            BodyEmission,
            CloneVersion,
            Linkage,
            TypeKind,
        },
    },
    util::bump::ArenaVec,
};

/// A version's body as lowering makes it: the features its code may use,
/// none for the default's command-line features, and the entity it is a
/// version of, by identity.
#[derive(Debug, Clone, Copy)]
pub(super) struct CloneBody<'tu> {
    pub(super) target:   Option<&'tu FunctionTarget>,
    pub(super) identity: crate::util::string_cache::StringCacheId,
}

impl<'a, 'tu> Unit<'a, 'tu, '_> {
    /// The versions of function `binding`, if `target_clones` makes some.
    pub(super) fn clone_versions(&self, binding: usize) -> Option<&'tu [CloneVersion<'tu>]> {
        self.sema
            .entity_attributes(binding)
            .and_then(|attributes| attributes.clones)
    }

    /// Makes `func`, just declared for `binding`, the indirect function of
    /// its versions, declaring them and defining their resolver.
    pub(super) fn multiversion(
        &mut self,
        binding: usize,
        func: FuncId,
        versions: &'tu [CloneVersion<'tu>],
    ) -> Result<(), LoweringErrorKind> {
        let internal = self.sema.bindings[binding].linkage == Linkage::Internal;
        // Semantic analysis warned of an external inline definition, whose
        // versions GCC never emits, and of a vector of 32 bytes or more,
        // which travels in the registers each version's features give it:
        // the function stays one, whose default body runs.
        if !internal
            && self.sema.function_policy(binding).is_some_and(|policy| {
                matches!(
                    policy.body,
                    BodyEmission::InlineOnly | BodyEmission::PrivateInline
                )
            })
        {
            return Ok(());
        }
        if let TypeKind::Function {
            result, parameters, ..
        } = self.sema.types.kind(self.sema.bindings[binding].ty)
        {
            for ty in parameters.iter().copied().chain([result]) {
                if super::wide_vectors::widest_vector(&self.sema.types, ty)? >= 32 {
                    return Ok(());
                }
            }
        }
        let gcc = self.context.configuration.compiler_identity() == CompilerIdentity::Gcc;
        let defined = self
            .sema
            .entity(binding)
            .is_some_and(|entity| entity.function.is_some());
        let name = self.module.function(func).name;
        let signature = self.module.function(func).signature;
        let identity = self.binding_identity(binding);
        let mut clones = ArenaVec::with_capacity_in(versions.len(), self.tables);
        for version in versions {
            let clone_name = if gcc {
                let feature = std::fmt::from_fn(|f| {
                    version.name.chars().try_for_each(|c| {
                        std::fmt::Write::write_char(f, if matches!(c, '.' | '-') { '_' } else { c })
                    })
                });
                format_in!(self.tables, "{name}.{feature}")
            } else {
                format_in!(self.tables, "{name}.{}.{}", version.name, version.index)
            };
            if self.module.symbol(clone_name).is_some() {
                return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
            }
            let linkage = if internal || (gcc && defined) {
                IrLinkage::Internal
            } else {
                IrLinkage::External
            };
            let clone = self.module.declare_function(clone_name, signature, linkage);
            self.symbol_attributes(binding, Symbol::Function(clone));
            // A local version has the default visibility, which GCC gives
            // every one of its symbols, and GCC leaves the default version
            // in `.text` where the others keep the function's section.
            let mut attributes = self.module.symbol_attributes(Symbol::Function(clone));
            if linkage == IrLinkage::Internal {
                attributes.visibility = IrVisibility::Default;
            }
            if gcc && version.test.is_none() {
                attributes.section = None;
            }
            self.module
                .set_symbol_attributes(Symbol::Function(clone), attributes);
            let target = version.target.or_else(|| {
                self.sema
                    .entity_attributes(binding)
                    .and_then(|attributes| attributes.target)
            });
            self.module.function_mut(clone).target = target.map(FunctionTarget::code);
            _ = self
                .clone_bodies
                .insert(clone, CloneBody { target, identity });
            clones.push(clone);
        }
        let resolver_name = format_in!(self.tables, "{name}.resolver");
        if self.module.symbol(resolver_name).is_some() {
            return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
        }
        let (resolver_linkage, linkage) = if internal {
            (IrLinkage::Internal, IrLinkage::Internal)
        } else if gcc {
            (IrLinkage::SelectAny, IrLinkage::External)
        } else {
            // Clang's `weak_odr`, which only a definition takes in bcc's IR:
            // the symbols are weak in the object all the same.
            (IrLinkage::SelectAny, IrLinkage::Weak)
        };
        let resolver_signature = self.module.intern(Signature {
            params:           &[],
            aggregates:       &[],
            noundef:          &[],
            result:           Some(Type::Ptr),
            variadic:         false,
            variadic_fixed:   None,
            extensions:       &[],
            result_extension: None,
            result_noundef:   false,
            variadic_noundef: false,
            chain:            false,
        });
        let resolver =
            self.module
                .declare_function(resolver_name, resolver_signature, resolver_linkage);
        self.module.function_mut(resolver).nothrow = true;
        exempt_resolver(
            &mut self.module,
            resolver,
            self.context.configuration.code_options().hardening,
        );
        self.module.function_mut(func).linkage = linkage;
        let mut attributes = self.module.symbol_attributes(Symbol::Function(func));
        attributes.ifunc = Some(Symbol::Function(resolver));
        // GCC gives the indirect function and the resolver the default
        // visibility whatever the function's own or `-fvisibility=` says;
        // Clang's are definitions `-fvisibility=` reaches.
        if gcc {
            attributes.visibility = IrVisibility::Default;
            for symbol in [Symbol::Function(func), Symbol::Function(resolver)] {
                _ = self.explicit_visibility.insert(symbol);
            }
        } else {
            _ = self.indirect_definitions.insert(Symbol::Function(func));
        }
        self.module
            .set_symbol_attributes(Symbol::Function(func), attributes);
        if !gcc {
            let alias_name = format_in!(self.tables, "{name}.ifunc");
            if self.module.symbol(alias_name).is_some() {
                return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
            }
            // Clang's alias of `f`, which in the object is another indirect
            // function on the same resolver.
            let alias = self.module.declare_function(alias_name, signature, linkage);
            self.module
                .set_symbol_attributes(Symbol::Function(alias), attributes);
            _ = self.indirect_definitions.insert(Symbol::Function(alias));
        }
        let source = self.sema.bindings[binding].name.source_vectors;
        self.define_resolver(resolver, versions, &clones, gcc, source)?;
        _ = self
            .clones
            .insert(func, self.tables.alloc_slice_copy(&clones));
        Ok(())
    }

    /// Writes the body of `resolver`: the runtime fills `__cpu_model`, and
    /// the first version whose feature the processor has, in the compiler's
    /// order, or else the default, is the result.
    fn define_resolver(
        &mut self,
        resolver: FuncId,
        versions: &[CloneVersion<'tu>],
        clones: &[FuncId],
        gcc: bool,
        source: SourceVectors,
    ) -> Result<(), LoweringErrorKind> {
        let caller = RuntimeCaller::Operation("the resolver of a `target_clones` function");
        let init_result = gcc.then_some(Type::I32);
        let init = self
            .runtime_function(
                "__cpu_indicator_init",
                Signature {
                    params:           &[],
                    aggregates:       &[],
                    noundef:          &[],
                    result:           init_result,
                    variadic:         false,
                    variadic_fixed:   None,
                    extensions:       &[],
                    result_extension: None,
                    result_noundef:   false,
                    variadic_noundef: false,
                    chain:            false,
                },
                caller,
                source,
            )
            .map_err(|error| error.kind)?;
        let align = Align::from_bytes(4).expect("a power of two");
        let mut words = [None; 2];
        for (slot, (name, size)) in [("__cpu_model", 16), ("__cpu_features2", 12)]
            .into_iter()
            .enumerate()
        {
            if versions.iter().any(|version| {
                version
                    .test
                    .is_some_and(|(bit, _)| (bit >= 32) == (slot == 1))
            }) {
                words[slot] = Some(
                    self.runtime_object(
                        name,
                        GlobalDecl {
                            linkage: IrLinkage::External,
                            size,
                            align,
                            constant: false,
                            thread_local: false,
                        },
                        caller,
                        source,
                    )
                    .map_err(|error| error.kind)?,
                );
            }
        }
        let mut order: ArenaVec<'_, (usize, (u8, usize))> = ArenaVec::new_in(self.tables);
        order.extend(
            versions
                .iter()
                .enumerate()
                .filter_map(|(index, version)| Some((index, version.test?))),
        );
        order.sort_by_key(|&(_, (_, priority))| priority);
        let default = versions
            .iter()
            .position(|version| version.test.is_none())
            .ok_or(LoweringErrorKind::MissingFact(
                "a `target_clones` list has no default version",
            ))?;
        let mut builder = FunctionBuilder::new(&mut self.module, resolver);
        let entry = builder.create_entry_block();
        builder.switch_to_block(entry);
        match init.retyped {
            | None => _ = builder.call(init.func, &[]),
            | Some(signature) => {
                let routine = builder.func_addr(init.func);
                _ = builder.call_indirect(signature, routine, &[]);
            },
        }
        for (index, (bit, _)) in order {
            let (global, offset) = if bit < 32 {
                (words[0], 12)
            } else {
                (words[1], 4 * (i128::from(bit / 32) - 1))
            };
            let global = global.ok_or(LoweringErrorKind::MissingFact(
                "a `target_clones` resolver reads an undeclared processor object",
            ))?;
            let base = builder.global_addr(global);
            let offset = builder.iconst(Type::I64, offset);
            let address = builder.ptr_add(InstFlags::empty(), base, offset);
            let word = builder.load(Type::I32, address, MemFlags::aligned(align));
            let mask = builder.iconst(Type::I32, i128::from(1_u32 << (bit % 32)));
            let masked = builder.binary(Opcode::And, InstFlags::empty(), word, mask);
            let zero = builder.iconst(Type::I32, 0);
            let present = builder.icmp(IntCC::Ne, masked, zero);
            let chosen = builder.create_block();
            let next = builder.create_block();
            builder.brif(present, (chosen, &[]), (next, &[]));
            builder.switch_to_block(chosen);
            let address = builder.func_addr(clones[index]);
            builder.ret(Some(address));
            builder.switch_to_block(next);
        }
        let address = builder.func_addr(clones[default]);
        builder.ret(Some(address));
        builder.finish();
        self.defines_symbol(Symbol::Function(resolver));
        Ok(())
    }

    /// The default version of `func`, which `binding` declares, if
    /// `target_clones` made it an indirect function.
    pub(super) fn default_version(&self, binding: usize, func: FuncId) -> Option<FuncId> {
        let clones = self.clones_of(func)?;
        let index = self
            .clone_versions(binding)?
            .iter()
            .position(|version| version.test.is_none())?;
        clones.get(index).copied()
    }

    /// The versions of the indirect function `func`, if `target_clones`
    /// made it one.
    pub(super) fn clones_of(&self, func: FuncId) -> Option<&'a [FuncId]> {
        self.clones.get(&func).copied()
    }

    /// The version GCC calls for a call of `binding` in the body being
    /// lowered, when that body is one of `binding`'s own versions: GCC calls
    /// the version itself, as Clang does not.
    pub(super) fn own_version(&self, binding: usize) -> Option<FuncId> {
        let (func, body) = self.current_clone?;
        (self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
            && body.identity == self.binding_identity(binding))
        .then_some(func)
    }

    /// The `target` features the code of function `binding` may use, in the
    /// body being lowered: a version's own, the attribute's otherwise.
    pub(super) fn code_target(&self, binding: usize) -> Option<&'tu FunctionTarget> {
        match self.current_clone {
            | Some((_, body)) if body.identity == self.binding_identity(binding) => body.target,
            | _ => self
                .sema
                .entity_attributes(binding)
                .and_then(|attributes| attributes.target),
        }
    }

    /// Notes that the body about to be lowered into `func` is a version's,
    /// or, with `None`, that no version's is.
    pub(super) fn enter_clone(&mut self, func: Option<FuncId>) {
        self.current_clone = func.and_then(|func| Some((func, *self.clone_bodies.get(&func)?)));
    }
}

/// Keeps the protections and instrumentation the command line asks for out
/// of a resolver bcc writes, as Clang keeps them out of its own
/// (`setMultiVersionResolverAttributes`): the loader runs it while it
/// applies relocations, before the thread pointer that holds the stack
/// protector's canary, or a sanitizer's runtime, is set up in a static
/// executable. Each is marked only under its option, which leaves the
/// module as it was without them.
pub(super) fn exempt_resolver(
    module: &mut crate::ir::Module<'_>,
    resolver: FuncId,
    hardening: crate::target::Hardening,
) {
    let function = module.function_mut(resolver);
    function.no_stack_protector = hardening.stack_protector != crate::target::StackProtector::Off;
    function.no_instrument = hardening.instrument_functions;
    function.no_sanitize = crate::ir::NoSanitize {
        address: hardening.sanitize_address,
        thread:  hardening.sanitize_thread,
    };
}
