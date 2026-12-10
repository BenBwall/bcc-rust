//! What the entries say: the compilation unit with its producer, language,
//! files and code (DWARF 5 §3.1.1), a type entry for each type the module
//! describes (§5), the globals (§4.1), and each described function as a
//! `DW_TAG_subprogram` (§3.3) with its parameters, its locals and the
//! lexical blocks (§3.5) that hold them. A block's code is the runs of code
//! in it or a block inside it; one range is `DW_AT_low_pc` and
//! `DW_AT_high_pc`, several are a list in `.debug_rnglists` (§2.17.3). A
//! block with no code of its own leaves its variables to the block around
//! it, as LLVM drops a scope without code.
//!
//! A call the optimizer expanded is a `DW_TAG_inlined_subroutine` (§3.3.8.2)
//! in the scope of the call, with the code copied for it, where the call
//! was, and the copy's own parameters, locals, blocks and inlined calls. It
//! names its function's abstract instance (§3.3.8.1): a `DW_TAG_subprogram`
//! with `DW_AT_inline` that says what every copy shares, the names and
//! types, and has no code. The entries of a copy say where its variables
//! are and name the abstract ones, and so do those of the function's own
//! code if the listing has it, as GCC and LLVM write them. A block of
//! either names the abstract block that holds its static locals. [`Tree`] finds
//! the copies from the runs of the code.
//!
//! A variable in a stack slot is at `DW_OP_fbreg`, its offset from the
//! canonical frame address (§2.5.1.2); the native frame keeps a slot at one
//! place for the whole function, and to itself wherever it is in scope
//! where the locals live in memory for a debugger (`frame/sharing.rs`). One
//! kept elsewhere, in a value or a slot aligned beyond what the frame aligns,
//! has no location: a debugger says it was optimized out, which is better than
//! a wrong value.

use std::fmt::{
    self,
    Write,
};

use rustc_hash::FxBuildHasher;

use super::{
    DebugWriter,
    Described,
    Instance,
    Mark,
    entries::{
        Entries,
        Entry,
        UNIT,
        at,
        tag,
    },
};
use crate::{
    backend::native::{
        defines,
        emit::Name,
        frame::Frame,
        object::sleb128,
    },
    ir::{
        Body,
        DebugEncoding,
        DebugFile,
        DebugInfo,
        DebugLanguage,
        DebugLoc,
        DebugQualifier,
        DebugScope,
        DebugType,
        DebugTypeData,
        DebugVariable,
        Entity,
        Function,
        GlobalVariable,
        Linkage,
        Module,
        PRODUCER,
        Scope,
        Subprogram,
        Symbol,
        VariablePlace,
    },
    util::bump::{
        ArenaMap,
        ArenaString,
        ArenaVec,
        Bump,
    },
};

/// `DW_OP_call_frame_cfa`, `DW_OP_fbreg` and `DW_OP_addr` (§7.7.1, Table
/// 7.9).
const OP_CALL_FRAME_CFA: u8 = 0x9C;
const OP_FBREG: u8 = 0x91;
const OP_ADDR: u8 = 0x03;

/// The label of a described type's entry.
struct TypeLabel(usize);

impl fmt::Display for TypeLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".Ldebug_type{}", self.0)
    }
}

/// `DW_INL_inlined` (§7.20, Table 7.20): inlined, and not declared inline as
/// far as the entry says, which is what LLVM writes for C.
const INL_INLINED: u8 = 0x01;

/// The label of a function's abstract instance, by its scope.
struct AbstractLabel(usize);

impl fmt::Display for AbstractLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".Ldebug_abstract{}", self.0)
    }
}

/// The label of a variable's entry in its function's abstract instance.
struct VariableLabel(usize);

impl fmt::Display for VariableLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".Ldebug_variable{}", self.0)
    }
}

/// The label of a block's entry in its function's abstract instance.
struct BlockLabel(usize);

impl fmt::Display for BlockLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".Ldebug_block{}", self.0)
    }
}

/// The entry of the type of what has no description, which is not `void`.
const UNKNOWN: &str = ".Ldebug_unknown";
/// The entry of the type that counts an array's elements, as Clang names it.
const INDEX: &str = ".Ldebug_index";

