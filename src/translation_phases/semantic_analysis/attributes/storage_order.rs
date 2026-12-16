//! GCC's `scalar_storage_order`, under the GCC identity only: Clang and
//! clang-cl do not know the attribute, and TCC ignores it, so the other
//! identities keep the unknown-attribute warning. GCC stores the scalar
//! members of a structure or union in the order its definition names: by
//! the last `scalar_storage_order` attribute of the definition, or else by
//! the `#pragma scalar_storage_order` in effect where the definition ends,
//! or else by `-fsso-struct`. Every bcc target is little-endian, so a
//! record whose order is big-endian has [`Tag::reverse_storage`]: its
//! integer, enumeration, floating and complex members, bit-fields included,
//! and the elements of its arrays of them, are stored with their bytes
//! reversed; pointers, vectors and nested records are not (a nested record
//! has its own order). `expressions/storage_order.rs` holds the rules for
//! the expressions that designate such members.
//!
//! As GCC does, the attribute is an error with a missing or wrong argument,
//! ignored silently on a tag that is only named or declared, and ignored
//! with a warning on an enumeration definition and on objects, functions,
//! parameters and members. On a typedef of a structure or union type GCC
//! makes a variant of the type with the other order; bcc has no such
//! variant and refuses a typedef that names another order than the
//! record's own. In a type name, such as a cast's, the attribute is ignored
//! without GCC's warning.
//! GNU extension: GCC manual, "Common Type Attributes" and "Scalar Storage
//! Order Pragmas".
//! <https://gcc.gnu.org/onlinedocs/gcc/Common-Type-Attributes.html>
//! <https://gcc.gnu.org/onlinedocs/gcc/Scalar-Storage-Order-Pragmas.html>

use super::{
    super::{
        Analyzer,
        Declarator,
        SemanticErrorKind,
        SpecifierExtension,
        SpecifierExtensionKind,
        types::{
            Member,
            TagKind,
            TypeId,
            TypeKind,
        },
    },
    written::WrittenAttribute,
};
use crate::{
    configuration::CompilerIdentity,
    translation_phases::{
        SourceVectors,
        parsing::{
            AttributeSpecifier,
            AttributeSyntax,
        },
        pragma_storage_order::StorageOrder,
        preprocessing::{
            StringTokenType,
            TokenType,
        },
    },
};

