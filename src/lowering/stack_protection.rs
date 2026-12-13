//! What the stack protector reads of a local's C type
//! ([`crate::ir::SlotGuard`]): GCC's `stack_protect_classify_type`
//! (`cfgexpand.cc`). A character array is one of `char`, `signed char` or
//! `unsigned char` elements, large from `--param ssp-buffer-size` (8)
//! bytes; a structure or union takes the classes of its members; an array
//! of anything else is only an array, whatever its elements hold. Whether
//! the program takes the local's address is the caller's to add.
//! GNU extension: GCC manual, "Instrumentation Options", `-fstack-protector`.

use crate::{
    ir::SlotGuard,
    target::Scalar,
    translation_phases::semantic_analysis::{
        TagKind,
        TypeId,
        TypeKind,
        Types,
    },
    util::bump::ArenaMap,
};

/// GCC's default `--param ssp-buffer-size`.
const SSP_BUFFER_SIZE: u64 = 8;

/// The stack protector's classes of an object of type `ty`, each type's
/// computed once in `cache`: a record reached through many paths (nested
/// unions of the same type) is classified once.
pub(super) fn classify(
    types: &Types<'_>,
    cache: &mut ArenaMap<'_, TypeId, SlotGuard>,
    ty: TypeId,
) -> SlotGuard {
    classify_at(types, cache, ty, 0)
}

/// [`classify`], `depth` records deep: nesting deeper than any layout
/// allows ends the walk.
fn classify_at(
    types: &Types<'_>,
    cache: &mut ArenaMap<'_, TypeId, SlotGuard>,
    ty: TypeId,
    depth: u32,
) -> SlotGuard {
    if depth > 64 {
        return SlotGuard::NONE;
    }
    if let Some(&classes) = cache.get(&ty) {
        return classes;
    }
    let classes = match types.kind(types.non_atomic(ty.unqualified())) {
        | TypeKind::Array(element, _) => {
            let element = types.non_atomic(element.unqualified());
            let char_element = matches!(
                types.kind(element),
                TypeKind::Scalar(Scalar::Char | Scalar::SignedChar | Scalar::UnsignedChar)
            );
            if char_element {
                // An array of unknown size counts as large, as in GCC.
                let size = super::types::layout(types, ty).map_or(SSP_BUFFER_SIZE, |l| l.size);
                SlotGuard::ARRAY.union(if size < SSP_BUFFER_SIZE {
                    SlotGuard::SMALL_CHAR_ARRAY
                } else {
                    SlotGuard::LARGE_CHAR_ARRAY
                })
            } else {
                SlotGuard::ARRAY
            }
        },
        | TypeKind::Tag(tag) if types.tags[tag].kind != TagKind::Enum => {
            let mut classes = SlotGuard::AGGREGATE;
            for member in types.tags[tag].members.get() {
                classes = classes.union(classify_at(types, cache, member.ty, depth + 1));
            }
            classes
        },
        | _ => SlotGuard::NONE,
    };
    _ = cache.insert(ty, classes);
    classes
}