/// Writes `writer`'s entries after the listing's code.
pub(super) fn write(writer: &mut DebugWriter<'_, '_, '_>, out: &mut dyn Write) -> fmt::Result {
    let module = writer.module;
    let debug = module.debug_info();
    let Some(unit) = debug.unit() else {
        return Ok(());
    };
    let arena = writer.arena;
    let scopes = debug.scopes().count();
    let (mut variables, mut blocks, mut statics) = (
        by_scope(scopes, arena),
        by_scope(scopes, arena),
        by_scope(scopes, arena),
    );
    for (id, variable) in debug.variables() {
        variables[variable.scope.index()].push(id);
    }
    for (id, scope) in debug.scopes() {
        if let Scope::Block(block) = scope {
            blocks[block.parent.index()].push(id);
        }
    }
    for (at, global) in debug.globals().iter().enumerate() {
        if let Some(scope) = global.scope {
            statics[scope.index()].push(at);
        }
    }
    let mut abstracts = ArenaVec::new_in(arena);
    abstracts.resize(scopes, false);
    let mut trees = ArenaVec::with_capacity_in(writer.functions.len(), arena);
    for described in &writer.functions {
        trees.push(Tree::of(described, debug, &mut abstracts, arena));
    }
    let mut description = Description {
        writer,
        entries: Entries::new(arena),
        ranges: ArenaString::new_in(arena),
        lists: 0,
        unknown: false,
        index: false,
        variables,
        blocks,
        statics,
        trees,
        abstracts,
    };
    let mut entry = description.entries.entry(tag::COMPILE_UNIT, true);
    entry.string(at::PRODUCER, PRODUCER)?;
    entry.short(
        at::LANGUAGE,
        match unit.language {
            | DebugLanguage::C89 => 0x01,
            | DebugLanguage::C99 => 0x0C,
            | DebugLanguage::C11 => 0x1D,
        },
    )?;
    entry.string(at::NAME, description.writer.lines.root_name())?;
    entry.offset(at::STMT_LIST, &".Ldebug_line")?;
    entry.string(at::COMP_DIR, description.writer.lines.directory())?;
    let functions = &description.writer.functions;
    if let (Some(first), Some(last)) = (functions.first(), functions.last())
        && functions.iter().all(|function| function.in_text)
    {
        let (begin, end) = (Mark::Begin(first.number), Mark::End(last.number));
        entry.address(at::LOW_PC, &begin)?;
        entry.length(at::HIGH_PC, &end, &begin)?;
    } else if !functions.is_empty() {
        let mut runs = ArenaVec::new_in(description.writer.arena);
        runs.extend(
            functions
                .iter()
                .map(|function| (Mark::Begin(function.number), Mark::End(function.number))),
        );
        entry.address(at::LOW_PC, &0)?;
        let list = description.list(&runs)?;
        entry.offset(at::RANGES, &list)?;
    }
    description.entries.write(entry, None)?;
    for (id, data) in debug.types() {
        description.ty(id, *data)?;
    }
    for global in debug.globals() {
        // A static local is written in its function's entry: the abstract
        // instance if it has one, or else that of its code.
        let local = global.scope.is_some_and(|scope| {
            let function = debug.scope(scope).map(Scope::function);
            description
                .writer
                .functions
                .iter()
                .any(|described| Some(described.function) == function)
                || function
                    .and_then(|function| debug.subprogram_of(function))
                    .is_some_and(|subprogram| description.abstracts[subprogram.index()])
        });
        if !local {
            description.global(global)?;
        }
    }
    for (scope, _) in debug.scopes() {
        if description.abstracts[scope.index()] {
            description.abstract_subprogram(scope)?;
        }
    }
    for index in 0..description.writer.functions.len() {
        description.subprogram(index)?;
    }
    if description.unknown {
        let mut entry = description.entries.entry(tag::UNSPECIFIED_TYPE, false);
        entry.string(at::NAME, "unknown")?;
        description.entries.write(entry, Some(&UNKNOWN))?;
    }
    if description.index {
        let mut entry = description.entries.entry(tag::BASE_TYPE, false);
        entry.string(at::NAME, "__ARRAY_SIZE_TYPE__")?;
        entry.byte(at::BYTE_SIZE, 8)?;
        entry.byte(at::ENCODING, 0x07)?;
        description.entries.write(entry, Some(&INDEX))?;
    }
    description.entries.end_children()?;
    let Description {
        entries, ranges, ..
    } = description;
    writeln!(out, "\t.section\t.debug_abbrev,\"\",@progbits")?;
    writeln!(out, ".Ldebug_abbrev:")?;
    entries.abbreviations(out)?;
    // DWARF 5 §7.5.1.1: the unit's length, version 5, `DW_UT_compile`, the
    // address size and the abbreviations' offset.
    writeln!(out, "\t.section\t.debug_info,\"\",@progbits")?;
    writeln!(out, "{UNIT}:")?;
    for line in [
        "\t.long\t.Ldebug_info_end-.Ldebug_info_start",
        ".Ldebug_info_start:",
        "\t.short\t5",
        "\t.byte\t1",
        "\t.byte\t8",
        "\t.long\t.Ldebug_abbrev",
    ] {
        writeln!(out, "{line}")?;
    }
    out.write_str(entries.contents())?;
    writeln!(out, ".Ldebug_info_end:")?;
    if !ranges.is_empty() {
        // §7.28: the length, version 5, the address and segment selector
        // sizes, and no offset table.
        for line in [
            "\t.section\t.debug_rnglists,\"\",@progbits",
            "\t.long\t.Ldebug_rnglists_end-.Ldebug_rnglists_start",
            ".Ldebug_rnglists_start:",
            "\t.short\t5",
            "\t.byte\t8",
            "\t.byte\t0",
            "\t.long\t0",
        ] {
            writeln!(out, "{line}")?;
        }
        out.write_str(&ranges)?;
        writeln!(out, ".Ldebug_rnglists_end:")?;
    }
    // The line table follows this label, which `DW_AT_stmt_list` names.
    writeln!(out, "\t.section\t.debug_line,\"\",@progbits")?;
    writeln!(out, ".Ldebug_line:")
}

