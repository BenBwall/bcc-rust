//! Clang's `target` multiversioning: each version of a function, which
//! semantic analysis read (`semantic_analysis/attributes/target_versions.rs`),
//! is a function of its own, compiled with its version's features under
//! Clang's symbol, and the function an indirect function on a resolver that
//! returns the version for the processor the program runs on. The symbols
//! are Clang 23's: the default version is the function's own symbol `f`,
//! each other version `f.` followed by its processor as `arch_name` and its
//! features by priority, joined by `_` (`f.avx2`, `f.arch_skylake`,
//! `f.popcnt_sse4.2`), all external definitions unless the function is
//! `static`; the indirect function is `f.ifunc` and the resolver
//! `f.resolver`, `weak_odr` and the resolver in a COMDAT group (bcc's IR
//! gives `weak_odr` to definitions only, so `f.ifunc` is `weak`, the same
//! symbol in the object), both internal for a `static` function.
//!
//! As in Clang, every call and address of the function, in a version too,
//! reaches the indirect function, which a unit makes only when it refers to
//! the function, over the versions it declares, whether it defines them or
//! not: a unit that only declares them calls the versions another unit
//! defines. The resolver calls the runtime's `__cpu_indicator_init` and
//! tests the versions in Clang's priority, highest first, and those of equal
//! priority in the order of their first declarations
//! (`target::clang_version_priority`): a version's processor against
//! `__cpu_model` as `__builtin_cpu_is` does, and its features against
//! `__cpu_model` and `__cpu_features2` as `__builtin_cpu_supports` does,
//! else the default. A version is reached only through the resolver, so no
//! inliner copies it into a caller without its features. Each version gets
//! the hooks of `-finstrument-functions` and the stack protector as any
//! function does; the resolver, which bcc writes, gets neither, and
//! `-fsplit-stack` exempts it as it exempts every resolver.
//! Clang extension: Clang Attributes Reference, "target".

use super::{
    Construct,
    LoweringErrorKind,
    errors::RuntimeCaller,
    module_items::Unit,
    multiversion::CloneBody,
};
use crate::{
    configuration::DefaultVisibility,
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
    },
    target::FunctionTarget,
    translation_phases::semantic_analysis::{
        BindingKind,
        BodyEmission,
        Linkage,
        TargetVersion,
        TargetVersions,
        Visibility,
    },
    util::bump::ArenaVec,
};

