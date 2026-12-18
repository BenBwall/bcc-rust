//! What GCC and Clang say of a function whose end its control can reach:
//! `-Wreturn-type`, and of one declared `noreturn`. C99 makes reaching the end
//! of a non-void function undefined only if the caller uses the value, so each
//! is a warning §5.1.1.3p1 permits. Both compilers ask their control-flow
//! graphs, which [`Analyzer::flow_statement`] follows. They differ in a
//! `switch` that covers its enumeration, which only Clang takes as complete,
//! and in what GCC's front end says first of a `static` function with no
//! `return`, which it may not lower at all. TCC warns of a reachable end
//! alone, as its code generator finds it.
//! GCC: `finish_function` in `c-decl.cc`, `pass_warn_function_return`.
//! Clang: `CheckFallThroughForBody` in `AnalysisBasedWarnings.cpp`.
//! TCC: `check_func_return` in `tccgen.c`.
//! C99: §6.9.1p12, p. 142; PDF p. 154; §5.1.2.2.3p1, p. 13; PDF p. 25.

use super::{
    super::{
        BindingKind,
        Linkage,
        SemanticErrorKind,
        types::{
            Scalar,
            TagKind,
            TypeId,
            TypeKind,
        },
    },
    Analyzer,
    Flow,
    S,
};
use crate::{
    configuration::{
        CStandard,
        CompilerIdentity,
        DiagnosticGroup as G,
        RuleSet,
    },
    translation_phases::{
        SourceVectors,
        context::Context,
        parsing::syntax::{
            BlockItem,
            StorageClass,
        },
    },
    util::{
        bump::ArenaVec,
        string_cache::StringCacheId,
    },
};