/// Finds where `frame` keeps the variables `body` places in stack slots:
/// its own and those of each copy of a function inlined into it, which are
/// told apart by the call the copy was made for.
pub(super) fn place_variables(
    module: &Module<'_>,
    body: &Body<'_>,
    frame: &Frame<'_>,
    variables: &mut ArenaMap<'_, (DebugVariable, Option<DebugLoc>), i64>,
) {
    let debug = module.debug_info();
    for declared in body.declared_variables() {
        let VariablePlace::Slot(slot) = declared.place else {
            continue;
        };
        // A slot aligned beyond 16 bytes has its address rounded up at run
        // time, so it has no offset of its own from the frame.
        if body.stack_slot(slot).align.bytes() > 16 {
            continue;
        }
        let Ok(index) = u32::try_from(slot.index()) else {
            continue;
        };
        let at = debug
            .location_data(declared.location)
            .and_then(|location| location.inlined_at);
        _ = variables
            .entry((declared.variable, at))
            .or_insert_with(|| frame.slot_from_cfa(index));
    }
}

/// The code of one described function by scope instance, found from its
/// runs. Each run adds its range to its own instance and to every instance
/// around it, so the cost is the number of runs times their nesting.
struct Tree<'d> {
    /// The code in each instance or in one inside it, as ranges from one
    /// label to another in the order of the code, merged where one ends at
    /// the next one's start. An instance without code has no entry.
    ranges:  ArenaMap<'d, Instance, ArenaVec<'d, (Mark, Mark)>>,
    /// The copies of the calls inlined directly inside each instance, in
    /// the order of their code: each is its function's scope at its call.
    inlined: ArenaMap<'d, Instance, ArenaVec<'d, Instance>>,
}

impl<'d> Tree<'d> {
    /// The tree of `described`; sets `abstracts` for the scope of each
    /// function a copy of which it holds.
    fn of(
        described: &Described<'_>,
        debug: &DebugInfo<'_>,
        abstracts: &mut [bool],
        arena: &'d Bump,
    ) -> Self {
        let mut tree = Self {
            ranges:  ArenaMap::with_hasher_in(FxBuildHasher, arena),
            inlined: ArenaMap::with_hasher_in(FxBuildHasher, arena),
        };
        for (at, &(instance, begin)) in described.runs.iter().enumerate() {
            let end = described
                .runs
                .get(at + 1)
                .map_or(Mark::End(described.number), |&(_, next)| next);
            let mut inner = Some(instance);
            while let Some(current) = inner {
                let outer = around(debug, current);
                if !tree.ranges.contains_key(&current) {
                    if let (Some(outer), Some(_), Some(Scope::Subprogram(_))) =
                        (outer, current.at, debug.scope(current.scope))
                    {
                        tree.inlined
                            .entry(outer)
                            .or_insert_with(|| ArenaVec::new_in(arena))
                            .push(current);
                        abstracts[current.scope.index()] = true;
                    }
                    drop(tree.ranges.insert(current, ArenaVec::new_in(arena)));
                }
                let ranges = tree.ranges.get_mut(&current).expect("inserted above");
                match ranges.last_mut() {
                    | Some(last) if last.1 == begin => last.1 = end,
                    | _ => ranges.push((begin, end)),
                }
                inner = outer;
            }
        }
        tree
    }
}