impl<'a, 'tu> Unit<'a, 'tu, '_> {
    /// The versions of the function `binding` declares, if Clang's `target`
    /// multiversions it.
    pub(super) fn target_versions(&self, binding: usize) -> Option<&'tu TargetVersions<'tu>> {
        self.sema
            .entity_attributes(binding)
            .and_then(|attributes| attributes.versions)
    }

    /// Refuses a call or address of the multiversioned function `binding`,
    /// which lowering is emitting, when its versions return a vector in
    /// other registers than this unit reads (`returned_apart`): another
    /// unit's versions, Clang's among them, would return a value the call
    /// does not read. Only where the unit defines every version and its
    /// definitions cannot be interposed does the call reach bcc's own
    /// bodies, which return it the unit's way: in an executable, whose own
    /// definitions come first, or with hidden or protected visibility. In
    /// code for a shared library a default-visibility version another
    /// object defines (a preloaded library, an executable's export)
    /// replaces this unit's.
    pub(super) fn check_versions_returned_apart(
        &self,
        binding: usize,
    ) -> Result<(), LoweringErrorKind> {
        let Some(versions) = self.target_versions(binding) else {
            return Ok(());
        };
        if versions.returned_apart.is_none() {
            return Ok(());
        }
        let configuration = &self.context.configuration;
        let hidden = match self
            .sema
            .entity_attributes(binding)
            .and_then(|attributes| attributes.visibility)
        {
            | Some(Visibility::Hidden | Visibility::Protected) => true,
            | Some(Visibility::Default) => false,
            | None => configuration.default_visibility() != DefaultVisibility::Default,
        };
        let interposable = configuration
            .code_options()
            .interposable_definitions(configuration.target())
            && !hidden;
        if versions.versions.iter().all(|version| version.defined) && !interposable {
            return Ok(());
        }
        Err(LoweringErrorKind::Unsupported(
            Construct::VersionsReturnApart,
        ))
    }

    /// The function a reference to the multiversioned function `binding`
    /// reaches: its indirect function, or the default version where bcc
    /// makes no versions.
    pub(super) fn versioned_function(
        &mut self,
        binding: usize,
        versions: &'tu TargetVersions<'tu>,
    ) -> Result<FuncId, LoweringErrorKind> {
        let default = versions
            .default_version()
            .ok_or(LoweringErrorKind::MissingFact(
                "a reference to a multiversioned function without a default version",
            ))?;
        if !versions.dispatch {
            return self.version_function(binding, versions, default);
        }
        let base = self.symbol_name(binding);
        let name = format_in!(self.tables, "{base}.ifunc");
        if let Some(symbol) = self.module.symbol(name) {
            return match symbol {
                | Symbol::Function(func) if self.module.function(func).name == name => Ok(func),
                | _ => Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel)),
            };
        }
        let internal = self.sema.bindings[binding].linkage == Linkage::Internal;
        let mut functions = ArenaVec::with_capacity_in(versions.versions.len(), self.tables);
        for index in 0..versions.versions.len() {
            functions.push(self.version_function(binding, versions, index)?);
        }
        let signature = self.module.function(functions[default]).signature;
        let resolver_name = format_in!(self.tables, "{base}.resolver");
        if self.module.symbol(resolver_name).is_some() {
            return Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel));
        }
        let (resolver_linkage, linkage) = if internal {
            (IrLinkage::Internal, IrLinkage::Internal)
        } else {
            // Clang's `weak_odr`, which only a definition takes in bcc's IR:
            // the indirect function is weak in the object all the same.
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
        super::multiversion::exempt_resolver(
            &mut self.module,
            resolver,
            self.context.configuration.code_options().hardening,
        );
        let func = self.module.declare_function(name, signature, linkage);
        self.symbol_attributes(binding, Symbol::Function(func));
        self.module.function_mut(func).target = None;
        let mut attributes = self.module.symbol_attributes(Symbol::Function(func));
        attributes.ifunc = Some(Symbol::Function(resolver));
        self.module
            .set_symbol_attributes(Symbol::Function(func), attributes);
        _ = self.indirect_definitions.insert(Symbol::Function(func));
        let source = self.sema.bindings[binding].name.source_vectors;
        self.define_version_resolver(resolver, versions.versions, &functions, source)?;
        Ok(func)
    }

    /// The function of version `index` of the multiversioned function
    /// `binding` declares, declared under Clang's symbol on first use, with
    /// the version's features.
    pub(super) fn version_function(
        &mut self,
        binding: usize,
        versions: &'tu TargetVersions<'tu>,
        index: usize,
    ) -> Result<FuncId, LoweringErrorKind> {
        let version = versions.versions[index];
        let base = self.symbol_name(binding);
        let name = match version.suffix {
            | Some(_) if self.plain_version(binding, versions) == Some(index) => base,
            | Some(suffix) => format_in!(self.tables, "{base}.{suffix}"),
            | None => base,
        };
        if let Some(symbol) = self.module.symbol(name) {
            return match symbol {
                | Symbol::Function(func) if self.version_bodies.get(&func) == Some(&index) =>
                    Ok(func),
                | _ => Err(LoweringErrorKind::Unsupported(Construct::AssemblerLabel)),
            };
        }
        // The version's own declaration gives the signature, the latest
        // one, which its definition is if the unit has one.
        let declaration = versions
            .bindings
            .iter()
            .rev()
            .find(|&&(_, version)| version as usize == index)
            .map_or(binding, |&(declaration, _)| declaration);
        let signature = self.signature_for_binding(declaration)?;
        let linkage = if self.sema.bindings[binding].linkage == Linkage::Internal {
            IrLinkage::Internal
        } else {
            IrLinkage::External
        };
        let func = self.module.declare_function(name, signature, linkage);
        self.symbol_attributes(binding, Symbol::Function(func));
        self.module.function_mut(func).target = version.target.map(FunctionTarget::code);
        let identity = self.binding_identity(binding);
        _ = self.clone_bodies.insert(
            func,
            CloneBody {
                target: version.target,
                identity,
            },
        );
        _ = self.version_bodies.insert(func, index);
        Ok(func)
    }

    /// The version whose function has the function's own symbol: the
    /// default, unless an external version's body was read before the
    /// function was multiversioned and the unit makes nothing that renames
    /// it (no other version's body, no resolver), as Clang emits that body
    /// as the plain function when it reads it and renames it only then
    /// (`UpdateMultiVersionNames`).
    pub(super) fn plain_version(
        &self,
        binding: usize,
        versions: &'tu TargetVersions<'tu>,
    ) -> Option<usize> {
        let early = versions
            .versions
            .iter()
            .position(|version| version.plain_statics && version.defined);
        if let Some(early) = early
            && self.sema.bindings[binding].linkage != Linkage::Internal
            && !self.inline_versions(binding)
            && versions
                .versions
                .iter()
                .enumerate()
                .all(|(index, version)| index == early || !version.defined)
            && !(versions.dispatch && self.refers_to(binding))
        {
            return Some(early);
        }
        versions.default_version()
    }

    /// Whether the versions of the function `binding` declares are C99
    /// inline definitions.
    fn inline_versions(&self, binding: usize) -> bool {
        self.sema.bindings[binding].linkage == Linkage::External
            && self.sema.function_policy(binding).is_some_and(|policy| {
                matches!(
                    policy.body,
                    BodyEmission::InlineOnly | BodyEmission::PrivateInline
                )
            })
    }

    /// The function an alias of the multiversioned function `binding`
    /// declares names: the version with the function's own symbol, which
    /// the unit must define.
    pub(super) fn aliased_version(
        &mut self,
        binding: usize,
        versions: &'tu TargetVersions<'tu>,
    ) -> Result<FuncId, LoweringErrorKind> {
        match self.plain_version(binding, versions) {
            | Some(index) if versions.versions[index].defined =>
                self.version_function(binding, versions, index),
            | _ => Err(LoweringErrorKind::Unsupported(Construct::Attribute(
                crate::translation_phases::semantic_analysis::UnsupportedAttribute::Multiversioning,
            ))),
        }
    }

    /// The function the body of the definition `binding` is lowered into,
    /// when it defines a version of a multiversioned function: its
    /// version's, or none for a version bcc does not make.
    pub(super) fn version_body(
        &mut self,
        binding: usize,
    ) -> Option<Result<Option<FuncId>, LoweringErrorKind>> {
        let versions = self.target_versions(binding)?;
        let index = versions.version_of(binding)? as usize;
        if !versions.dispatch && versions.versions[index].suffix.is_some() {
            return Some(Ok(None));
        }
        // Clang emits the versions of a C99 inline definition, which have
        // no external definition, as `linkonce` definitions, only in a unit
        // that refers to the function: weak symbols in the object.
        let inline = self.sema.bindings[binding].linkage == Linkage::External
            && self.sema.function_policy(binding).is_some_and(|policy| {
                matches!(
                    policy.body,
                    BodyEmission::InlineOnly | BodyEmission::PrivateInline
                )
            });
        if inline && !self.refers_to(binding) {
            return Some(Ok(None));
        }
        let func = self.version_function(binding, versions, index);
        if inline && let Ok(func) = func {
            self.module.function_mut(func).linkage = IrLinkage::Weak;
        }
        Some(func.map(Some))
    }

    /// Whether code the unit emits refers to the function `binding`
    /// declares.
    fn refers_to(&self, binding: usize) -> bool {
        let identity = self.binding_identity(binding);
        self.sema.references.iter().any(|reference| {
            !reference.dead
                && !reference.unlowered
                && self.sema.bindings[reference.binding].kind == BindingKind::Function
                && self.sema.bindings[reference.binding].linkage != Linkage::None
                && self.binding_identity(reference.binding) == identity
        })
    }

    /// The name the static objects of function `owner`'s body are named
    /// after: Clang names them after the symbol of the function it emits
    /// the body as, so a version's after its version's symbol, unless Clang
    /// emitted the external body before the function was multiversioned.
    pub(super) fn static_owner_name(&self, owner: usize) -> &'a str {
        let name = self.symbol_name(owner);
        let Some(versions) = self.target_versions(owner) else {
            return name;
        };
        let Some(version) = versions
            .version_of(owner)
            .map(|index| versions.versions[index as usize])
        else {
            return name;
        };
        let deferred = self.sema.bindings[owner].linkage == Linkage::Internal
            || self.sema.function_policy(owner).is_some_and(|policy| {
                matches!(
                    policy.body,
                    BodyEmission::InlineOnly | BodyEmission::PrivateInline
                )
            });
        match version.suffix {
            | Some(suffix) if deferred || !version.plain_statics =>
                format_in!(self.tables, "{name}.{suffix}"),
            | _ => name,
        }
    }

    /// Writes the body of `resolver`: the runtime fills `__cpu_model`, and
    /// the first version, in Clang's order, whose processor and features
    /// the processor has, or else the default, is the result.
    fn define_version_resolver(
        &mut self,
        resolver: FuncId,
        versions: &[TargetVersion<'tu>],
        functions: &[FuncId],
        source: crate::translation_phases::SourceVectors,
    ) -> Result<(), LoweringErrorKind> {
        let caller = RuntimeCaller::Operation("the resolver of a multiversioned function");
        let init = self
            .runtime_function(
                "__cpu_indicator_init",
                Signature {
                    params:           &[],
                    aggregates:       &[],
                    noundef:          &[],
                    result:           None,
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
        let model_words = versions.iter().any(|version| {
            version.processor.is_some() || version.features.iter().any(|&bit| bit < 32)
        });
        let wide_words = versions
            .iter()
            .any(|version| version.features.iter().any(|&bit| bit >= 32));
        let mut objects = [None; 2];
        for (slot, (name, size, wanted)) in [
            ("__cpu_model", 16, model_words),
            ("__cpu_features2", 12, wide_words),
        ]
        .into_iter()
        .enumerate()
        {
            if wanted {
                objects[slot] = Some(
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
        // Clang's stable order: by priority, highest first, and in the
        // order of the versions' first declarations. A version that tests
        // nothing, the default or one that only tunes, is returned where it
        // stands, and nothing after it is tested.
        let mut order: ArenaVec<'_, usize> = ArenaVec::new_in(self.tables);
        order.extend(0..versions.len());
        order.sort_by_key(|&index| std::cmp::Reverse(versions[index].priority));
        let missing =
            LoweringErrorKind::MissingFact("a resolver reads an undeclared processor object");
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
        for index in order {
            let version = versions[index];
            if version.processor.is_none() && version.features.is_empty() {
                let address = builder.func_addr(functions[index]);
                builder.ret(Some(address));
                break;
            }
            let mut tests = ArenaVec::new_in(self.tables);
            if let Some((field, value)) = version.processor {
                tests.push((
                    objects[0].ok_or(missing)?,
                    field.offset(),
                    u32::MAX,
                    u32::from(value),
                ));
            }
            for &bit in version.features {
                let (object, offset) = if bit < 32 {
                    (objects[0], 12)
                } else {
                    (objects[1], 4 * (u64::from(bit / 32) - 1))
                };
                let mask = 1_u32 << (bit % 32);
                tests.push((object.ok_or(missing)?, offset, mask, mask));
            }
            // The blocks in the order the tests run, the next version's
            // after them.
            let mut passed = ArenaVec::with_capacity_in(tests.len(), self.tables);
            passed.extend(tests.iter().map(|_| builder.create_block()));
            let next = builder.create_block();
            for ((object, offset, mask, value), more) in tests.into_iter().zip(passed) {
                let base = builder.global_addr(object);
                let offset = builder.iconst(Type::I64, i128::from(offset));
                let address = builder.ptr_add(InstFlags::empty(), base, offset);
                let mut word = builder.load(Type::I32, address, MemFlags::aligned(align));
                if mask != u32::MAX {
                    let mask = builder.iconst(Type::I32, i128::from(mask));
                    word = builder.binary(Opcode::And, InstFlags::empty(), word, mask);
                }
                let value = builder.iconst(Type::I32, i128::from(value));
                let present = builder.icmp(IntCC::Eq, word, value);
                builder.brif(present, (more, &[]), (next, &[]));
                builder.switch_to_block(more);
            }
            let address = builder.func_addr(functions[index]);
            builder.ret(Some(address));
            builder.switch_to_block(next);
        }
        builder.finish();
        self.defines_symbol(Symbol::Function(resolver));
        Ok(())
    }
}
