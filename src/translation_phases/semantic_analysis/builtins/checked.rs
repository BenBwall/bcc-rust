//! Stream and `va_list` parameters of library builtins: the prototypes of
//! the object-size-checking aliases in `builtins/checked.rs` and of the
//! stream functions in `builtins/library.rs`, whose `va_list` and `FILE *`
//! parameters depend on the target and, by Clang's rules, on the program's
//! own `<stdio.h>`. Calls are then checked as ordinary prototyped calls, and
//! lower to the library entry point; a `__*_chk` one checks the destination
//! size it is passed.
//!
//! GNU extension: GCC "Object Size Checking".
//! <https://gcc.gnu.org/onlinedocs/gcc/Object-Size-Checking.html>
//! C99: §7.15p3, p. 249; PDF p. 261 (`va_list`); §6.7.5.3p7, p. 119;
//! PDF p. 130 (array parameter adjustment); §7.19.1p2, p. 262; PDF p. 274
//! (`FILE`); §6.5.2.2p7, p. 72; PDF p. 84 (prototyped arguments).

use super::Identifier;
use crate::{
    builtins::{
        BuiltinDescriptor,
        SignatureType,
    },
    translation_phases::semantic_analysis::{
        Analyzer,
        Scalar,
        ScopeKind,
        SemanticErrorKind,
        TypeId,
        TypeKind,
    },
    util::string_cache::StringCacheId,
};

impl Analyzer<'_, '_, '_> {
    /// Whether `descriptor`'s prototype can be formed where `name` is first
    /// used ([`Self::stream_prototype_available`]). An unavailable builtin
    /// is diagnosed here and stays unmodeled.
    pub(in crate::translation_phases::semantic_analysis) fn builtin_prototype_available(
        &mut self,
        descriptor: &BuiltinDescriptor,
        name: Identifier,
    ) -> bool {
        if self.stream_prototype_available(descriptor) {
            return true;
        }
        self.error(
            SemanticErrorKind::BuiltinRequiresHeader,
            name.source_vectors,
            Some(name.name),
            None,
        );
        false
    }

    /// The adjusted parameter type of the target's `__builtin_va_list`: a
    /// pointer to its element when it is an array, else the list itself.
    pub(super) fn va_list_parameter(&mut self) -> TypeId {
        let list = self.builtin_va_list();
        match self.types.nodes[list.index] {
            | TypeKind::Array(element, _) => self.types.intern(TypeKind::Pointer(element)),
            | _ => list,
        }
    }

    /// Whether `descriptor`'s prototype can be formed here: by Clang's
    /// rules a `FILE *` parameter needs the program's own declaration of
    /// `FILE` ([`Self::declares_stdio_file`]; `-Wbuiltin-requires-header`),
    /// while GCC's builtins take
    /// the stream as a `void *` and need no header.
    pub(super) fn stream_prototype_available(&self, descriptor: &BuiltinDescriptor) -> bool {
        !descriptor
            .signature
            .parameters
            .contains(&SignatureType::File)
            || self.untyped_streams()
            || self.stdio_file.is_some()
    }

    /// The stream parameter of a library builtin: `void *` as GCC 14's
    /// `builtins.def` types it (`BT_FILEPTR`, which its C front end leaves
    /// a `void *`), so that any object pointer converts to it; by Clang's
    /// rules `FILE *` for the program's `FILE` and, with none, a
    /// pointer to an unanalyzed type, which
    /// [`Self::builtin_prototype_available`] has already diagnosed.
    /// C99: §6.3.2.3p1, p. 47; PDF p. 59.
    pub(super) fn file_parameter(&mut self) -> TypeId {
        let file = if self.untyped_streams() {
            self.types.scalar(Scalar::Void)
        } else {
            self.stdio_file.unwrap_or_else(|| self.types.unknown())
        };
        self.types.intern(TypeKind::Pointer(file))
    }

    /// Whether a builtin's stream parameter is GCC's `void *`.
    fn untyped_streams(&self) -> bool {
        self.context.configuration.compiler_identity()
            == crate::configuration::CompilerIdentity::Gcc
    }

    /// Whether a declaration of `name` in the current scope declares the
    /// stream type of Clang's library builtins: a typedef or a newly
    /// declared structure, union or enumeration tag `FILE` in the
    /// translation unit's context, which includes the prototype scopes of
    /// file-scope declarators. The latest one counts, and a builtin's
    /// prototype takes it where the builtin is first used (`Sema::ActOnTag`
    /// and `ActOnTypedefDeclarator` call `ASTContext::setFILEDecl`).
    /// C99: §6.2.1p4, pp. 28-29; PDF pp. 40-41.
    pub(in crate::translation_phases::semantic_analysis) fn declares_stdio_file(
        &self,
        name: StringCacheId,
    ) -> bool {
        let mut scope = self.scope;
        while self.scopes[scope].kind == ScopeKind::Prototype
            && let Some(parent) = self.scopes[scope].parent
        {
            scope = parent;
        }
        self.scopes[scope].kind == ScopeKind::File && self.context.string_cache.at(name) == "FILE"
    }
}