/// The instance directly around `instance`: a block's parent in the same
/// copy, and for an inlined function's scope, the scope its call is in.
/// The function's own scope has none.
fn around(debug: &DebugInfo<'_>, instance: Instance) -> Option<Instance> {
    match debug.scope(instance.scope)? {
        | Scope::Block(block) => Some(Instance {
            scope: block.parent,
            at:    instance.at,
        }),
        | Scope::Subprogram(_) => {
            let call = debug.location_data(instance.at?)?;
            Some(Instance {
                scope: call.scope,
                at:    call.inlined_at,
            })
        },
    }
}

/// The entries as they are written.
struct Description<'w, 'd, 'm, 'ir> {
    writer:    &'w mut DebugWriter<'d, 'm, 'ir>,
    entries:   Entries<'d>,
    /// The range lists of `.debug_rnglists`, after its header.
    ranges:    ArenaString<'d>,
    lists:     u32,
    /// Whether an entry named the unknown type or the index type.
    unknown:   bool,
    index:     bool,
    /// By scope: the variables declared in it, the blocks directly inside
    /// it, and the static locals (as indices of the module's globals).
    variables: ArenaVec<'d, ArenaVec<'d, DebugVariable>>,
    blocks:    ArenaVec<'d, ArenaVec<'d, DebugScope>>,
    statics:   ArenaVec<'d, ArenaVec<'d, usize>>,
    /// Each described function's code by scope instance; an instance's
    /// entry is taken out as it is written.
    trees:     ArenaVec<'d, Tree<'d>>,
    /// By scope: whether it is a function with an abstract instance, which
    /// one inlined somewhere in the listing has.
    abstracts: ArenaVec<'d, bool>,
}