impl Analyzer<'_, '_, '_> {
    /// Checks the end of the current function, when its analysis is done.
    /// C99: §6.9.1p12, p. 142; PDF p. 154.
    pub(in crate::translation_phases::semantic_analysis) fn check_return_flow(&mut self) {
        let Some(function) = self.functions.current else {
            return;
        };
        if !self.unused.return_flow || self.tainted {
            return;
        }
        let identity = self.context.configuration.compiler_identity();
        // Clang's analysis stops once an error has been reported that is
        // not a promoted warning (`hasUncompilableErrorOccurred`): a warning
        // `-Werror`, `-Werror=` or a pragma made an error does not stop it.
        // TCC's stops at the first error before it, which the reporter
        // leaves for TCC's format: an error the parser reported later in
        // the unit, as a warning `-Werror` makes one, is no reason to say
        // nothing.
        let stopped = match identity {
            | CompilerIdentity::Gcc | CompilerIdentity::Tcc => false,
            | _ if identity.rules() == RuleSet::Clang => self.uncompilable_error(),
            | _ => self.context.error_count() != 0,
        };
        if stopped {
            return;
        }
        let Some(binding) = function.binding else {
            return;
        };
        if self.without_clang_cfg(function.id) {
            return;
        }
        let noreturn = self.functions.emission.noreturn.contains_key(&binding);
        let result = self.types.non_atomic(function.result).unqualified();
        let void = matches!(
            self.types.nodes[result.index],
            TypeKind::Scalar(Scalar::Void)
        );
        if (void && !noreturn) || self.types.unanalyzed(result) || self.declared_naked(binding) {
            return;
        }
        // Nothing after a last `return` can run, which most functions end in;
        // `cl` asks whether one without a value can.
        let body = function.syntax.body;
        if !noreturn
            && let S::Compound { items } = body.kind
            && matches!(
                items.iter().next_back(),
                Some(BlockItem::Statement(last))
                    if matches!(last.kind, S::Return(value) if value.is_some() || !self.unused.cl)
            )
        {
            return;
        }
        let mut flow = Flow::new(self.scratch);
        let end_reached = loop {
            flow.changed = false;
            let live = self.flow_statement(&mut flow, body, true);
            if !flow.changed {
                break live;
            }
        };
        let end = Context::last_source_vector(body.source_vectors);
        if self.context.configuration.compiler_identity() == CompilerIdentity::Tcc {
            if end_reached && !void {
                self.tcc_return_flow(binding, result, end);
            }
            return;
        }
        if self.unused.cl {
            if !void {
                self.cl_return_flow(binding, end_reached, end, &flow);
            }
        } else if identity == CompilerIdentity::Gcc {
            self.gcc_return_flow(binding, noreturn, end_reached, end, &flow);
        } else {
            self.clang_return_flow(binding, noreturn, end_reached, end, &flow);
        }
    }

    fn gcc_return_flow(
        &mut self,
        binding: usize,
        noreturn: bool,
        end_reached: bool,
        end: SourceVectors,
        flow: &Flow<'_>,
    ) {
        if noreturn {
            // `pass_warn_function_return` names the first block before the
            // exit whose last statement has a location, which a call of
            // `__builtin_return` has and the merged `return` often lacks.
            let site = flow.exits.live_apply.or(if end_reached {
                Some(end)
            } else {
                flow.exits.live_return
            });
            if let Some(site) = site {
                self.late_return_flow_warning(
                    G::GccNoreturn,
                    site,
                    "'noreturn' function does return",
                );
            }
            return;
        }
        let data = self.bindings[binding];
        let main = self.context.string_cache.at(data.name.name) == "main";
        let internal = data.linkage == Linkage::Internal;
        let implicit_int = self
            .functions
            .current
            .is_some_and(|function| function.syntax.declaration_specifiers.implicit_int);
        let abnormal = flow.exits.abnormal || flow.exits.any_abnormal;
        if internal && !main && !implicit_int && !flow.exits.any_return && !abnormal {
            // GCC names the first token on the closing brace's line.
            let site = self.context.first_token_on_line(end);
            self.return_flow_warning(
                G::ReturnType,
                site,
                "no return statement in function returning non-void",
            );
            return;
        }
        // GCC lowers neither of these unless something calls it.
        if (internal && self.inline_declared(binding)) || self.is_inline_definition(binding) {
            return;
        }
        let exempt = main && self.context.configuration.standard() as u8 >= CStandard::C99 as u8;
        if end_reached && !exempt {
            self.late_return_flow_warning(
                G::ReturnType,
                end,
                "control reaches end of non-void function",
            );
        }
    }

    /// `cl`'s C4715 (not all control paths return a value) and C4716 (the
    /// function has no `return` with a value, even one no path reaches),
    /// level 1 warnings of its code generator: some path reaches the closing
    /// brace or a `return` without a value. They wait for the end of the
    /// unit, as the code generator runs after the front end, and only if
    /// that reported no error, for a function it generates
    /// (`Analyzer::report_late_return_flow`). A call to a function declared
    /// `noreturn`, or `__assume(0)`, ends its path; `cl` takes `abort` and
    /// its kin to return unless a declaration says otherwise, where bcc
    /// knows them. Microsoft Learn: "Compiler Warning (level 1) C4715",
    /// "Compiler Warning (level 1) C4716", "__assume".
    /// C99: §6.9.1p12, p. 142; PDF p. 154.
    fn cl_return_flow(
        &mut self,
        binding: usize,
        end_reached: bool,
        end: SourceVectors,
        flow: &Flow<'_>,
    ) {
        let name = self.bindings[binding].name.name;
        if self.context.string_cache.at(name) == "main" && self.context.configuration.hosted() {
            return;
        }
        if end_reached || flow.exits.live_void {
            self.late_cl_return_flow(binding, end, !flow.exits.any_value);
        }
    }

    /// TCC's `check_func_return` (`tccgen.c`), at a closing brace that
    /// control reaches in a function that returns a value: `main` returning
    /// TCC's basic type `VT_INT` returns 0, and any other function draws a
    /// warning naming it. `VT_INT` is every 32-bit integer type of `int`'s
    /// rank or above: `int` and `unsigned int`, an enumeration TCC
    /// represents as one of those, and a 32-bit `long` (`VT_LONG` in
    /// `tcc.h`). TCC compiles an `inline` definition it defers only if
    /// something uses it, after the rest of the unit
    /// ([`Self::report_tcc_deferred_return_flow`]), so its warning waits.
    fn tcc_return_flow(&mut self, binding: usize, result: TypeId, end: SourceVectors) {
        let data = self.bindings[binding];
        let name = self.context.string_cache.at(data.name.name);
        let scalar = match self.types.nodes[result.index] {
            | TypeKind::Scalar(scalar) => Some(scalar),
            | TypeKind::Tag(id) if self.types.tags[id].kind == TagKind::Enum =>
                Some(self.types.tags[id].compatible.get()),
            | _ => None,
        };
        let int = scalar.is_some_and(|scalar| match scalar {
            | Scalar::Int | Scalar::UnsignedInt => true,
            | Scalar::Long | Scalar::UnsignedLong => self
                .types
                .target
                .integer(scalar)
                .is_some_and(|(bits, _)| bits == 32),
            | _ => false,
        });
        if name == "main" && int {
            return;
        }
        if let Some(deferred) = self.unused.tcc_deferred.last_mut()
            && deferred.0 == binding
        {
            deferred.1 = Some(end);
            return;
        }
        self.tcc_return_flow_warning(binding, end);
    }

    fn tcc_return_flow_warning(&mut self, binding: usize, end: SourceVectors) {
        let name = self
            .context
            .string_cache
            .at(self.bindings[binding].name.name);
        let text = crate::diagnostics::format_in!(
            self.scratch,
            "function might return no value: '{name}'"
        );
        self.return_flow_warning(G::ReturnType, end, text);
    }

    /// Follows TCC's `inline` flag through a declaration of the function
    /// `name` (`patch_type` in `tccgen.c`), and says whether TCC defers the
    /// definition it may be. An `extern` declaration drops the flag; a
    /// redeclaration keeps it where both say `inline` or either, or the
    /// first declaration, is `static`, and a declaration that is no
    /// definition can only clear it. A definition left `inline` is kept as
    /// tokens (`decl0`).
    /// C99: §6.7.4 paragraph 6, pp. 112-113; PDF pp. 124-125.
    pub(in crate::translation_phases::semantic_analysis) fn note_tcc_inline(
        &mut self,
        name: StringCacheId,
        inline: bool,
        storage: Option<StorageClass>,
        definition: bool,
    ) -> bool {
        let state = self.tcc_inline_after(name, inline, storage, definition);
        _ = self.unused.tcc_inline.insert(name, state);
        definition && state.0
    }

    /// TCC's `inline` flag of the function `name` after a declaration, and
    /// whether its first declaration was `static`, without noting it
    /// ([`Self::note_tcc_inline`]).
    pub(in crate::translation_phases::semantic_analysis) fn tcc_inline_after(
        &self,
        name: StringCacheId,
        inline: bool,
        storage: Option<StorageClass>,
        definition: bool,
    ) -> (bool, bool) {
        let inline = inline && storage != Some(StorageClass::Extern);
        let written_static = storage == Some(StorageClass::Static);
        match self.unused.tcc_inline.get(&name) {
            | None => (inline, written_static),
            | Some(&(old, first_static)) => {
                let merged = (old || inline) && (old == inline || first_static || written_static);
                (
                    if definition { merged } else { old && merged },
                    first_static,
                )
            },
        }
    }

    /// What TCC says of the deferred `inline` definitions it compiles once
    /// the unit is read (`gen_inline_functions` in `tccgen.c`): in passes
    /// over them in order, each one that code compiled so far uses, or that a
    /// later declaration left without `inline`, and then each one that uses
    /// in turn, until a pass compiles none. A use in code bcc knows is never
    /// generated, or in an operand that is not evaluated, compiles nothing.
    /// TCC replays the saved tokens from a buffer of its own, so it names the
    /// line before the closing brace, which the TCC format writes for a
    /// diagnostic reported after the unit; an error stops TCC before these.
    pub(in crate::translation_phases::semantic_analysis) fn report_tcc_deferred_return_flow(
        &mut self,
    ) {
        let deferred_count = self.unused.tcc_deferred.len();
        if deferred_count == 0 || self.context.error_count() != 0 {
            return;
        }
        let mut identities = ArenaVec::new_in(self.scratch);
        for i in 0..deferred_count {
            identities.push(self.function_identity(self.unused.tcc_deferred[i].0));
        }
        let position = |identities: &ArenaVec<'_, StringCacheId>, identity: StringCacheId| {
            identities.iter().position(|&deferred| deferred == identity)
        };
        // Each use of a deferred function: its index, and the index of the
        // deferred function that makes it, if one does.
        let mut uses = ArenaVec::new_in(self.scratch);
        for reference in &self.references {
            if reference.dead
                || reference.unlowered
                || self.bindings[reference.binding].kind != BindingKind::Function
            {
                continue;
            }
            let Some(target) = position(&identities, self.function_identity(reference.binding))
            else {
                continue;
            };
            let owner = (self.bindings[reference.owner].kind == BindingKind::Function)
                .then(|| position(&identities, self.function_identity(reference.owner)))
                .flatten();
            uses.push((target, owner));
        }
        let mut generated = ArenaVec::new_in(self.scratch);
        generated.resize(deferred_count, false);
        loop {
            let mut progress = false;
            for i in 0..deferred_count {
                let (binding, end) = self.unused.tcc_deferred[i];
                let forced = !self
                    .unused
                    .tcc_inline
                    .get(&self.bindings[binding].name.name)
                    .is_some_and(|&(inline, _)| inline);
                if generated[i]
                    || !(forced
                        || uses.iter().any(|&(target, owner)| {
                            target == i && owner.is_none_or(|owner| generated[owner])
                        }))
                {
                    continue;
                }
                generated[i] = true;
                progress = true;
                if let Some(end) = end {
                    self.tcc_return_flow_warning(binding, end);
                }
            }
            if !progress {
                break;
            }
        }
    }

    fn clang_return_flow(
        &mut self,
        binding: usize,
        noreturn: bool,
        end_reached: bool,
        end: SourceVectors,
        flow: &Flow<'_>,
    ) {
        if !end_reached {
            return;
        }
        if noreturn {
            self.return_flow_warning(
                G::InvalidNoreturn,
                end,
                "function declared 'noreturn' should not return",
            );
            return;
        }
        let main = self
            .context
            .string_cache
            .at(self.bindings[binding].name.name)
            == "main";
        if main && self.context.configuration.hosted() {
            return;
        }
        // A path that leaves by a call counts as one that does not fall
        // through.
        let text = if flow.exits.live_return.is_some() || flow.exits.abnormal {
            "non-void function does not return a value in all control paths"
        } else {
            "non-void function does not return a value"
        };
        self.return_flow_warning(G::ReturnType, end, text);
    }

    /// A `return` in a function declared `noreturn`, which C11 §6.7.4p8 makes
    /// undefined if it runs.
    /// C11: §6.7.4p8, p. 126; PDF p. 144.
    pub(in crate::translation_phases::semantic_analysis) fn check_noreturn_return(
        &mut self,
        site: SourceVectors,
    ) {
        let Some(function) = self.functions.current else {
            return;
        };
        let Some(binding) = function.binding else {
            return;
        };
        if !self.unused.return_flow
            || self.unused.cl
            || !self.functions.emission.noreturn.contains_key(&binding)
        {
            return;
        }
        if self.context.configuration.compiler_identity() == CompilerIdentity::Gcc {
            self.return_flow_warning(
                G::GccNoreturn,
                site,
                "function declared 'noreturn' has a 'return' statement",
            );
        } else {
            let name = self
                .context
                .string_cache
                .at(self.bindings[binding].name.name);
            let text = crate::diagnostics::format_in!(
                self.scratch,
                "function '{name}' declared 'noreturn' should not return"
            );
            self.return_flow_warning(G::InvalidNoreturn, site, text);
        }
    }

    pub(in crate::translation_phases::semantic_analysis) fn return_flow_warning(
        &mut self,
        group: G,
        site: SourceVectors,
        text: &str,
    ) {
        let name = self.context.string_cache.intern(text);
        self.spelled_group_diagnostic(
            group,
            SemanticErrorKind::ReturnFlow(group),
            site,
            Some(name),
            site,
        );
    }
}