impl<'tu> Analyzer<'_, 'tu, '_> {
    /// Records the storage order of the structure or union `tag`, whose
    /// definition begins: the last attribute in `attributes`, or else the
    /// pragma in effect at output token `end`, after the body and its
    /// attributes, or else `-fsso-struct`.
    pub(in crate::translation_phases::semantic_analysis) fn record_storage_order(
        &mut self,
        tag: usize,
        attributes: Option<&'tu SpecifierExtension<'tu>>,
        end: usize,
    ) {
        if !self.gcc_identity() {
            return;
        }
        // The chain links the specifiers in reverse source order, so the
        // first one found is the last written.
        let mut written = None;
        let mut chain = attributes;
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                written = written.or_else(|| self.written_storage_order(specifier));
            }
            chain = item.next;
        }
        let order = written.map_or_else(
            || {
                let pragmas = &self.context.storage_order_pragmas;
                let effective = pragmas.partition_point(|pragma| pragma.position <= end);
                effective
                    .checked_sub(1)
                    .map_or(StorageOrder::Default, |index| pragmas[index].order)
            },
            |(order, _)| order,
        );
        let reverse = match order {
            | StorageOrder::BigEndian => true,
            | StorageOrder::LittleEndian => false,
            | StorageOrder::Default => self.context.configuration.big_endian_records(),
        };
        self.types.tags[tag].reverse_storage.set(reverse);
    }

    /// GCC's `-Wscalar-storage-order` for each member of the completed
    /// union `tag` that is a structure or union, or an array of them, in
    /// another storage order than the union's own (`finish_struct` in GCC's
    /// `c/c-decl.cc`).
    pub(in crate::translation_phases::semantic_analysis) fn storage_order_punning(
        &mut self,
        tag: usize,
        members: &'tu [Member],
    ) {
        let record = self.types.tags[tag];
        if record.kind != TagKind::Union || !self.gcc_identity() {
            return;
        }
        for member in members {
            let mut ty = member.ty;
            while let TypeKind::Array(element, _) = self.types.nodes[ty.index] {
                ty = element;
            }
            if let TypeKind::Tag(id) = self.types.nodes[ty.index]
                && self.types.tags[id].kind != TagKind::Enum
                && self.types.tags[id].reverse_storage.get() != record.reverse_storage.get()
            {
                self.error(
                    SemanticErrorKind::StorageOrderPunning,
                    member.source_vectors,
                    None,
                    None,
                );
            }
        }
    }

    /// Warns, as GCC does, for the attribute on an enumeration definition.
    pub(in crate::translation_phases::semantic_analysis) fn enum_storage_order(
        &mut self,
        mut chain: Option<&'tu SpecifierExtension<'tu>>,
    ) {
        if !self.gcc_identity() {
            return;
        }
        while let Some(item) = chain {
            if let SpecifierExtensionKind::Attributes(specifier) = item.kind {
                self.ignore_storage_order(specifier);
            }
            chain = item.next;
        }
    }

    /// The attribute among the specifiers or on the declarator of a typedef
    /// of type `ty`: a structure or union type that already has the order
    /// keeps it, one of the other order is refused, and any other type
    /// ignores the attribute with GCC's warning.
    pub(in crate::translation_phases::semantic_analysis) fn typedef_storage_order(
        &mut self,
        specifiers: Option<&'tu SpecifierExtension<'tu>>,
        declarator: Declarator<'tu>,
        ty: TypeId,
    ) {
        if !self.gcc_identity() || self.types.unanalyzed(ty) {
            return;
        }
        let record = match self.types.nodes[ty.index] {
            | TypeKind::Tag(id) if self.types.tags[id].kind != TagKind::Enum => Some(id),
            | _ => None,
        };
        let lists = self.declaration_attribute_lists(specifiers, Some(declarator));
        for &specifier in &lists {
            let Some(record) = record else {
                self.ignore_storage_order(specifier);
                continue;
            };
            if let Some((order, source)) = self.written_storage_order(specifier)
                && (order == StorageOrder::BigEndian)
                    != self.types.tags[record].reverse_storage.get()
            {
                self.error(
                    SemanticErrorKind::UnsupportedScalarStorageOrder,
                    source,
                    None,
                    None,
                );
            }
        }
    }

    /// Warns for each valid `scalar_storage_order` in `specifier`, where it
    /// applies to nothing.
    fn ignore_storage_order(&mut self, specifier: &'tu AttributeSpecifier<'tu>) {
        for attribute in self.written_attributes_named(specifier, &["scalar_storage_order"]) {
            if self.is_storage_order(specifier.syntax, attribute)
                && self.storage_order_argument(attribute).is_ok()
            {
                self.ignored(attribute);
            }
        }
    }

    /// Whether `attribute` is GCC's `scalar_storage_order` under the GCC
    /// identity, in the GNU or `gnu::` spelling.
    pub(super) fn is_storage_order(
        &self,
        syntax: AttributeSyntax,
        attribute: WrittenAttribute<'_>,
    ) -> bool {
        self.gcc_identity()
            && attribute.name == "scalar_storage_order"
            && matches!(
                (syntax, attribute.namespace),
                (AttributeSyntax::Gnu, None) | (AttributeSyntax::Standard, Some("gnu"))
            )
    }

    /// Reports GCC's error for a missing or invalid argument.
    pub(super) fn check_storage_order(&mut self, attribute: WrittenAttribute<'_>) {
        if let Err(kind) = self.storage_order_argument(attribute) {
            self.error(kind, attribute.source, None, None);
        }
    }

    /// The order the last valid `scalar_storage_order` attribute of
    /// `specifier` names, and where.
    fn written_storage_order(
        &self,
        specifier: &'tu AttributeSpecifier<'tu>,
    ) -> Option<(StorageOrder, SourceVectors)> {
        let mut found = None;
        for attribute in self.written_attributes_named(specifier, &["scalar_storage_order"]) {
            if self.is_storage_order(specifier.syntax, attribute)
                && let Ok(order) = self.storage_order_argument(attribute)
            {
                found = Some((order, attribute.source));
            }
        }
        found
    }

    /// The order one string argument names, which GCC reads after string
    /// concatenation and whatever its encoding prefix.
    pub(super) fn storage_order_argument(
        &self,
        attribute: WrittenAttribute<'_>,
    ) -> Result<StorageOrder, SemanticErrorKind> {
        let arguments = attribute.arguments.unwrap_or_default();
        if arguments.is_empty() || attribute.argument_count(self.context) != 1 {
            return Err(SemanticErrorKind::StorageOrderArgumentCount);
        }
        let mut text = crate::util::bump::ArenaString::new_in(self.scratch);
        for token in arguments {
            let (id, wide) = match token.kind {
                | TokenType::String(StringTokenType::String(id)) => (id, false),
                | TokenType::String(StringTokenType::WideString(id)) => (id, true),
                | TokenType::String(StringTokenType::EncodedString(id, encoding)) => (
                    id,
                    encoding != crate::translation_phases::preprocessing::LiteralEncoding::Utf8,
                ),
                | _ => return Err(SemanticErrorKind::StorageOrderArgument),
            };
            let part = self
                .context
                .literal_text_in(self.scratch, id, wide)
                .ok_or(SemanticErrorKind::StorageOrderArgument)?;
            text.push_str(part);
        }
        match text.as_str() {
            | "big-endian" => Ok(StorageOrder::BigEndian),
            | "little-endian" => Ok(StorageOrder::LittleEndian),
            | _ => Err(SemanticErrorKind::StorageOrderArgument),
        }
    }

    /// Whether the GCC identity itself is in effect, for rules GCC alone
    /// follows (the TCC and MSVC identities share GCC's rule set).
    pub(in crate::translation_phases::semantic_analysis) fn gcc_identity(&self) -> bool {
        self.context.configuration.compiler_identity() == CompilerIdentity::Gcc
    }
}