impl<'d> Description<'_, 'd, '_, '_> {
    /// `DW_AT_type` naming `ty`, or nothing for `void`.
    fn type_of(entry: &mut Entry<'_>, ty: Option<DebugType>) -> fmt::Result {
        match ty {
            | Some(ty) => entry.reference(at::TYPE, &TypeLabel(ty.index())),
            | None => Ok(()),
        }
    }

    /// `DW_AT_type` naming `ty`, or the unknown type for a variable or
    /// member that has no description.
    fn object_type(&mut self, entry: &mut Entry<'_>, ty: Option<DebugType>) -> fmt::Result {
        if ty.is_none() {
            self.unknown = true;
            return entry.reference(at::TYPE, &UNKNOWN);
        }
        Self::type_of(entry, ty)
    }

    /// `DW_AT_decl_file` and `DW_AT_decl_line`.
    fn declared(&mut self, entry: &mut Entry<'_>, file: DebugFile, line: u32) -> fmt::Result {
        let debug = self.writer.module.debug_info();
        let number = self
            .writer
            .lines
            .number(self.entries.directives(), debug, file)?;
        entry.unsigned(at::DECL_FILE, u64::from(number))?;
        entry.unsigned(at::DECL_LINE, u64::from(line))
    }

    /// A range list of `runs`, merged where one ends at the next one's
    /// start, as `DW_RLE_start_end` entries; its label is returned.
    fn list(&mut self, runs: &[(Mark, Mark)]) -> Result<ListLabel, fmt::Error> {
        let label = ListLabel(self.lists);
        self.lists += 1;
        writeln!(self.ranges, "{label}:")?;
        for &(begin, end) in runs {
            // DW_RLE_start_end, §7.25 Table 7.30.
            writeln!(self.ranges, "\t.byte\t6\n\t.quad\t{begin}\n\t.quad\t{end}")?;
        }
        writeln!(self.ranges, "\t.byte\t0")?;
        Ok(label)
    }

    /// The entry of a described type, and its children.
    fn ty(&mut self, id: DebugType, data: DebugTypeData<'_>) -> fmt::Result {
        let label = TypeLabel(id.index());
        match data {
            | DebugTypeData::Base {
                name,
                size_bits,
                encoding,
            } => {
                let mut entry = self.entries.entry(tag::BASE_TYPE, false);
                entry.string(at::NAME, name)?;
                entry.unsigned(at::BYTE_SIZE, size_bits / 8)?;
                entry.byte(at::ENCODING, encoding_code(encoding))?;
                self.entries.write(entry, Some(&label))
            },
            | DebugTypeData::Pointer { pointee } => {
                let mut entry = self.entries.entry(tag::POINTER_TYPE, false);
                Self::type_of(&mut entry, pointee)?;
                self.entries.write(entry, Some(&label))
            },
            | DebugTypeData::Qualified { qualifier, ty } => {
                let mut entry = self.entries.entry(
                    match qualifier {
                        | DebugQualifier::Const => tag::CONST_TYPE,
                        | DebugQualifier::Volatile => tag::VOLATILE_TYPE,
                        | DebugQualifier::Restrict => tag::RESTRICT_TYPE,
                        | DebugQualifier::Atomic => tag::ATOMIC_TYPE,
                    },
                    false,
                );
                Self::type_of(&mut entry, ty)?;
                self.entries.write(entry, Some(&label))
            },
            | DebugTypeData::Array { element, count, .. } =>
                self.array(&label, element, count, false),
            | DebugTypeData::Vector { element, count, .. } =>
                self.array(&label, element, Some(count), true),
            | DebugTypeData::Record(record) => {
                let tag = if record.union {
                    tag::UNION_TYPE
                } else {
                    tag::STRUCTURE_TYPE
                };
                let children = record.complete && !record.members.is_empty();
                let mut entry = self.entries.entry(tag, children);
                if let Some(name) = record.name {
                    entry.string(at::NAME, name)?;
                }
                if record.complete {
                    entry.unsigned(at::BYTE_SIZE, record.size_bits / 8)?;
                } else {
                    entry.flag(at::DECLARATION);
                }
                self.declared(&mut entry, record.file, record.line)?;
                self.entries.write(entry, Some(&label))?;
                if !children {
                    return Ok(());
                }
                for member in record.members {
                    let mut entry = self.entries.entry(tag::MEMBER, false);
                    if let Some(name) = member.name {
                        entry.string(at::NAME, name)?;
                    }
                    self.object_type(&mut entry, member.ty)?;
                    self.declared(&mut entry, record.file, member.line)?;
                    // A bit-field's place is in bits from the record's start
                    // (§5.7.6).
                    if let Some(width) = member.bit_field {
                        entry.unsigned(at::BIT_SIZE, u64::from(width))?;
                        entry.unsigned(at::DATA_BIT_OFFSET, member.offset_bits)?;
                    } else {
                        entry.unsigned(at::DATA_MEMBER_LOCATION, member.offset_bits / 8)?;
                    }
                    self.entries.write(entry, None)?;
                }
                self.entries.end_children()
            },
            | DebugTypeData::Enumeration {
                name,
                file,
                line,
                size_bits,
                base,
                enumerators,
                ..
            } => {
                let children = !enumerators.is_empty();
                let mut entry = self.entries.entry(tag::ENUMERATION_TYPE, children);
                Self::type_of(&mut entry, base)?;
                if let Some(name) = name {
                    entry.string(at::NAME, name)?;
                }
                entry.unsigned(at::BYTE_SIZE, size_bits / 8)?;
                self.declared(&mut entry, file, line)?;
                self.entries.write(entry, Some(&label))?;
                if !children {
                    return Ok(());
                }
                for enumerator in enumerators {
                    let mut entry = self.entries.entry(tag::ENUMERATOR, false);
                    entry.string(at::NAME, enumerator.name)?;
                    entry.signed(at::CONST_VALUE, enumerator.value)?;
                    self.entries.write(entry, None)?;
                }
                self.entries.end_children()
            },
            | DebugTypeData::Typedef {
                name,
                ty,
                file,
                line,
            } => {
                let mut entry = self.entries.entry(tag::TYPEDEF, false);
                Self::type_of(&mut entry, ty)?;
                entry.string(at::NAME, name)?;
                self.declared(&mut entry, file, line)?;
                self.entries.write(entry, Some(&label))
            },
            | DebugTypeData::Function {
                result,
                parameters,
                variadic,
                prototyped,
            } => {
                let children = !parameters.is_empty() || variadic;
                let mut entry = self.entries.entry(tag::SUBROUTINE_TYPE, children);
                if prototyped {
                    entry.flag(at::PROTOTYPED);
                }
                Self::type_of(&mut entry, result)?;
                self.entries.write(entry, Some(&label))?;
                if !children {
                    return Ok(());
                }
                for &parameter in parameters {
                    let mut entry = self.entries.entry(tag::FORMAL_PARAMETER, false);
                    self.object_type(&mut entry, parameter)?;
                    self.entries.write(entry, None)?;
                }
                if variadic {
                    let entry = self.entries.entry(tag::UNSPECIFIED_PARAMETERS, false);
                    self.entries.write(entry, None)?;
                }
                self.entries.end_children()
            },
        }
    }

    /// An array or GNU vector type with one subrange: `count` elements, or
    /// an unknown number (§5.5, §5.13).
    fn array(
        &mut self,
        label: &TypeLabel,
        element: Option<DebugType>,
        count: Option<u64>,
        vector: bool,
    ) -> fmt::Result {
        let mut entry = self.entries.entry(tag::ARRAY_TYPE, true);
        if vector {
            entry.flag(at::GNU_VECTOR);
        }
        self.object_type(&mut entry, element)?;
        self.entries.write(entry, Some(label))?;
        let mut entry = self.entries.entry(tag::SUBRANGE_TYPE, false);
        self.index = true;
        entry.reference(at::TYPE, &INDEX)?;
        if let Some(count) = count {
            entry.unsigned(at::COUNT, count)?;
        }
        self.entries.write(entry, None)?;
        self.entries.end_children()
    }

    /// A global object or static local: at its address if the listing
    /// defines it, and a declaration if the module does not. A
    /// thread-local one is described without a location.
    fn global(&mut self, global: &GlobalVariable<'_>) -> fmt::Result {
        let module = self.writer.module;
        let object = module.global(global.global);
        let mut entry = self.entries.entry(tag::VARIABLE, false);
        entry.string(at::NAME, global.name)?;
        self.object_type(&mut entry, global.ty)?;
        if object.linkage != Linkage::Internal {
            entry.flag(at::EXTERNAL);
        }
        self.declared(&mut entry, global.file, global.line)?;
        if !defines(module, Symbol::Global(global.global)) {
            entry.flag(at::DECLARATION);
        } else if !object.thread_local {
            entry.expression(at::LOCATION, &[OP_ADDR], Some(&Name(object.name)))?;
        }
        self.entries.write(entry, None)
    }

    /// The entry of the `index`th described function, with its parameters,
    /// locals, blocks and inlined calls. One with an abstract instance
    /// names it for all but its code and frame (§3.3.8.3).
    fn subprogram(&mut self, index: usize) -> fmt::Result {
        let module = self.writer.module;
        let debug = module.debug_info();
        let described = &self.writer.functions[index];
        let (number, function_id, frame_base) =
            (described.number, described.function, described.frame_base);
        let Some(scope) = debug.subprogram_of(function_id) else {
            return Ok(());
        };
        let Some(&Scope::Subprogram(subprogram)) = debug.scope(scope) else {
            return Ok(());
        };
        let function = module.function(function_id);
        let origin = self.abstracts[scope.index()];
        let mut entry = self.entries.entry(tag::SUBPROGRAM, true);
        let begin = Mark::Begin(number);
        entry.address(at::LOW_PC, &begin)?;
        entry.length(at::HIGH_PC, &Mark::End(number), &begin)?;
        if frame_base {
            entry.expression(at::FRAME_BASE, &[OP_CALL_FRAME_CFA], None)?;
        }
        if origin {
            entry.reference(at::ABSTRACT_ORIGIN, &AbstractLabel(scope.index()))?;
        } else {
            self.signature(&mut entry, &subprogram, function)?;
        }
        self.entries.write(entry, None)?;
        self.scope_contents(index, Instance { scope, at: None }, origin)?;
        self.entries.end_children()
    }

    /// What a function's entry says of it whether or not it has code: the
    /// name of `function`'s symbol if the source spells it otherwise (an
    /// assembler label), its name, where it is declared, its type and its
    /// linkage.
    fn signature(
        &mut self,
        entry: &mut Entry<'_>,
        subprogram: &Subprogram<'_>,
        function: &Function<'_>,
    ) -> fmt::Result {
        let debug = self.writer.module.debug_info();
        let linkage = function.linkage;
        if subprogram.name != function.name {
            entry.string(at::LINKAGE_NAME, function.name)?;
        }
        entry.string(at::NAME, subprogram.name)?;
        self.declared(entry, subprogram.file, subprogram.line)?;
        if let Some(&DebugTypeData::Function {
            result, prototyped, ..
        }) = subprogram.ty.and_then(|ty| debug.type_data(ty))
        {
            if prototyped {
                entry.flag(at::PROTOTYPED);
            }
            Self::type_of(entry, result)?;
        }
        if linkage != Linkage::Internal {
            entry.flag(at::EXTERNAL);
        }
        Ok(())
    }

    /// The abstract instance of the function whose scope is `scope`: what
    /// its inlined copies and its own code share. An inline copy stands for
    /// its external function, whose symbol and linkage it reports.
    fn abstract_subprogram(&mut self, scope: DebugScope) -> fmt::Result {
        let module = self.writer.module;
        let Some(&Scope::Subprogram(subprogram)) = module.debug_info().scope(scope) else {
            return Ok(());
        };
        let function = module
            .inline_copy_target(subprogram.function)
            .unwrap_or(subprogram.function);
        let mut entry = self.entries.entry(tag::SUBPROGRAM, true);
        self.signature(&mut entry, &subprogram, module.function(function))?;
        entry.byte(at::INLINE, INL_INLINED)?;
        self.entries
            .write(entry, Some(&AbstractLabel(scope.index())))?;
        self.abstract_contents(scope)?;
        self.entries.end_children()
    }

    /// The variables and static locals of `scope` in its function's
    /// abstract instance, the parameters first, and its blocks: one that
    /// declares something is a `DW_TAG_lexical_block` without code, and any
    /// other leaves its blocks to the scope around it.
    fn abstract_contents(&mut self, scope: DebugScope) -> fmt::Result {
        let debug = self.writer.module.debug_info();
        for id in self.variables_of(scope) {
            let Some(&variable) = debug.variable(id) else {
                continue;
            };
            let mut entry = self.entries.entry(variable_tag(variable.argument), false);
            entry.string(at::NAME, variable.name)?;
            self.declared(&mut entry, variable.file, variable.line)?;
            self.object_type(&mut entry, variable.ty)?;
            self.entries
                .write(entry, Some(&VariableLabel(id.index())))?;
        }
        for at in self.statics[scope.index()].clone() {
            self.global(&debug.globals()[at])?;
        }
        for block in self.blocks[scope.index()].clone() {
            let declares = self.declares(block);
            if declares {
                let entry = self.entries.entry(tag::LEXICAL_BLOCK, true);
                self.entries
                    .write(entry, Some(&BlockLabel(block.index())))?;
            }
            self.abstract_contents(block)?;
            if declares {
                self.entries.end_children()?;
            }
        }
        Ok(())
    }

    /// Whether `block` declares a variable or a static local itself, and so
    /// has an entry in its function's abstract instance.
    fn declares(&self, block: DebugScope) -> bool {
        !self.variables[block.index()].is_empty() || !self.statics[block.index()].is_empty()
    }

    /// The variables declared in `scope`: the parameters first, by position.
    fn variables_of(&self, scope: DebugScope) -> ArenaVec<'d, DebugVariable> {
        let debug = self.writer.module.debug_info();
        let mut variables = self.variables[scope.index()].clone();
        variables.sort_by_key(|&id| {
            debug
                .variable(id)
                .and_then(|variable| variable.argument)
                .unwrap_or(u32::MAX)
        });
        variables
    }

    /// `DW_AT_low_pc` and `DW_AT_high_pc` for one range of code, or
    /// `DW_AT_ranges` naming a list of several.
    fn code(&mut self, entry: &mut Entry<'_>, ranges: &[(Mark, Mark)]) -> fmt::Result {
        if let [(begin, end)] = *ranges {
            entry.address(at::LOW_PC, &begin)?;
            entry.length(at::HIGH_PC, &end, &begin)
        } else {
            let list = self.list(ranges)?;
            entry.offset(at::RANGES, &list)
        }
    }

    /// The variables, static locals, blocks and inlined calls of `instance`
    /// in the `index`th described function. With `origin`, the instance's
    /// function has an abstract instance: a variable's entry says where
    /// this copy keeps it and names the abstract one for the rest, and the
    /// static locals are there, in the abstract block that a block of the
    /// copy names (§3.3.8.2).
    fn scope_contents(&mut self, index: usize, instance: Instance, origin: bool) -> fmt::Result {
        let module = self.writer.module;
        let debug = module.debug_info();
        let scope = instance.scope;
        for id in self.variables_of(scope) {
            let Some(&variable) = debug.variable(id) else {
                continue;
            };
            let place = self.writer.functions[index]
                .variables
                .get(&(id, instance.at))
                .copied();
            let mut entry = self.entries.entry(variable_tag(variable.argument), false);
            if let Some(offset) = place {
                let mut bytes = ArenaVec::new_in(self.writer.arena);
                bytes.push(OP_FBREG);
                sleb128(&mut bytes, offset);
                entry.expression(at::LOCATION, &bytes, None)?;
            }
            if origin {
                entry.reference(at::ABSTRACT_ORIGIN, &VariableLabel(id.index()))?;
            } else {
                entry.string(at::NAME, variable.name)?;
                self.declared(&mut entry, variable.file, variable.line)?;
                self.object_type(&mut entry, variable.ty)?;
            }
            self.entries.write(entry, None)?;
        }
        if !origin {
            for at in self.statics[scope.index()].clone() {
                self.global(&debug.globals()[at])?;
            }
        }
        for block in self.blocks[scope.index()].clone() {
            let inner = Instance {
                scope: block,
                at:    instance.at,
            };
            let Some(ranges) = self.trees[index].ranges.remove(&inner) else {
                self.scope_contents(index, inner, origin)?;
                continue;
            };
            let mut entry = self.entries.entry(tag::LEXICAL_BLOCK, true);
            self.code(&mut entry, &ranges)?;
            // The abstract block holds the static locals, which a debugger
            // finds from this one's code through the reference, as it
            // finds a function's from its copy.
            if origin && self.declares(block) {
                entry.reference(at::ABSTRACT_ORIGIN, &BlockLabel(block.index()))?;
            }
            self.entries.write(entry, None)?;
            self.scope_contents(index, inner, origin)?;
            self.entries.end_children()?;
        }
        let Some(copies) = self.trees[index].inlined.remove(&instance) else {
            return Ok(());
        };
        for copy in copies {
            let Some(ranges) = self.trees[index].ranges.remove(&copy) else {
                continue;
            };
            let mut entry = self.entries.entry(tag::INLINED_SUBROUTINE, true);
            entry.reference(at::ABSTRACT_ORIGIN, &AbstractLabel(copy.scope.index()))?;
            self.code(&mut entry, &ranges)?;
            if let Some(call) = copy.at.and_then(|at| debug.location_data(at)) {
                let file = self
                    .writer
                    .lines
                    .number(self.entries.directives(), debug, call.file)?;
                entry.unsigned(at::CALL_FILE, u64::from(file))?;
                entry.unsigned(at::CALL_LINE, u64::from(call.line))?;
                if call.column != 0 {
                    entry.unsigned(at::CALL_COLUMN, u64::from(call.column))?;
                }
            }
            self.entries.write(entry, None)?;
            self.scope_contents(index, copy, true)?;
            self.entries.end_children()?;
        }
        Ok(())
    }
}

/// The tag of a variable's entry: a parameter has a position.
const fn variable_tag(argument: Option<u32>) -> u16 {
    if argument.is_some() {
        tag::FORMAL_PARAMETER
    } else {
        tag::VARIABLE
    }
}

/// An empty list for each of `count` scopes.
fn by_scope<T>(count: usize, arena: &Bump) -> ArenaVec<'_, ArenaVec<'_, T>> {
    let mut table = ArenaVec::with_capacity_in(count, arena);
    table.resize_with(count, || ArenaVec::new_in(arena));
    table
}

/// The label of a range list.
struct ListLabel(u32);

impl fmt::Display for ListLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".Ldebug_ranges{}", self.0)
    }
}

/// `DW_AT_encoding`'s code for `encoding` (§7.8, Table 7.11).
const fn encoding_code(encoding: DebugEncoding) -> u8 {
    match encoding {
        | DebugEncoding::Boolean => 0x02,
        | DebugEncoding::Complex => 0x03,
        | DebugEncoding::Float => 0x04,
        | DebugEncoding::Signed => 0x05,
        | DebugEncoding::SignedChar => 0x06,
        | DebugEncoding::Unsigned => 0x07,
        | DebugEncoding::UnsignedChar => 0x08,
    }
}
